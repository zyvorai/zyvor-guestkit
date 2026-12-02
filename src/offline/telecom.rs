// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Telecom / NFV data-plane readiness checks (`--scope telecom`).
//!
//! Questions answered about an image that is meant to run a DPDK or SR-IOV
//! workload: are hugepages reserved, are CPUs isolated, is the IOMMU enabled,
//! can the guest kernel load `vfio-pci`, are the VF/NIC drivers present (and in
//! the initramfs), is a `cpu-partitioning` tuned profile active, and which
//! cpufreq governor is configured.
//!
//! Everything is read-only and static: configuration files are parsed, module
//! index files are read and the initramfs archive is *listed* (cpio entry
//! names, never extracted and never executed). Opt-in: a general-purpose image
//! is expected to produce a few low-severity and informational findings, so
//! no rule here is above `Low`, and every finding says what it looked at. Because the effective kernel
//! command line can also come from the hypervisor or firmware, command-line
//! findings are `Likely`, never `Confirmed`.

use super::finding::{AuditReport, Confidence, Finding, Severity};
use super::hardening::{read_or_note, wild_match};
use super::root::{join_guest, GuestRoot, ReadOutcome};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};

const CAT: &str = "telecom";

/// Largest module index file read (`modules.dep` is ~1 MiB on a distro kernel).
const MODULES_INDEX_CAP: u64 = 16 * 1024 * 1024;
/// Largest initramfs file that is opened at all.
const INITRAMFS_MAX_FILE: u64 = 512 * 1024 * 1024;
/// Decompressed bytes scanned per initramfs before giving up (bomb guard).
const INITRAMFS_MAX_UNPACKED: u64 = 1024 * 1024 * 1024;
/// Archive entries examined per initramfs.
const INITRAMFS_MAX_ENTRIES: usize = 400_000;

/// Drivers the telecom scope cares about (kernel module names, `_` form).
const NIC_DRIVERS: &[&str] = &["iavf", "ice", "ixgbevf", "i40evf", "mlx5_core", "mlx5_ib"];

/// Run every telecom rule group.
pub fn audit_telecom(root: &GuestRoot, report: &mut AuditReport) {
    let tuned = load_tuned(root, report);
    let sysctl = load_sysctl(root, report);
    let cmdline = load_cmdline(root, report, &tuned);

    cmdline_checks(root, report, &cmdline, &sysctl, &tuned);
    tuned_checks(report, &tuned);
    hugetlbfs_checks(root, report, &cmdline);
    cpufreq_checks(root, report, &tuned);
    module_checks(root, report);
    dpdk_presence(root, report);
}

// ------------------------------------------------------------ small helpers

fn norm_mod(name: &str) -> String {
    name.replace('-', "_")
}

/// Strip a trailing `.ko`, `.ko.xz`, `.ko.zst`, `.ko.gz` from a file name.
fn module_name(file: &str) -> Option<String> {
    let base = file.rsplit('/').next().unwrap_or(file);
    let idx = base.find(".ko")?;
    let (stem, ext) = base.split_at(idx);
    matches!(ext, ".ko" | ".ko.xz" | ".ko.zst" | ".ko.gz" | ".ko.bz2")
        .then(|| norm_mod(stem))
        .filter(|s| !s.is_empty())
}

fn files_in_dir(
    root: &GuestRoot,
    report: &mut AuditReport,
    dir: &str,
    suffix: &str,
) -> Vec<String> {
    let (names, truncated) = root.list_dir(dir);
    if truncated {
        report.note(format!(
            "{dir}: listing truncated at {} entries",
            root.limits().max_dir_entries
        ));
    }
    names
        .into_iter()
        .filter(|n| n.ends_with(suffix))
        .filter_map(|n| join_guest(dir, &n))
        .take(root.limits().max_files_per_group)
        .collect()
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

// ---------------------------------------------------------- kernel cmdline

#[derive(Debug, Default)]
struct Cmdline {
    /// (key, value, source file) for every parameter seen on any source.
    params: Vec<(String, String, String)>,
    /// Sources that contributed at least one parameter or were inspected.
    sources: Vec<String>,
}

impl Cmdline {
    fn add_line(&mut self, line: &str, source: &str) {
        for tok in line.split_whitespace() {
            // Shell and GRUB variable references ($kernelopts, ${isolated...}).
            if tok.contains('$') || tok.is_empty() {
                continue;
            }
            let (k, v) = tok.split_once('=').unwrap_or((tok, ""));
            self.params
                .push((k.to_string(), v.to_string(), source.to_string()));
        }
    }

    fn get(&self, key: &str) -> Option<&(String, String, String)> {
        self.params.iter().find(|(k, _, _)| k == key)
    }

    fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    fn value_of(&self, key: &str) -> Option<&str> {
        self.get(key).map(|(_, v, _)| v.as_str())
    }
}

fn load_cmdline(root: &GuestRoot, report: &mut AuditReport, tuned: &Tuned) -> Cmdline {
    let mut c = Cmdline::default();

    // /etc/default/grub and drop-ins: GRUB_CMDLINE_LINUX[_DEFAULT]="..."
    let mut grub_defaults = vec!["/etc/default/grub".to_string()];
    grub_defaults.extend(files_in_dir(root, report, "/etc/default/grub.d", ".cfg"));
    for path in grub_defaults {
        let Some(text) = read_or_note(root, report, &path) else {
            continue;
        };
        c.sources.push(path.clone());
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "GRUB_CMDLINE_LINUX" || k.trim() == "GRUB_CMDLINE_LINUX_DEFAULT" {
                    c.add_line(unquote(v), &path);
                }
            }
        }
    }

    // Generated grub.cfg: kernel command lines of every menu entry.
    for path in [
        "/boot/grub/grub.cfg",
        "/boot/grub2/grub.cfg",
        "/boot/efi/EFI/redhat/grub.cfg",
        "/boot/efi/EFI/centos/grub.cfg",
    ] {
        let Some(text) = read_or_note(root, report, path) else {
            continue;
        };
        c.sources.push(path.to_string());
        for line in text.lines() {
            let mut it = line.split_whitespace();
            if matches!(it.next(), Some("linux" | "linuxefi" | "linux16")) {
                // Skip the kernel image path.
                let rest: Vec<&str> = it.skip(1).collect();
                c.add_line(&rest.join(" "), path);
            }
        }
    }

    // grubenv (RHEL 8 BLS: `options $kernelopts` expands from kernelopts=).
    for path in ["/boot/grub2/grubenv", "/boot/grub/grubenv"] {
        if let Some(text) = read_or_note(root, report, path) {
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("kernelopts=") {
                    c.sources.push(path.to_string());
                    c.add_line(v, path);
                }
            }
        }
    }

    // BLS entries: `options ...`
    for path in files_in_dir(root, report, "/boot/loader/entries", ".conf") {
        let Some(text) = read_or_note(root, report, &path) else {
            continue;
        };
        c.sources.push(path.clone());
        for line in text.lines() {
            if let Some(v) = line.trim().strip_prefix("options") {
                if v.starts_with(char::is_whitespace) {
                    c.add_line(v, &path);
                }
            }
        }
    }

    // kernel-install / systemd-boot style single-line files.
    for path in ["/etc/kernel/cmdline", "/usr/lib/kernel/cmdline"] {
        if let Some(text) = read_or_note(root, report, path) {
            c.sources.push(path.to_string());
            c.add_line(&text, path);
        }
    }

    // tuned [bootloader] cmdline (applied by tuned at activation).
    for (line, src) in &tuned.bootloader_cmdlines {
        c.sources.push(src.clone());
        c.add_line(line, src);
    }
    // cpu-partitioning derives isolcpus/nohz_full/rcu_nocbs from isolated_cores.
    if tuned.partitioning_active() {
        if let Some(cores) = &tuned.isolated_cores {
            let src = tuned.isolated_cores_source.clone().unwrap_or_default();
            for k in ["isolcpus", "nohz_full", "rcu_nocbs"] {
                c.params.push((k.to_string(), cores.clone(), src.clone()));
            }
        }
    }

    c.sources.sort();
    c.sources.dedup();
    c
}

fn cmdline_checks(
    root: &GuestRoot,
    report: &mut AuditReport,
    c: &Cmdline,
    sysctl: &BTreeMap<String, (String, String)>,
    tuned: &Tuned,
) {
    report.checks_run += 1;
    if c.sources.is_empty() {
        report.note(
            "telecom: no kernel command-line source found (grub defaults, grub.cfg, BLS entries, \
             /etc/kernel/cmdline, tuned); the command line may be supplied by the hypervisor or \
             firmware, so hugepage, isolation and IOMMU parameters were not evaluated",
        );
        // Hugepage reservation can still come from sysctl.
        hugepage_check(report, c, sysctl, tuned, false);
        return;
    }
    let sources = c.sources.join(", ");
    let first_src = c.sources.first().cloned().unwrap_or_default();
    let _ = root; // reads already done; kept for symmetry with other groups

    hugepage_check(report, c, sysctl, tuned, true);

    for (id, key, what, why) in [
        (
            "TEL-002",
            "isolcpus",
            "isolcpus=",
            "Without isolated CPUs the scheduler places other tasks on the cores a poll-mode driver spins on, adding jitter and packet loss.",
        ),
        (
            "TEL-003",
            "nohz_full",
            "nohz_full=",
            "Without full dynticks the periodic scheduler tick interrupts the data-plane cores.",
        ),
        (
            "TEL-004",
            "rcu_nocbs",
            "rcu_nocbs=",
            "Without RCU callback offload the isolated cores still run RCU callbacks.",
        ),
    ] {
        match c.value_of(key) {
            Some(v) if !v.is_empty() => {}
            _ => report.push(
                Finding::new(
                    id,
                    CAT,
                    Severity::Low,
                    Confidence::Likely,
                    format!("Kernel command line does not set {what}"),
                    "For a DPDK/SR-IOV data-plane image set the CPU list in the kernel command line or use the tuned cpu-partitioning profile (`isolated_cores=`); ignore for a general-purpose image.",
                )
                .detail(format!(
                    "{why} Inspected: {sources}. The hypervisor or firmware may still pass it."
                ))
                .at(first_src.clone())
                .subject(key),
            ),
        }
    }

    iommu_check(report, c, &sources, &first_src);
}

/// Hugepage reservation from the command line, sysctl or tuned.
fn hugepage_check(
    report: &mut AuditReport,
    c: &Cmdline,
    sysctl: &BTreeMap<String, (String, String)>,
    tuned: &Tuned,
    cmdline_known: bool,
) {
    let cmd_ok = c
        .value_of("hugepages")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false);
    let sys_ok = ["vm.nr_hugepages", "vm.nr_overcommit_hugepages"]
        .iter()
        .any(|k| {
            sysctl
                .get(*k)
                .map(|(v, _)| v.trim() != "0" && !v.trim().is_empty())
                .unwrap_or(false)
        });
    let tuned_ok = tuned
        .sysctls
        .get("vm.nr_hugepages")
        .map(|v| v.trim() != "0")
        .unwrap_or(false);
    if cmd_ok || sys_ok || tuned_ok {
        return;
    }
    let looked = if cmdline_known {
        "the kernel command line, sysctl.d and tuned profiles"
    } else {
        "sysctl.d and tuned profiles (no command-line source exists in the image)"
    };
    report.push(
        Finding::new(
            "TEL-001",
            CAT,
            Severity::Low,
            Confidence::Likely,
            "No hugepage reservation is configured",
            "Reserve hugepages for DPDK: `hugepages=N` (with `default_hugepagesz=1G hugepagesz=1G`) on the kernel command line, or `vm.nr_hugepages` in /etc/sysctl.d/.",
        )
        .detail(format!(
            "No non-zero hugepages= / vm.nr_hugepages was found in {looked}. DPDK needs hugepage-backed memory pools; a runtime reservation (init script, orchestrator) cannot be seen offline."
        ))
        .subject("hugepages"),
    );
}

fn iommu_check(report: &mut AuditReport, c: &Cmdline, sources: &str, first_src: &str) {
    let intel = c.value_of("intel_iommu");
    let amd = c.value_of("amd_iommu");
    let generic = c.value_of("iommu");

    let explicitly_off = intel == Some("off") || amd == Some("off") || generic == Some("off");
    let enabled = matches!(intel, Some(v) if v.split(',').any(|x| x == "on"))
        || c.has("amd_iommu") && amd != Some("off")
        || matches!(generic, Some(v) if v != "off");
    if explicitly_off {
        report.push(
            Finding::new(
                "TEL-005",
                CAT,
                Severity::Low,
                Confidence::Likely,
                "IOMMU is switched off on the kernel command line",
                "Remove `intel_iommu=off` / `amd_iommu=off` / `iommu=off` and use `intel_iommu=on iommu=pt` (Intel) or `iommu=pt` (AMD) for vfio-pci device assignment.",
            )
            .detail(format!(
                "vfio-pci cannot safely assign devices without an IOMMU. Inspected: {sources}."
            ))
            .at(first_src)
            .subject("iommu"),
        );
        return;
    }
    if !enabled {
        report.push(
            Finding::new(
                "TEL-005",
                CAT,
                Severity::Low,
                Confidence::Likely,
                "IOMMU is not enabled on the kernel command line",
                "Add `intel_iommu=on` (Intel; AMD enables it by default) and `iommu=pt` for vfio-pci / DPDK device assignment.",
            )
            .detail(format!(
                "No intel_iommu=on, amd_iommu= or iommu= parameter was found. Inspected: {sources}. Needed only when the guest assigns devices with vfio-pci (nested SR-IOV passthrough)."
            ))
            .at(first_src)
            .subject("iommu"),
        );
        return;
    }
    let pt = generic == Some("pt")
        || amd == Some("pt")
        || c.params
            .iter()
            .any(|(k, v, _)| k == "iommu" && v.split(',').any(|x| x == "pt"));
    if !pt {
        report.push(
            Finding::new(
                "TEL-006",
                CAT,
                Severity::Info,
                Confidence::Likely,
                "IOMMU is enabled without passthrough mode (iommu=pt)",
                "Add `iommu=pt` so host-owned devices skip IOMMU translation; DPDK throughput is better and vfio-pci still works.",
            )
            .detail(format!("Inspected: {sources}."))
            .at(first_src)
            .subject("iommu=pt"),
        );
    }
}

// ----------------------------------------------------------------- sysctl

/// key -> (value, file). Later file names win, `/etc` wins over `/usr/lib`
/// for the same name, as `systemd-sysctl` orders them.
fn load_sysctl(root: &GuestRoot, report: &mut AuditReport) -> BTreeMap<String, (String, String)> {
    let mut files: Vec<(String, String)> = Vec::new(); // (basename, path)
    for dir in [
        "/usr/lib/sysctl.d",
        "/lib/sysctl.d",
        "/run/sysctl.d",
        "/etc/sysctl.d",
    ] {
        for p in files_in_dir(root, report, dir, ".conf") {
            let base = p.rsplit('/').next().unwrap_or(&p).to_string();
            files.push((base, p));
        }
    }
    // Stable sort by basename keeps the directory order above for equal names,
    // so /etc/sysctl.d is applied last and wins.
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.push(("~".into(), "/etc/sysctl.conf".into()));

    let mut out = BTreeMap::new();
    for (_, path) in files {
        let Some(text) = read_or_note(root, report, &path) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().trim_start_matches('-').replace('/', ".");
                out.insert(key, (v.trim().to_string(), path.clone()));
            }
        }
    }
    out
}

// ------------------------------------------------------------------ tuned

#[derive(Debug, Default)]
struct Tuned {
    /// Profile names read from active_profile (and `include=` chains).
    profiles: Vec<String>,
    active: Vec<String>,
    /// (cmdline value, source) from `[bootloader]` sections.
    bootloader_cmdlines: Vec<(String, String)>,
    sysctls: BTreeMap<String, String>,
    governors: Vec<(String, String)>,
    isolated_cores: Option<String>,
    isolated_cores_source: Option<String>,
    active_profile_file: Option<String>,
}

impl Tuned {
    fn partitioning_active(&self) -> bool {
        self.profiles.iter().any(|p| p == "cpu-partitioning")
    }
}

/// Parse a tuned INI file into (section, key, value) triples.
fn ini(text: &str) -> Vec<(String, String, String)> {
    let mut sec = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sec = s.trim().to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            out.push((sec.clone(), k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

fn load_tuned(root: &GuestRoot, report: &mut AuditReport) -> Tuned {
    let mut t = Tuned::default();
    for path in ["/etc/tuned/active_profile", "/etc/tuned/profile"] {
        if let Some(text) = read_or_note(root, report, path) {
            t.active = text
                .split_whitespace()
                .map(|s| s.to_string())
                .collect::<Vec<_>>();
            if !t.active.is_empty() {
                t.active_profile_file = Some(path.to_string());
                break;
            }
        }
    }

    // Variables file next to the profile (cpu-partitioning-variables.conf).
    for path in files_in_dir(root, report, "/etc/tuned", "-variables.conf") {
        if let Some(text) = read_or_note(root, report, &path) {
            for (_, k, v) in ini(&text) {
                if k == "isolated_cores" && !v.is_empty() {
                    t.isolated_cores = Some(v);
                    t.isolated_cores_source = Some(path.clone());
                }
            }
        }
    }

    let mut queue: Vec<(String, usize)> = t.active.iter().map(|p| (p.clone(), 0)).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    while let Some((name, depth)) = queue.pop() {
        // Profile names are directory names: refuse anything path-like.
        if name.is_empty() || name.contains('/') || name.contains("..") {
            continue;
        }
        if depth > 4 || !seen.insert(name.clone()) || seen.len() > 32 {
            continue;
        }
        t.profiles.push(name.clone());
        for base in ["/etc/tuned", "/usr/lib/tuned", "/usr/lib/tuned/profiles"] {
            let path = format!("{base}/{name}/tuned.conf");
            let Some(text) = read_or_note(root, report, &path) else {
                continue;
            };
            for (sec, k, v) in ini(&text) {
                match (sec.as_str(), k.as_str()) {
                    (_, "include") => {
                        for inc in v.split(',') {
                            queue.push((inc.trim().to_string(), depth + 1));
                        }
                    }
                    ("bootloader", k) if k.starts_with("cmdline") => {
                        t.bootloader_cmdlines.push((v.clone(), path.clone()));
                    }
                    ("sysctl", k) => {
                        t.sysctls.insert(k.to_string(), v.clone());
                    }
                    ("cpu", "governor") => {
                        t.governors.push((v.clone(), path.clone()));
                    }
                    (_, "isolated_cores") if t.isolated_cores.is_none() && !v.is_empty() => {
                        t.isolated_cores = Some(v.clone());
                        t.isolated_cores_source = Some(path.clone());
                    }
                    _ => {}
                }
            }
            break; // /etc/tuned overrides the shipped profile of the same name
        }
    }
    t
}

fn tuned_checks(report: &mut AuditReport, t: &Tuned) {
    report.checks_run += 1;
    if t.partitioning_active() {
        if t.isolated_cores.is_none() {
            report.push(
                Finding::new(
                    "TEL-012",
                    CAT,
                    Severity::Low,
                    Confidence::Confirmed,
                    "tuned cpu-partitioning is active but isolated_cores is empty",
                    "Set `isolated_cores=` in /etc/tuned/cpu-partitioning-variables.conf; with no cores listed the profile isolates nothing.",
                )
                .detail("No isolated_cores value was found in /etc/tuned/*-variables.conf or the profile files.")
                .at(t.active_profile_file.clone().unwrap_or_default())
                .subject("cpu-partitioning"),
            );
        }
        return;
    }
    let detail = if t.active.is_empty() {
        "No active tuned profile is recorded in /etc/tuned/active_profile (tuned may be absent or not yet configured).".to_string()
    } else {
        format!("The active tuned profile is `{}`.", t.active.join(" "))
    };
    report.push(
        Finding::new(
            "TEL-012",
            CAT,
            Severity::Info,
            Confidence::Likely,
            "No tuned cpu-partitioning profile is active",
            "For a DPDK/NFV image install tuned-profiles-cpu-partitioning, set `isolated_cores=` and run `tuned-adm profile cpu-partitioning`; it configures isolation, nohz_full and IRQ affinity in one step.",
        )
        .detail(detail)
        .subject("tuned-profile"),
    );
}

// --------------------------------------------------------------- hugetlbfs

fn hugetlbfs_checks(root: &GuestRoot, report: &mut AuditReport, c: &Cmdline) {
    report.checks_run += 1;
    let mut fstab_mounts: Vec<String> = Vec::new();
    if let Some(text) = read_or_note(root, report, "/etc/fstab") {
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() >= 3 && !f[0].starts_with('#') && f[2] == "hugetlbfs" {
                let opts = f.get(3).copied().unwrap_or("");
                fstab_mounts.push(format!("{} {}", f[1], opts).trim().to_string());
            }
        }
    }
    let unit = [
        "/usr/lib/systemd/system",
        "/lib/systemd/system",
        "/etc/systemd/system",
    ]
    .iter()
    .any(|d| root.exists(&format!("{d}/dev-hugepages.mount")));
    let want_1g = ["default_hugepagesz", "hugepagesz"].iter().any(|k| {
        c.params
            .iter()
            .any(|(pk, v, _)| pk == k && v.eq_ignore_ascii_case("1g"))
    });
    let have_1g = fstab_mounts
        .iter()
        .any(|m| m.contains("pagesize=1G") || m.contains("pagesize=1g"));

    if want_1g && !have_1g {
        report.push(
            Finding::new(
                "TEL-011",
                CAT,
                Severity::Low,
                Confidence::Likely,
                "1 GiB hugepages requested but no 1G hugetlbfs mount is configured",
                "Add `nodev /dev/hugepages1G hugetlbfs pagesize=1G 0 0` to /etc/fstab (or a systemd mount unit) so DPDK can map the 1 GiB pages.",
            )
            .detail("hugepagesz=1G / default_hugepagesz=1G is on the kernel command line; systemd's default /dev/hugepages mount uses the default hugepage size and applications often need an explicit mount.")
            .at("/etc/fstab")
            .subject("hugetlbfs-1G"),
        );
    } else if fstab_mounts.is_empty() && !unit {
        report.push(
            Finding::new(
                "TEL-011",
                CAT,
                Severity::Info,
                Confidence::Likely,
                "No hugetlbfs mount is configured",
                "Add a hugetlbfs entry to /etc/fstab (for example `nodev /dev/hugepages hugetlbfs defaults 0 0`) or rely on the orchestrator to mount it.",
            )
            .detail("Neither /etc/fstab nor a dev-hugepages.mount unit in the image provides one.")
            .at("/etc/fstab")
            .subject("hugetlbfs"),
        );
    }
}

// ----------------------------------------------------------------- cpufreq

fn cpufreq_checks(root: &GuestRoot, report: &mut AuditReport, tuned: &Tuned) {
    report.checks_run += 1;
    let mut found: Vec<(String, String)> = tuned.governors.clone();

    for path in [
        "/etc/default/cpufrequtils",
        "/etc/default/cpupower",
        "/etc/cpupower-service.conf",
        "/etc/sysconfig/cpupower",
    ] {
        let Some(text) = read_or_note(root, report, path) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let v = unquote(v);
                match k.trim() {
                    "GOVERNOR" => found.push((v.to_string(), path.to_string())),
                    // CPUPOWER_START_OPTS="frequency-set -g performance"
                    "CPUPOWER_START_OPTS" => {
                        let toks: Vec<&str> = v.split_whitespace().collect();
                        if let Some(i) = toks.iter().position(|t| *t == "-g" || *t == "--governor")
                        {
                            if let Some(g) = toks.get(i + 1) {
                                found.push((g.to_string(), path.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    // tmpfiles.d: `w /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor - - - - performance`
    for dir in ["/etc/tmpfiles.d", "/usr/lib/tmpfiles.d"] {
        for path in files_in_dir(root, report, dir, ".conf") {
            let Some(text) = read_or_note(root, report, &path) else {
                continue;
            };
            for line in text.lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                if f.len() >= 7 && f[1].contains("scaling_governor") && f[0].starts_with('w') {
                    found.push((f[6].to_string(), path.clone()));
                }
            }
        }
    }

    if found.is_empty() {
        report.push(
            Finding::new(
                "TEL-013",
                CAT,
                Severity::Info,
                Confidence::Heuristic,
                "No cpufreq governor is configured in the image",
                "On bare-metal or CPU-pinned data-plane hosts set the `performance` governor (tuned `[cpu] governor=performance`, cpupower or a tmpfiles.d rule). Virtual guests usually have no cpufreq and can ignore this.",
            )
            .detail("Checked tuned profiles, /etc/default/cpufrequtils, cpupower configuration and tmpfiles.d. A BIOS/host-level setting cannot be seen offline.")
            .subject("cpufreq-governor"),
        );
        return;
    }
    if found.iter().any(|(g, _)| g == "performance") {
        return;
    }
    let (g, src) = &found[0];
    report.push(
        Finding::new(
            "TEL-013",
            CAT,
            Severity::Low,
            Confidence::Confirmed,
            format!("cpufreq governor is configured as `{g}`, not `performance`"),
            "Use the `performance` governor on cores that run poll-mode drivers so frequency scaling does not add latency.",
        )
        .detail("Frequency scaling lowers the clock of lightly loaded cores, which is a poor fit for busy-polling data-plane threads.")
        .at(src.clone())
        .subject("cpufreq-governor"),
    );
}

// ----------------------------------------------------- modules and drivers

/// Modules known for one kernel version: loadable plus built-in.
#[derive(Debug, Default)]
struct KernelModules {
    loadable: BTreeSet<String>,
    builtin: BTreeSet<String>,
}

impl KernelModules {
    fn has(&self, m: &str) -> bool {
        self.loadable.contains(m) || self.builtin.contains(m)
    }
}

fn read_modules(root: &GuestRoot, report: &mut AuditReport, dir: &str) -> Option<KernelModules> {
    let mut km = KernelModules::default();
    let dep = format!("{dir}/modules.dep");
    match root.read_text_capped(&dep, MODULES_INDEX_CAP) {
        ReadOutcome::Text(t) => {
            for line in t.lines() {
                if let Some(name) = line.split(':').next().and_then(module_name) {
                    km.loadable.insert(name);
                }
            }
        }
        ReadOutcome::Missing => return None,
        other => {
            report.note(format!(
                "{dep}: not usable for the telecom module checks ({other:?})"
            ));
            return None;
        }
    }
    if let ReadOutcome::Text(t) =
        root.read_text_capped(&format!("{dir}/modules.builtin"), MODULES_INDEX_CAP)
    {
        for line in t.lines() {
            if let Some(name) = module_name(line.trim()) {
                km.builtin.insert(name);
            }
        }
    }
    Some(km)
}

fn kernel_versions(root: &GuestRoot, report: &mut AuditReport) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for base in ["/lib/modules", "/usr/lib/modules"] {
        let (names, truncated) = root.list_dir(base);
        if truncated {
            report.note(format!("{base}: listing truncated"));
        }
        for n in names {
            if let Some(p) = join_guest(base, &n) {
                if root.is_dir(&p) && !out.iter().any(|(v, _)| *v == n) {
                    out.push((n, p));
                }
            }
        }
    }
    out
}

fn initramfs_for(root: &GuestRoot, ver: &str) -> Option<String> {
    [
        format!("/boot/initramfs-{ver}.img"),
        format!("/boot/initrd.img-{ver}"),
        format!("/boot/initrd-{ver}"),
        format!("/boot/initrd-{ver}.img"),
        format!("/boot/initramfs-{ver}"),
        format!("/usr/lib/modules/{ver}/initrd"),
    ]
    .into_iter()
    .find(|p| root.size(p).is_some())
}

fn module_checks(root: &GuestRoot, report: &mut AuditReport) {
    report.checks_run += 1;
    let versions = kernel_versions(root, report);
    if versions.is_empty() {
        report.note("telecom: no /lib/modules/<version> directory; vfio and NIC driver checks were not evaluated");
        return;
    }
    let mut checked = 0usize;
    for (ver, dir) in versions {
        if checked >= 8 {
            report.note("telecom: more than 8 kernel versions, the rest were not checked");
            break;
        }
        let Some(km) = read_modules(root, report, &dir) else {
            report.note(format!(
                "{dir}/modules.dep: missing or unreadable, kernel {ver} skipped for module checks"
            ));
            continue;
        };
        checked += 1;
        vfio_check(report, &km, &ver, &dir);
        nic_check(root, report, &km, &ver, &dir);
    }
}

fn vfio_check(report: &mut AuditReport, km: &KernelModules, ver: &str, dir: &str) {
    let mut missing: Vec<&str> = Vec::new();
    for m in ["vfio", "vfio_pci"] {
        if !km.has(m) {
            missing.push(m);
        }
    }
    // iommufd supersedes vfio_iommu_type1 on newer kernels.
    if !km.has("vfio_iommu_type1") && !km.has("iommufd") {
        missing.push("vfio_iommu_type1");
    }
    if missing.is_empty() {
        return;
    }
    let uio = km.has("uio_pci_generic") || km.has("igb_uio");
    report.push(
        Finding::new(
            "TEL-007",
            CAT,
            Severity::Low,
            Confidence::Likely,
            format!("Kernel {ver} has no loadable or built-in {}", missing.join(", ")),
            "Install the kernel modules package that provides vfio-pci (for example linux-modules-extra on Debian/Ubuntu) or build the modules; DPDK on assigned VFs needs vfio-pci (or uio_pci_generic).",
        )
        .detail(format!(
            "Looked in modules.dep and modules.builtin of {dir}.{}",
            if uio { " uio_pci_generic/igb_uio is available as an alternative." } else { "" }
        ))
        .at(format!("{dir}/modules.dep"))
        .subject(format!("{ver}: {}", missing.join(","))),
    );
}

fn nic_check(root: &GuestRoot, report: &mut AuditReport, km: &KernelModules, ver: &str, dir: &str) {
    let present: Vec<&str> = NIC_DRIVERS.iter().copied().filter(|d| km.has(d)).collect();
    if present.is_empty() {
        report.push(
            Finding::new(
                "TEL-009",
                CAT,
                Severity::Low,
                Confidence::Likely,
                format!("Kernel {ver} has none of the SR-IOV VF / NIC drivers {}", NIC_DRIVERS.join(", ")),
                "Make sure the driver for your NIC or VF exists for this kernel (iavf/ice for Intel, mlx5_core for NVIDIA/Mellanox), or ignore if the image only uses virtio.",
            )
            .detail(format!("Looked in modules.dep and modules.builtin of {dir}."))
            .at(format!("{dir}/modules.dep"))
            .subject(format!("{ver}: none")),
        );
        return;
    }
    report.push(
        Finding::new(
            "TEL-009",
            CAT,
            Severity::Info,
            Confidence::Likely,
            format!(
                "Kernel {ver} provides NIC/VF drivers: {}",
                present.join(", ")
            ),
            "Informational; no action needed.",
        )
        .at(format!("{dir}/modules.dep"))
        .subject(format!("{ver}: present")),
    );

    // Initramfs inclusion matters for loadable modules only (built-ins are in
    // the kernel image).
    let loadable: Vec<&str> = present
        .iter()
        .copied()
        .filter(|d| km.loadable.contains(*d) && !km.builtin.contains(*d))
        .collect();
    if loadable.is_empty() {
        return;
    }
    let Some(img) = initramfs_for(root, ver) else {
        return; // BOOT-002 in the boot scope already reports a missing initramfs
    };
    match list_initramfs(root, &img) {
        Initramfs::Listed { modules, truncated } => {
            if truncated {
                report.note(format!("{img}: archive listing stopped at a size or entry cap; the initramfs driver check may be incomplete"));
                return;
            }
            let missing: Vec<&str> = loadable
                .iter()
                .copied()
                .filter(|d| !modules.contains(*d))
                .collect();
            if !missing.is_empty() {
                report.push(
                    Finding::new(
                        "TEL-010",
                        CAT,
                        Severity::Info,
                        Confidence::Likely,
                        format!("NIC/VF drivers are not in the initramfs for kernel {ver}: {}", missing.join(", ")),
                        "Only needed when the interface is used before the root file system is mounted (network root, early SR-IOV setup). Add them with `dracut --add-drivers \"ice iavf\"` or the initramfs-tools `modules` file.",
                    )
                    .detail("The initramfs cpio listing was parsed without extracting or running anything; drivers loaded later from the root file system still work.")
                    .at(img.clone())
                    .subject(format!("{ver}: {}", missing.join(","))),
                );
            }
        }
        Initramfs::Unsupported(why) => report.note(format!(
            "{img}: initramfs not listed ({why}); the initramfs driver check was skipped"
        )),
        Initramfs::Unreadable(why) => report.note(format!(
            "{img}: initramfs not readable ({why}); the initramfs driver check was skipped"
        )),
    }
}

// --------------------------------------------------------------- initramfs

#[derive(Debug)]
enum Initramfs {
    Listed {
        modules: BTreeSet<String>,
        /// A cap stopped the listing early.
        truncated: bool,
    },
    Unsupported(String),
    Unreadable(String),
}

fn list_initramfs(root: &GuestRoot, path: &str) -> Initramfs {
    let (file, len) = match root.open_regular(path) {
        Ok(x) => x,
        Err(o) => return Initramfs::Unreadable(format!("{o:?}")),
    };
    if len > INITRAMFS_MAX_FILE {
        return Initramfs::Unreadable(format!(
            "{len} bytes exceeds the {INITRAMFS_MAX_FILE} byte cap"
        ));
    }
    list_cpio_stream(BufReader::new(file))
}

/// List module names from a (possibly multi-segment, possibly compressed)
/// initramfs stream. Segments are: any number of uncompressed newc cpio
/// archives (early microcode), then at most one compressed or plain main one.
fn list_cpio_stream<R: BufRead>(mut r: R) -> Initramfs {
    let mut modules = BTreeSet::new();
    let mut budget = Budget {
        entries: 0,
        bytes: 0,
        truncated: false,
    };
    loop {
        // Skip zero padding between segments.
        loop {
            let buf = match r.fill_buf() {
                Ok(b) => b,
                Err(e) => return Initramfs::Unreadable(e.to_string()),
            };
            if buf.is_empty() {
                return Initramfs::Listed {
                    modules,
                    truncated: budget.truncated,
                };
            }
            let zeros = buf.iter().take_while(|b| **b == 0).count();
            if zeros == 0 {
                break;
            }
            r.consume(zeros);
        }
        let head = match r.fill_buf() {
            Ok(b) => b.iter().copied().take(6).collect::<Vec<u8>>(),
            Err(e) => return Initramfs::Unreadable(e.to_string()),
        };
        let res = if head.starts_with(b"07070") {
            cpio_segment(&mut r, &mut modules, &mut budget)
        } else if head.starts_with(&[0x1f, 0x8b]) {
            let mut d = BufReader::new(flate2::bufread::MultiGzDecoder::new(&mut r));
            let res = cpio_segment(&mut d, &mut modules, &mut budget);
            if res.is_ok() {
                return Initramfs::Listed {
                    modules,
                    truncated: budget.truncated,
                };
            }
            res
        } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            match zstd::stream::read::Decoder::with_buffer(&mut r) {
                Ok(dec) => {
                    let mut d = BufReader::new(dec);
                    let res = cpio_segment(&mut d, &mut modules, &mut budget);
                    if res.is_ok() {
                        return Initramfs::Listed {
                            modules,
                            truncated: budget.truncated,
                        };
                    }
                    res
                }
                Err(e) => Err(CpioErr::Bad(e.to_string())),
            }
        } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z']) {
            return Initramfs::Unsupported("xz compression".into());
        } else if head.starts_with(&[0x04, 0x22, 0x4d, 0x18])
            || head.starts_with(&[0x02, 0x21, 0x4c, 0x18])
        {
            return Initramfs::Unsupported("lz4 compression".into());
        } else if head.starts_with(b"BZh") {
            return Initramfs::Unsupported("bzip2 compression".into());
        } else if head.starts_with(&[0x5d, 0x00, 0x00]) {
            return Initramfs::Unsupported("lzma compression".into());
        } else {
            return Initramfs::Unsupported("unrecognised archive format".into());
        };
        match res {
            Ok(()) if budget.truncated => {
                return Initramfs::Listed {
                    modules,
                    truncated: true,
                }
            }
            Ok(()) => {}
            Err(CpioErr::Bad(why)) => {
                return if modules.is_empty() {
                    Initramfs::Unreadable(why)
                } else {
                    Initramfs::Listed {
                        modules,
                        truncated: true,
                    }
                }
            }
        }
    }
}

struct Budget {
    entries: usize,
    bytes: u64,
    truncated: bool,
}

enum CpioErr {
    Bad(String),
}

fn skip<R: Read>(r: &mut R, n: u64, budget: &mut Budget) -> Result<(), CpioErr> {
    budget.bytes += n;
    if budget.bytes > INITRAMFS_MAX_UNPACKED {
        budget.truncated = true;
        return Ok(());
    }
    let copied = std::io::copy(&mut r.take(n), &mut std::io::sink())
        .map_err(|e| CpioErr::Bad(e.to_string()))?;
    if copied < n {
        return Err(CpioErr::Bad("archive ends early".into()));
    }
    Ok(())
}

fn hex8(b: &[u8]) -> Option<u64> {
    u64::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok()
}

/// Walk one newc (`070701`/`070702`) archive until `TRAILER!!!`, collecting
/// kernel-module file names. File data is skipped, never interpreted.
fn cpio_segment<R: Read>(
    r: &mut R,
    modules: &mut BTreeSet<String>,
    budget: &mut Budget,
) -> Result<(), CpioErr> {
    loop {
        if budget.truncated {
            return Ok(());
        }
        let mut hdr = [0u8; 110];
        r.read_exact(&mut hdr)
            .map_err(|e| CpioErr::Bad(format!("cpio header: {e}")))?;
        if &hdr[..5] != b"07070" {
            return Err(CpioErr::Bad("not a newc cpio archive".into()));
        }
        let filesize = hex8(&hdr[54..62]).ok_or_else(|| CpioErr::Bad("bad cpio size".into()))?;
        let namesize =
            hex8(&hdr[94..102]).ok_or_else(|| CpioErr::Bad("bad cpio name size".into()))? as usize;
        if namesize == 0 || namesize > 4096 {
            return Err(CpioErr::Bad("implausible cpio name length".into()));
        }
        let mut name = vec![0u8; namesize];
        r.read_exact(&mut name)
            .map_err(|e| CpioErr::Bad(format!("cpio name: {e}")))?;
        let pad = (4 - (110 + namesize) % 4) % 4;
        skip(r, pad as u64, budget)?;
        let name = String::from_utf8_lossy(&name[..namesize - 1]).into_owned();
        if name == "TRAILER!!!" {
            return Ok(());
        }
        budget.entries += 1;
        if budget.entries > INITRAMFS_MAX_ENTRIES {
            budget.truncated = true;
            return Ok(());
        }
        if let Some(m) = module_name(&name) {
            modules.insert(m);
        }
        skip(r, filesize + (4 - filesize % 4) % 4, budget)?;
    }
}

// -------------------------------------------------------------------- DPDK

fn dpdk_presence(root: &GuestRoot, report: &mut AuditReport) {
    report.checks_run += 1;
    let mut found: Vec<String> = Vec::new();
    for p in [
        "/usr/bin/dpdk-testpmd",
        "/usr/local/bin/dpdk-testpmd",
        "/usr/bin/testpmd",
        "/usr/bin/dpdk-devbind.py",
        "/usr/bin/dpdk-devbind",
        "/usr/local/bin/dpdk-devbind.py",
        "/usr/share/dpdk",
        "/usr/local/share/dpdk",
        "/opt/dpdk",
    ] {
        if root.exists(p) {
            found.push(p.to_string());
        }
    }
    for dir in [
        "/usr/lib64",
        "/usr/lib",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/local/lib",
        "/usr/local/lib64",
    ] {
        let (names, _) = root.list_dir(dir);
        if let Some(n) = names.iter().find(|n| wild_match("librte_eal.so*", n)) {
            if let Some(p) = join_guest(dir, n) {
                found.push(p);
            }
        }
    }
    found.sort();
    found.dedup();
    if found.is_empty() {
        report.push(
            Finding::new(
                "TEL-008",
                CAT,
                Severity::Info,
                Confidence::Heuristic,
                "No DPDK userspace was found in the image",
                "Informational: fine if the data-plane application bundles DPDK statically or runs from a container.",
            )
            .detail("Looked for dpdk-testpmd, dpdk-devbind, /usr/share/dpdk, /opt/dpdk and librte_eal.")
            .subject("dpdk-absent"),
        );
    } else {
        report.push(
            Finding::new(
                "TEL-008",
                CAT,
                Severity::Info,
                Confidence::Likely,
                "DPDK userspace is present in the image",
                "Informational; no action needed.",
            )
            .detail(format!("Found: {}.", found.join(", ")))
            .at(found[0].clone())
            .subject("dpdk-present"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::root::fixture::Tree;
    use super::*;
    use std::io::Write;

    fn run(t: &Tree) -> AuditReport {
        let mut r = AuditReport::new("test");
        audit_telecom(&t.root(), &mut r);
        r.finish();
        r
    }

    fn ids(r: &AuditReport) -> Vec<String> {
        r.findings
            .iter()
            .map(|f| format!("{}:{}", f.id, f.subject.as_deref().unwrap_or("")))
            .collect()
    }

    fn has(r: &AuditReport, id: &str, subject: &str) -> bool {
        r.findings
            .iter()
            .any(|f| f.id == id && f.subject.as_deref().unwrap_or("").contains(subject))
    }

    fn cpio_entry(out: &mut Vec<u8>, name: &str, data: &[u8]) {
        let nsz = name.len() + 1;
        let hdr =
            format!(
            "070701{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{:08X}",
            1, 0o100644, 0, 0, 1, 0, data.len(), 0, 0, 0, 0, nsz, 0
        );
        out.extend_from_slice(hdr.as_bytes());
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out.extend_from_slice(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }

    fn cpio(names: &[&str]) -> Vec<u8> {
        let mut v = Vec::new();
        for n in names {
            cpio_entry(&mut v, n, b"data!");
        }
        cpio_entry(&mut v, "TRAILER!!!", b"");
        v
    }

    /// A tuned guest: everything the scope looks for is configured.
    fn telecom_ready() -> Tree {
        let t = Tree::new();
        t.file(
            "/etc/default/grub",
            "GRUB_CMDLINE_LINUX=\"hugepagesz=1G hugepages=8 default_hugepagesz=1G intel_iommu=on iommu=pt isolcpus=2-7 nohz_full=2-7 rcu_nocbs=2-7\"\n",
        );
        t.file(
            "/etc/fstab",
            "nodev /dev/hugepages1G hugetlbfs pagesize=1G 0 0\n",
        );
        t.file("/etc/tuned/active_profile", "cpu-partitioning\n");
        t.file(
            "/etc/tuned/cpu-partitioning-variables.conf",
            "isolated_cores=2-7\n",
        );
        t.file("/etc/default/cpufrequtils", "GOVERNOR=\"performance\"\n");
        t.file(
            "/lib/modules/6.1.0-1/modules.dep",
            "kernel/drivers/vfio/vfio.ko: \nkernel/drivers/vfio/pci/vfio-pci.ko: \nkernel/drivers/vfio/vfio_iommu_type1.ko: \nkernel/drivers/net/ethernet/intel/iavf/iavf.ko: \n",
        );
        t.bytes(
            "/boot/initrd.img-6.1.0-1",
            &cpio(&["usr/lib/modules/6.1.0-1/kernel/iavf.ko"]),
        );
        t
    }

    #[test]
    fn fully_prepared_image_only_has_informational_findings() {
        let r = run(&telecom_ready());
        assert!(
            r.findings.iter().all(|f| f.severity == Severity::Info),
            "{:?}",
            ids(&r)
        );
        assert!(has(&r, "TEL-008", "dpdk-absent"));
        assert!(has(&r, "TEL-009", "present"));
        assert!(!r.findings.iter().any(|f| f.id == "TEL-010"));
    }

    #[test]
    fn general_purpose_image_gets_low_and_info_only() {
        let t = Tree::new();
        t.file("/etc/default/grub", "GRUB_CMDLINE_LINUX=\"quiet splash\"\n");
        t.file(
            "/lib/modules/6.1.0-1/modules.dep",
            "kernel/drivers/net/virtio_net.ko: \n",
        );
        let r = run(&t);
        for id in [
            "TEL-001", "TEL-002", "TEL-003", "TEL-004", "TEL-005", "TEL-007", "TEL-009",
        ] {
            assert!(
                r.findings.iter().any(|f| f.id == id),
                "{id} in {:?}",
                ids(&r)
            );
        }
        assert!(r.max_severity().unwrap() <= Severity::Low);
        assert!(r.findings.iter().all(|f| f.category == "telecom"));
        assert!(r
            .findings
            .iter()
            .all(|f| !f.remediation.is_empty() && !f.title.is_empty()));
    }

    #[test]
    fn empty_tree_notes_missing_cmdline_and_does_not_fabricate_findings() {
        let r = run(&Tree::new());
        assert!(r.notes.iter().any(|n| n.contains("no kernel command-line")));
        assert!(r.notes.iter().any(|n| n.contains("/lib/modules")));
        assert!(!r
            .findings
            .iter()
            .any(|f| matches!(f.id.as_str(), "TEL-002" | "TEL-005")));
    }

    #[test]
    fn cmdline_sources_bls_grubenv_cfg_and_kernel_cmdline() {
        let t = Tree::new();
        t.file(
            "/boot/loader/entries/a.conf",
            "title x\noptions root=/dev/sda1 isolcpus=1 hugepages=4\n",
        );
        t.file(
            "/boot/grub2/grubenv",
            "# GRUB Environment Block\nkernelopts=nohz_full=1 rcu_nocbs=1 amd_iommu=on\n",
        );
        let r = run(&t);
        assert!(
            !r.findings.iter().any(|f| matches!(
                f.id.as_str(),
                "TEL-001" | "TEL-002" | "TEL-003" | "TEL-004" | "TEL-005"
            )),
            "{:?}",
            ids(&r)
        );

        let t = Tree::new();
        t.file(
            "/boot/grub/grub.cfg",
            "menuentry 'x' {\n  linux /vmlinuz-6 root=/dev/sda1 intel_iommu=on\n}\n",
        );
        t.file("/etc/kernel/cmdline", "isolcpus=2\n");
        let r = run(&t);
        assert!(!has(&r, "TEL-002", ""));
        assert!(has(&r, "TEL-003", "nohz_full"));
        assert!(has(&r, "TEL-006", "iommu=pt"));
    }

    #[test]
    fn iommu_explicitly_off_is_reported() {
        let t = Tree::new();
        t.file("/etc/kernel/cmdline", "intel_iommu=off\n");
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-005").unwrap();
        assert!(f.title.contains("switched off"));
        assert_eq!(f.severity, Severity::Low);
    }

    #[test]
    fn hugepages_from_sysctl_satisfy_the_check_and_zero_does_not() {
        let t = Tree::new();
        t.file("/etc/kernel/cmdline", "quiet\n");
        t.file(
            "/etc/sysctl.d/80-hugepages.conf",
            "vm.nr_hugepages = 1024\n",
        );
        assert!(!has(&run(&t), "TEL-001", ""));
        t.file("/etc/sysctl.d/99-override.conf", "vm.nr_hugepages = 0\n");
        assert!(has(&run(&t), "TEL-001", "hugepages"));
    }

    #[test]
    fn hugepages_sysctl_is_evaluated_even_without_a_cmdline_source() {
        let r = run(&Tree::new());
        assert!(has(&r, "TEL-001", "hugepages"));
        let t = Tree::new();
        t.file("/etc/sysctl.conf", "vm.nr_hugepages=16\n");
        assert!(!has(&run(&t), "TEL-001", ""));
    }

    #[test]
    fn tuned_partitioning_supplies_isolation_and_reports_empty_cores() {
        let t = Tree::new();
        t.file("/etc/kernel/cmdline", "quiet\n");
        t.file("/etc/tuned/active_profile", "my-profile\n");
        t.file(
            "/etc/tuned/my-profile/tuned.conf",
            "[main]\ninclude=cpu-partitioning\n[bootloader]\ncmdline_x=hugepages=2\n",
        );
        t.file(
            "/etc/tuned/cpu-partitioning-variables.conf",
            "isolated_cores=4-5\n",
        );
        let r = run(&t);
        assert!(
            !r.findings.iter().any(|f| matches!(
                f.id.as_str(),
                "TEL-001" | "TEL-002" | "TEL-003" | "TEL-004" | "TEL-012"
            )),
            "{:?}",
            ids(&r)
        );

        let t = Tree::new();
        t.file("/etc/tuned/active_profile", "cpu-partitioning\n");
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-012").unwrap();
        assert!(f.title.contains("isolated_cores is empty"));
        assert_eq!(f.severity, Severity::Low);
    }

    #[test]
    fn tuned_profile_name_cannot_escape_the_tuned_directory() {
        let t = Tree::new();
        t.file("/etc/tuned/active_profile", "../../etc/passwd\n");
        t.file("/etc/passwd", "isolated_cores=1\n");
        let r = run(&t);
        assert!(has(&r, "TEL-012", "tuned-profile"));
    }

    #[test]
    fn hugetlbfs_findings() {
        let t = Tree::new();
        t.file(
            "/etc/kernel/cmdline",
            "default_hugepagesz=1G hugepagesz=1G hugepages=2\n",
        );
        t.file(
            "/etc/fstab",
            "nodev /dev/hugepages hugetlbfs defaults 0 0\n",
        );
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-011").unwrap();
        assert_eq!(f.severity, Severity::Low);

        let t = Tree::new();
        t.file("/etc/fstab", "UUID=1 / ext4 defaults 0 1\n");
        let r = run(&t);
        assert_eq!(
            r.findings
                .iter()
                .find(|f| f.id == "TEL-011")
                .unwrap()
                .severity,
            Severity::Info
        );

        let t = Tree::new();
        t.file("/etc/fstab", "UUID=1 / ext4 defaults 0 1\n");
        t.file("/usr/lib/systemd/system/dev-hugepages.mount", "[Mount]\n");
        assert!(!has(&run(&t), "TEL-011", ""));
    }

    #[test]
    fn cpufreq_governor_variants() {
        let t = Tree::new();
        t.file("/etc/default/cpufrequtils", "GOVERNOR=\"ondemand\"\n");
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-013").unwrap();
        assert_eq!(f.severity, Severity::Low);
        assert!(f.title.contains("ondemand"));

        let t = Tree::new();
        t.file(
            "/etc/sysconfig/cpupower",
            "CPUPOWER_START_OPTS=\"frequency-set -g performance\"\n",
        );
        assert!(!has(&run(&t), "TEL-013", ""));

        let t = Tree::new();
        t.file(
            "/etc/tmpfiles.d/gov.conf",
            "w /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor - - - - performance\n",
        );
        assert!(!has(&run(&t), "TEL-013", ""));

        let r = run(&Tree::new());
        assert_eq!(
            r.findings
                .iter()
                .find(|f| f.id == "TEL-013")
                .unwrap()
                .severity,
            Severity::Info
        );
    }

    #[test]
    fn vfio_modules_missing_present_builtin_and_iommufd() {
        let t = Tree::new();
        t.file("/lib/modules/6.1/modules.dep", "kernel/x/vfio.ko:\n");
        t.file(
            "/lib/modules/6.1/modules.builtin",
            "kernel/drivers/vfio/pci/vfio-pci.ko\n",
        );
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-007").unwrap();
        assert!(f.subject.as_deref().unwrap().contains("vfio_iommu_type1"));
        assert!(!f.subject.as_deref().unwrap().contains("vfio_pci"));

        t.file(
            "/lib/modules/6.1/modules.dep",
            "kernel/x/vfio.ko:\nkernel/y/iommufd.ko.zst:\n",
        );
        assert!(!has(&run(&t), "TEL-007", ""));
    }

    #[test]
    fn nic_drivers_missing_from_initramfs_and_compressed_listings() {
        let t = Tree::new();
        t.file(
            "/usr/lib/modules/6.1/modules.dep",
            "kernel/n/ice.ko.xz:\nkernel/n/mlx5_core.ko.zst:\n",
        );
        // /lib -> usr/lib as on merged-usr systems.
        t.link("/lib", "usr/lib");
        t.bytes(
            "/boot/initramfs-6.1.img",
            &cpio(&["usr/lib/modules/6.1/kernel/n/ice.ko.xz"]),
        );
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-010").unwrap();
        assert!(f.subject.as_deref().unwrap().contains("mlx5_core"));
        assert!(!f.subject.as_deref().unwrap().contains("ice,"));
        assert_eq!(f.severity, Severity::Info);

        // gzip with an uncompressed microcode segment in front.
        let mut img = cpio(&["kernel/x86/microcode/GenuineIntel.bin"]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&cpio(&[
            "lib/modules/6.1/n/ice.ko",
            "lib/modules/6.1/n/mlx5_core.ko",
        ]))
        .unwrap();
        img.extend(gz.finish().unwrap());
        t.bytes("/boot/initramfs-6.1.img", &img);
        assert!(!has(&run(&t), "TEL-010", ""));

        // zstd
        let z = zstd::encode_all(&cpio(&["lib/modules/6.1/n/ice.ko"])[..], 1).unwrap();
        t.bytes("/boot/initramfs-6.1.img", &z);
        let r = run(&t);
        assert!(has(&r, "TEL-010", "mlx5_core"));
    }

    #[test]
    fn unsupported_and_corrupt_initramfs_is_a_note_not_a_finding() {
        let t = Tree::new();
        t.file("/lib/modules/6.1/modules.dep", "kernel/n/ice.ko:\n");
        t.bytes(
            "/boot/initrd.img-6.1",
            &[0xfd, b'7', b'z', b'X', b'Z', 0, 1, 2],
        );
        let r = run(&t);
        assert!(!r.findings.iter().any(|f| f.id == "TEL-010"));
        assert!(r.notes.iter().any(|n| n.contains("xz compression")));

        t.bytes("/boot/initrd.img-6.1", b"07070100000000");
        let r = run(&t);
        assert!(!r.findings.iter().any(|f| f.id == "TEL-010"));
        assert!(r.notes.iter().any(|n| n.contains("not readable")));
    }

    #[test]
    fn builtin_drivers_need_no_initramfs_entry() {
        let t = Tree::new();
        t.file("/lib/modules/6.1/modules.dep", "kernel/n/ice.ko:\n");
        t.file("/lib/modules/6.1/modules.builtin", "kernel/n/ice.ko\n");
        t.bytes("/boot/initrd.img-6.1", &cpio(&[]));
        assert!(!has(&run(&t), "TEL-010", ""));
    }

    #[test]
    fn dpdk_presence_is_informational() {
        let t = Tree::new();
        t.file("/usr/bin/dpdk-testpmd", "x");
        t.file("/usr/lib64/librte_eal.so.23", "x");
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "TEL-008").unwrap();
        assert_eq!(f.severity, Severity::Info);
        assert!(f.title.contains("present"));
        assert!(f.detail.contains("librte_eal"));
    }

    #[test]
    fn cpio_parser_survives_truncation_and_garbage() {
        let full = cpio(&["a.ko", "b.ko"]);
        for cut in [0, 10, 109, 111, 140, full.len() - 3] {
            let r = list_cpio_stream(&full[..cut]);
            assert!(matches!(
                r,
                Initramfs::Listed { .. } | Initramfs::Unreadable(_) | Initramfs::Unsupported(_)
            ));
        }
        assert!(matches!(
            list_cpio_stream(&b"\x00\x00\x00\x00"[..]),
            Initramfs::Listed { .. }
        ));
        // Absurd name length is refused.
        let mut bad = b"070701".to_vec();
        bad.extend(std::iter::repeat_n(b'0', 88));
        bad.extend_from_slice(b"FFFFFFFF");
        bad.extend_from_slice(b"00000000");
        assert!(matches!(
            list_cpio_stream(&bad[..]),
            Initramfs::Unreadable(_)
        ));
    }

    #[test]
    fn module_name_parsing() {
        assert_eq!(
            module_name("kernel/a/vfio-pci.ko.zst").as_deref(),
            Some("vfio_pci")
        );
        assert_eq!(module_name("iavf.ko").as_deref(), Some("iavf"));
        assert_eq!(module_name("kernel/a/foo.kox"), None);
        assert_eq!(module_name("lib/firmware/x.bin"), None);
    }

    #[test]
    fn run_is_read_only_and_deterministic() {
        let t = telecom_ready();
        let a = serde_json::to_string(&run(&t)).unwrap();
        let b = serde_json::to_string(&run(&t)).unwrap();
        assert_eq!(a, b);
    }
}
