// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Offline multi-disk consistency checks (`--scope multidisk`).
//!
//! A VM with several disks keeps its storage topology in the *root* disk's
//! `/etc/fstab`, `/etc/crypttab` and `/etc/mdadm.conf`, but the things those
//! files name live on the other disks. `image-audit DISK1 DISK2 ...` reads one
//! inventory per disk (filesystem UUID/label, PARTUUID, LUKS, md-RAID member and
//! LVM physical-volume signatures, plus the LVM text metadata of each PV) and
//! this module cross-checks the guest configuration against the union.
//!
//! Nothing from the guest is executed. The inventory type is plain data, so
//! the rules are testable without any image.
//!
//! Boundary: GuestKit opens one disk at a time, so only the first disk that
//! carries an operating system is mounted; the others contribute their
//! signatures only. A root filesystem that itself spans disks (LVM or md) cannot
//! be mounted this way, and the command says so instead of guessing.
//!
//! `fstab` references by UUID, LABEL or PARTUUID that match nothing are already
//! `BOOT-031` when the boot rules run (and are then fed the same union of
//! disks); `MDISK-001` reports them only when the boot rules are not part of
//! the run.

use super::finding::{AuditReport, Confidence, Finding, Severity};
use super::hardening::read_or_note;
use super::root::GuestRoot;
use std::collections::BTreeSet;

const CAT: &str = "multidisk";
const FSTAB: &str = "/etc/fstab";
const CRYPTTAB: &str = "/etc/crypttab";

/// LVM text metadata of one physical volume.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LvmMeta {
    /// Volume group name.
    pub vg: String,
    /// Id of this PV (from its label, dashes removed, lower case).
    pub this_pv: String,
    /// Ids of every PV the VG metadata lists (normalised).
    pub pv_ids: Vec<String>,
    /// Logical volume names of the VG.
    pub lvs: Vec<String>,
}

/// One partition (or whole-disk signature) found on a supplied disk.
#[derive(Debug, Clone, Default)]
pub struct DevProbe {
    /// Name on its own disk, e.g. `sda2`.
    pub dev: String,
    pub partnum: Option<u32>,
    pub fstype: Option<String>,
    pub uuid: Option<String>,
    pub label: Option<String>,
    pub partuuid: Option<String>,
    pub lvm: Option<LvmMeta>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskRole {
    /// Mounted read-only; its files were audited.
    Root,
    /// Only its signatures were read.
    InventoryOnly,
}

#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub path: String,
    pub role: DiskRole,
    /// `false` when the signatures of this disk could not be read.
    pub probed: bool,
    pub parts: Vec<DevProbe>,
}

/// The disks of one VM, in the order the user gave them.
#[derive(Debug, Clone, Default)]
pub struct DiskSet {
    pub disks: Vec<DiskInfo>,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '-' && *c != ':')
        .collect::<String>()
        .to_ascii_lowercase()
}

impl DiskSet {
    fn probes(&self) -> impl Iterator<Item = (usize, &DevProbe)> {
        self.disks
            .iter()
            .enumerate()
            .flat_map(|(i, d)| d.parts.iter().map(move |p| (i, p)))
    }

    fn complete(&self) -> bool {
        self.disks.iter().all(|d| d.probed)
    }

    fn has_uuid(&self, v: &str) -> bool {
        self.probes()
            .any(|(_, p)| p.uuid.as_deref().is_some_and(|u| norm(u) == norm(v)))
    }

    fn has_label(&self, v: &str) -> bool {
        self.probes().any(|(_, p)| p.label.as_deref() == Some(v))
    }

    fn has_partuuid(&self, v: &str) -> bool {
        self.probes()
            .any(|(_, p)| p.partuuid.as_deref().is_some_and(|u| norm(u) == norm(v)))
    }

    fn vg(&self, name: &str) -> Option<Vec<&LvmMeta>> {
        let v: Vec<&LvmMeta> = self
            .probes()
            .filter_map(|(_, p)| p.lvm.as_ref())
            .filter(|m| m.vg == name)
            .collect();
        (!v.is_empty()).then_some(v)
    }

    fn md_members(&self, uuid: &str) -> usize {
        self.probes()
            .filter(|(_, p)| p.fstype.as_deref() == Some("linux_raid_member"))
            .filter(|(_, p)| p.uuid.as_deref().is_some_and(|u| norm(u) == norm(uuid)))
            .count()
    }
}

// ------------------------------------------------------------ LVM metadata

const LVM_LABEL: &[u8; 8] = b"LABELONE";
const LVM_MDA_MAGIC: &[u8; 16] = b" LVM2 x[5A%r0N*>";

fn le64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// Parse the text form of LVM metadata (the part of a PV's metadata area that
/// describes a VG). Only names and ids are extracted.
pub fn parse_lvm_text(text: &str) -> Option<LvmMeta> {
    let mut stack: Vec<String> = Vec::new();
    let mut meta = LvmMeta::default();
    for raw in text.lines() {
        let l = raw.trim();
        if let Some(name) = l.strip_suffix('{') {
            let name = name.trim().trim_matches('"').to_string();
            if stack.len() == 2 && stack[1] == "logical_volumes" {
                meta.lvs.push(name.clone());
            }
            if stack.is_empty() {
                meta.vg = name.clone();
            }
            stack.push(name);
        } else if l == "}" {
            stack.pop();
        } else if stack.len() == 3 && stack[1] == "physical_volumes" {
            if let Some(v) = l.strip_prefix("id") {
                let v = v.trim().trim_start_matches('=').trim().trim_matches('"');
                meta.pv_ids.push(norm(v));
            }
        }
        if stack.len() > 8 {
            return None;
        }
    }
    (!meta.vg.is_empty() && !meta.pv_ids.is_empty()).then_some(meta)
}

/// Read the LVM label and the VG metadata from the first bytes of a PV.
/// Returns `None` when this is not a PV or the metadata cannot be parsed
/// (the PV is then still recorded, without VG information).
pub fn parse_lvm_pv(buf: &[u8]) -> Option<LvmMeta> {
    let label = (0..4usize)
        .map(|i| i * 512)
        .find(|&o| buf.get(o..o + 8) == Some(&LVM_LABEL[..]))?;
    let hdr = label + 32;
    let pv_uuid: String = buf.get(hdr..hdr + 32)?.iter().map(|b| *b as char).collect();
    // pv_header: uuid[32], device size, data areas (offset,size)*, 0,0, then
    // metadata areas (offset,size)*, 0,0.
    let mut p = hdr + 32 + 8;
    let mut guard = 0;
    while le64(buf, p)? != 0 || le64(buf, p + 8)? != 0 {
        p += 16;
        guard += 1;
        if guard > 16 {
            return None;
        }
    }
    p += 16;
    let mda_off = le64(buf, p)? as usize;
    if mda_off == 0 || buf.get(mda_off + 4..mda_off + 20) != Some(&LVM_MDA_MAGIC[..]) {
        return None;
    }
    // First raw_locn of the metadata area header.
    let text_off = le64(buf, mda_off + 40)? as usize;
    let text_len = le64(buf, mda_off + 48)? as usize;
    let start = mda_off.checked_add(text_off)?;
    let end = start.checked_add(text_len)?.min(buf.len());
    let text = String::from_utf8_lossy(buf.get(start..end)?).to_string();
    let mut meta = parse_lvm_text(&text)?;
    meta.this_pv = norm(&pv_uuid);
    Some(meta)
}

// ------------------------------------------------------ device name parsing

/// `(disk index, partition number)` of a kernel device name such as
/// `/dev/vdb1`, `/dev/xvdc` or `/dev/nvme1n1p2`. `None` for anything else.
fn kernel_name(dev: &str) -> Option<(usize, Option<u32>)> {
    let n = dev.strip_prefix("/dev/")?;
    if let Some(rest) = n.strip_prefix("nvme") {
        let (ctrl, rest) = split_digits(rest)?;
        let rest = rest.strip_prefix('n')?;
        let (_ns, rest) = split_digits(rest)?;
        let part = match rest {
            "" => None,
            r => Some(r.strip_prefix('p')?.parse().ok()?),
        };
        return Some((ctrl as usize, part));
    }
    let rest = ["xvd", "sd", "vd", "hd"]
        .iter()
        .find_map(|p| n.strip_prefix(p))?;
    let letters: String = rest
        .chars()
        .take_while(|c| c.is_ascii_lowercase())
        .collect();
    if letters.is_empty() {
        return None;
    }
    let digits = &rest[letters.len()..];
    let part = if digits.is_empty() {
        None
    } else {
        Some(digits.parse().ok()?)
    };
    let idx = letters
        .bytes()
        .fold(0usize, |a, b| a * 26 + (b - b'a') as usize + 1)
        - 1;
    Some((idx, part))
}

fn split_digits(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

/// Split a `/dev/mapper` name `vg-lv` (dashes in either part doubled).
fn split_mapper(name: &str) -> Option<(String, String)> {
    let mut parts: Vec<String> = vec![String::new()];
    let mut it = name.chars().peekable();
    while let Some(c) = it.next() {
        if c == '-' {
            if it.peek() == Some(&'-') {
                it.next();
                parts.last_mut()?.push('-');
            } else {
                parts.push(String::new());
            }
        } else {
            parts.last_mut()?.push(c);
        }
    }
    if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
        Some((parts.remove(0), parts.remove(0)))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spec<'a> {
    Uuid(&'a str),
    Label(&'a str),
    PartUuid(&'a str),
    Kernel(&'a str),
    Mapper(&'a str),
    /// `/dev/<vg>/<lv>`
    VgLv(&'a str, &'a str),
    Md(&'a str),
    Other,
}

fn classify(spec: &str) -> Spec<'_> {
    let s = spec.trim().trim_matches('"');
    if let Some(v) = s
        .strip_prefix("UUID=")
        .or_else(|| s.strip_prefix("/dev/disk/by-uuid/"))
    {
        return Spec::Uuid(v.trim_matches('"'));
    }
    if let Some(v) = s
        .strip_prefix("LABEL=")
        .or_else(|| s.strip_prefix("/dev/disk/by-label/"))
    {
        return Spec::Label(v.trim_matches('"'));
    }
    if let Some(v) = s
        .strip_prefix("PARTUUID=")
        .or_else(|| s.strip_prefix("/dev/disk/by-partuuid/"))
    {
        return Spec::PartUuid(v.trim_matches('"'));
    }
    if kernel_name(s).is_some() {
        return Spec::Kernel(s);
    }
    if let Some(v) = s.strip_prefix("/dev/mapper/") {
        return Spec::Mapper(v);
    }
    if s.starts_with("/dev/md") {
        return Spec::Md(s);
    }
    if let Some(rest) = s.strip_prefix("/dev/") {
        let mut it = rest.split('/');
        if let (Some(a), Some(b), None) = (it.next(), it.next(), it.next()) {
            if !matches!(a, "disk" | "mapper" | "md" | "block" | "pts" | "shm") {
                return Spec::VgLv(a, b);
            }
        }
    }
    Spec::Other
}

// ------------------------------------------------------------------ parsing

struct FstabEntry {
    line: usize,
    spec: String,
    mount: String,
    fstype: String,
    soft: bool,
}

fn parse_fstab(text: &str) -> Vec<FstabEntry> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 2 {
            continue;
        }
        let opts = f.get(3).copied().unwrap_or("defaults");
        out.push(FstabEntry {
            line: i + 1,
            spec: f[0].to_string(),
            mount: f[1].to_string(),
            fstype: f.get(2).copied().unwrap_or("auto").to_string(),
            soft: opts.split(',').any(|o| o == "nofail" || o == "noauto"),
        });
    }
    out
}

struct CryptEntry {
    line: usize,
    name: String,
    source: String,
    soft: bool,
}

fn parse_crypttab(text: &str) -> Vec<CryptEntry> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 2 {
            continue;
        }
        let opts = f.get(3).copied().unwrap_or("");
        out.push(CryptEntry {
            line: i + 1,
            name: f[0].to_string(),
            source: f[1].to_string(),
            soft: opts.split(',').any(|o| o == "nofail" || o == "noauto"),
        });
    }
    out
}

struct MdArray {
    line: usize,
    device: String,
    name: Option<String>,
    uuid: Option<String>,
    num_devices: Option<usize>,
    level: Option<String>,
}

fn parse_mdadm_conf(text: &str) -> Vec<MdArray> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut start = 0usize;
    // Join continuation lines (indented) into the ARRAY line.
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        if raw.starts_with(' ') || raw.starts_with('\t') {
            if let Some(c) = cur.as_mut() {
                c.push(' ');
                c.push_str(raw.trim());
                continue;
            }
        }
        if let Some(c) = cur.take() {
            lines.push((start, c));
        }
        let t = raw.trim();
        if !t.is_empty() && !t.starts_with('#') {
            cur = Some(t.to_string());
            start = i + 1;
        }
    }
    if let Some(c) = cur.take() {
        lines.push((start, c));
    }
    for (line, l) in lines {
        let mut it = l.split_whitespace();
        if !it.next().is_some_and(|w| w.eq_ignore_ascii_case("ARRAY")) {
            continue;
        }
        let mut a = MdArray {
            line,
            device: it.next().unwrap_or("").to_string(),
            name: None,
            uuid: None,
            num_devices: None,
            level: None,
        };
        for w in it {
            if let Some((k, v)) = w.split_once('=') {
                match k.to_ascii_lowercase().as_str() {
                    "uuid" => a.uuid = Some(v.to_string()),
                    "name" => a.name = Some(v.to_string()),
                    "num-devices" => a.num_devices = v.parse().ok(),
                    "level" => a.level = Some(v.to_ascii_lowercase()),
                    _ => {}
                }
            }
        }
        out.push(a);
    }
    out
}

// -------------------------------------------------------------------- rules

fn disk_label(set: &DiskSet, i: usize) -> String {
    format!("disk #{} ({})", i + 1, set.disks[i].path)
}

fn searched(set: &DiskSet) -> String {
    format!(
        "Searched {} supplied disk(s): {}.",
        set.disks.len(),
        set.disks
            .iter()
            .map(|d| d.path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Cross-check the root disk's storage configuration against all supplied
/// disks. `boot_covers_fstab` is true when `BOOT-031` runs in the same report
/// and already owns unresolved UUID/LABEL/PARTUUID fstab references.
pub fn audit_multidisk(
    root: &GuestRoot,
    set: &DiskSet,
    boot_covers_fstab: bool,
    report: &mut AuditReport,
) {
    report.checks_run += 1;
    for (i, d) in set.disks.iter().enumerate() {
        let what = match (d.role, d.probed) {
            (DiskRole::Root, _) => "mounted read-only; its files were audited",
            (DiskRole::InventoryOnly, true) => {
                "read for filesystem, LUKS, md-RAID and LVM signatures only (not mounted)"
            }
            (DiskRole::InventoryOnly, false) => "could not be read; its signatures are unknown",
        };
        report.note(format!(
            "{}: {what}; {} partition/signature record(s)",
            disk_label(set, i),
            d.parts.len()
        ));
    }
    if set.disks.len() < 2 {
        report.note("multidisk: only one disk was supplied, so references to other disks cannot be told from missing ones; pass every disk of the VM in boot order");
    }
    let fstab = read_or_note(root, report, FSTAB).map(|t| parse_fstab(&t));
    let crypttab = read_or_note(root, report, CRYPTTAB).map(|t| parse_crypttab(&t));
    let mdconf = ["/etc/mdadm.conf", "/etc/mdadm/mdadm.conf"]
        .iter()
        .find_map(|p| read_or_note(root, report, p).map(|t| (*p, parse_mdadm_conf(&t))));

    let complete = set.complete() && set.disks.len() >= 2;
    if !set.complete() {
        report.note("multidisk: at least one disk could not be read, so \"missing device\" checks were skipped (they would be false alarms)");
    }
    let crypt_names: BTreeSet<&str> = crypttab.iter().flatten().map(|c| c.name.as_str()).collect();

    if let Some(entries) = &fstab {
        for e in entries {
            fstab_entry(set, e, &crypt_names, complete, boot_covers_fstab, report);
        }
    }
    if let Some(entries) = &crypttab {
        if complete {
            for c in entries {
                crypttab_entry(set, c, report);
            }
        }
    }
    if let Some((path, arrays)) = &mdconf {
        if complete {
            for a in arrays {
                md_array(set, path, a, fstab.as_deref().unwrap_or(&[]), report);
            }
        }
    }
    if complete {
        partial_vgs(set, fstab.as_deref().unwrap_or(&[]), report);
        unreferenced(
            set,
            fstab.as_deref().unwrap_or(&[]),
            crypttab.as_deref().unwrap_or(&[]),
            mdconf.as_ref().map(|m| m.1.as_slice()).unwrap_or(&[]),
            report,
        );
    }
}

fn missing_severity(is_swap: bool, soft: bool) -> (Severity, &'static str) {
    if soft {
        (
            Severity::Low,
            "`nofail` is set: boot continues without this device.",
        )
    } else if is_swap {
        (
            Severity::Medium,
            "No `nofail`: systemd waits for the swap device before it gives up.",
        )
    } else {
        (
            Severity::High,
            "No `nofail`: a missing required mount drops systemd to emergency mode.",
        )
    }
}

fn fstab_entry(
    set: &DiskSet,
    e: &FstabEntry,
    crypt_names: &BTreeSet<&str>,
    complete: bool,
    boot_covers: bool,
    report: &mut AuditReport,
) {
    let loc = format!("{FSTAB}:{}", e.line);
    let is_swap = e.fstype == "swap";
    let (sev, nofail) = missing_severity(is_swap, e.soft);
    let missing = |title: &str, conf: Confidence, extra: String| {
        Finding::new(
            "MDISK-001",
            CAT,
            sev,
            conf,
            title.to_string(),
            "Supply the missing disk, correct the reference, or add `nofail` for optional data and swap disks.",
        )
        .detail(format!("{nofail} {extra} {}", searched(set)))
        .at(loc.clone())
        .subject(e.spec.clone())
    };
    match classify(&e.spec) {
        Spec::Uuid(v) if complete && !boot_covers && !set.has_uuid(v) => report.push(missing(
            "fstab UUID is on none of the supplied disks",
            Confidence::Likely,
            format!("Mount point {}.", e.mount),
        )),
        Spec::Label(v) if complete && !boot_covers && !set.has_label(v) => report.push(missing(
            "fstab LABEL is on none of the supplied disks",
            Confidence::Likely,
            format!("Mount point {}.", e.mount),
        )),
        Spec::PartUuid(v) if complete && !boot_covers && !set.has_partuuid(v) => {
            report.push(missing(
                "fstab PARTUUID is on none of the supplied disks",
                Confidence::Likely,
                format!("Mount point {}.", e.mount),
            ))
        }
        Spec::Kernel(dev) => kernel_entry(set, e, dev, complete, &loc, report),
        Spec::Mapper(name) if complete && !crypt_names.contains(name) => {
            if let Some((vg, lv)) = split_mapper(name) {
                lv_ref(set, e, &vg, &lv, &missing, report);
            }
        }
        Spec::VgLv(vg, lv) if complete => lv_ref(set, e, vg, lv, &missing, report),
        _ => {}
    }
}

fn lv_ref(
    set: &DiskSet,
    e: &FstabEntry,
    vg: &str,
    lv: &str,
    missing: &dyn Fn(&str, Confidence, String) -> Finding,
    report: &mut AuditReport,
) {
    match set.vg(vg) {
        None => report.push(missing(
            "fstab logical volume belongs to a volume group on none of the supplied disks",
            Confidence::Heuristic,
            format!(
                "Volume group `{vg}`, logical volume `{lv}`, mount point {}. A /dev/mapper name can also come from another source.",
                e.mount
            ),
        )),
        Some(metas) if !metas.iter().any(|m| m.lvs.iter().any(|l| l == lv)) => {
            report.push(missing(
                "fstab logical volume is not in its volume group",
                Confidence::Confirmed,
                format!("Volume group `{vg}` has no logical volume `{lv}`."),
            ))
        }
        _ => {}
    }
}

fn kernel_entry(
    set: &DiskSet,
    e: &FstabEntry,
    dev: &str,
    complete: bool,
    loc: &str,
    report: &mut AuditReport,
) {
    let Some((idx, part)) = kernel_name(dev) else {
        return;
    };
    if set.disks.len() < 2 {
        return;
    }
    if complete && idx >= set.disks.len() {
        let (sev, nofail) = missing_severity(e.fstype == "swap", e.soft);
        report.push(
            Finding::new(
                "MDISK-006",
                CAT,
                sev,
                Confidence::Likely,
                "fstab device name points past the last supplied disk",
                "Supply the missing disk, or switch the entry to UUID= so it no longer depends on disk order.",
            )
            .detail(format!(
                "`{dev}` is disk #{} by enumeration order but {} disk(s) were supplied. {nofail}",
                idx + 1,
                set.disks.len()
            ))
            .at(loc)
            .subject(dev.to_string()),
        );
        return;
    }
    let mut detail = String::from(
        "With several disks the sdX/vdX/nvmeX order depends on the controller, the hypervisor and the order disks are attached, so this entry can mount the wrong disk or none.",
    );
    if let Some(d) = set.disks.get(idx) {
        if let Some(p) = d.parts.iter().find(|p| p.partnum == part) {
            if let Some(u) = &p.uuid {
                detail.push_str(&format!(
                    " In the supplied order that is {}, which has UUID={u}.",
                    disk_label(set, idx)
                ));
            }
        }
    }
    report.push(
        Finding::new(
            "MDISK-010",
            CAT,
            Severity::Medium,
            Confidence::Likely,
            "fstab refers to a disk by kernel name on a multi-disk VM",
            "Use UUID= or LABEL= (or PARTUUID= for partitions) so mounts do not depend on disk order.",
        )
        .detail(detail)
        .at(loc)
        .subject(dev.to_string()),
    );
}

fn crypttab_entry(set: &DiskSet, c: &CryptEntry, report: &mut AuditReport) {
    let loc = format!("{CRYPTTAB}:{}", c.line);
    let (sev, nofail) = if c.soft {
        (Severity::Low, "`nofail` is set.")
    } else {
        (
            Severity::High,
            "No `nofail`: the unlock job fails and anything that needs the device waits or fails.",
        )
    };
    let missing = match classify(&c.source) {
        Spec::Uuid(v) => !set.has_uuid(v),
        Spec::Label(v) => !set.has_label(v),
        Spec::PartUuid(v) => !set.has_partuuid(v),
        Spec::Kernel(d) => kernel_name(d).is_some_and(|(i, _)| i >= set.disks.len()),
        _ => false,
    };
    if missing {
        report.push(
            Finding::new(
                "MDISK-002",
                CAT,
                sev,
                Confidence::Likely,
                "crypttab source device is on none of the supplied disks",
                "Supply the disk that holds the LUKS container, correct the reference, or add `nofail`.",
            )
            .detail(format!("Mapping `{}`. {nofail} {}", c.name, searched(set)))
            .at(loc)
            .subject(c.source.clone()),
        );
    }
}

fn md_array(
    set: &DiskSet,
    path: &str,
    a: &MdArray,
    fstab: &[FstabEntry],
    report: &mut AuditReport,
) {
    let Some(uuid) = &a.uuid else { return };
    let found = set.md_members(uuid);
    let subject = if a.device.is_empty() {
        uuid.clone()
    } else {
        a.device.clone()
    };
    let loc = format!("{path}:{}", a.line);
    // Is the array mounted without nofail?
    let needed = fstab.iter().any(|f| {
        !f.soft
            && (f.spec == a.device
                || a.name
                    .as_deref()
                    .is_some_and(|n| f.spec == format!("/dev/md/{n}")))
    });
    if found == 0 {
        report.push(
            Finding::new(
                "MDISK-003",
                CAT,
                if needed {
                    Severity::High
                } else {
                    Severity::Medium
                },
                Confidence::Likely,
                "mdadm.conf array has no member on the supplied disks",
                "Supply the disks that hold the array members, or remove the ARRAY line.",
            )
            .detail(format!(
                "{} {}",
                if needed {
                    "A required mount in fstab uses this array."
                } else {
                    "No required mount in fstab uses this array."
                },
                searched(set)
            ))
            .at(loc)
            .subject(subject),
        );
    } else if let Some(n) = a.num_devices.filter(|n| found < *n) {
        let missing = n - found;
        let redundancy = match a.level.as_deref() {
            Some("raid1") => n.saturating_sub(1),
            Some("raid5") | Some("raid4") => 1,
            Some("raid6") => 2,
            Some("raid10") => 1,
            _ => 0,
        };
        let sev = if missing > redundancy {
            Severity::High
        } else {
            Severity::Medium
        };
        report.push(
            Finding::new(
                "MDISK-004",
                CAT,
                sev,
                Confidence::Likely,
                "md RAID array is missing members on the supplied disks",
                "Supply the remaining member disks. A degraded array may still assemble, a RAID0 or over-degraded one will not.",
            )
            .detail(format!(
                "{found} of {n} member(s) found{}. {}",
                a.level
                    .as_deref()
                    .map(|l| format!(" (level {l})"))
                    .unwrap_or_default(),
                searched(set)
            ))
            .at(loc)
            .subject(subject),
        );
    }
}

fn partial_vgs(set: &DiskSet, fstab: &[FstabEntry], report: &mut AuditReport) {
    let present: BTreeSet<&str> = set
        .probes()
        .filter_map(|(_, p)| p.lvm.as_ref())
        .map(|m| m.this_pv.as_str())
        .collect();
    let mut seen = BTreeSet::new();
    for (di, p) in set.probes() {
        let Some(m) = &p.lvm else { continue };
        if !seen.insert(m.vg.clone()) {
            continue;
        }
        let missing = m
            .pv_ids
            .iter()
            .filter(|id| !present.contains(id.as_str()))
            .count();
        if missing == 0 {
            continue;
        }
        let used = fstab.iter().any(|f| {
            !f.soft
                && match classify(&f.spec) {
                    Spec::Mapper(n) => split_mapper(n).is_some_and(|(v, _)| v == m.vg),
                    Spec::VgLv(v, _) => v == m.vg,
                    _ => false,
                }
        });
        report.push(
            Finding::new(
                "MDISK-005",
                CAT,
                if used { Severity::High } else { Severity::Medium },
                Confidence::Confirmed,
                "LVM volume group is missing physical volumes",
                "Supply the disks that hold the other physical volumes. A partial VG cannot activate its logical volumes unless they sit wholly on the PVs present.",
            )
            .detail(format!(
                "Volume group `{}` has {} physical volume(s) in its metadata; {missing} not on the supplied disks (a PV was seen on {}). {}",
                m.vg,
                m.pv_ids.len(),
                disk_label(set, di),
                if used { "A required fstab mount uses it." } else { "" }
            ))
            .subject(m.vg.clone()),
        );
    }
}

fn unreferenced(
    set: &DiskSet,
    fstab: &[FstabEntry],
    crypttab: &[CryptEntry],
    arrays: &[MdArray],
    report: &mut AuditReport,
) {
    // Kernel names cannot be mapped to a disk without guessing; stay quiet.
    if fstab
        .iter()
        .any(|f| matches!(classify(&f.spec), Spec::Kernel(_)))
        || crypttab
            .iter()
            .any(|c| matches!(classify(&c.source), Spec::Kernel(_)))
    {
        return;
    }
    let referenced = |p: &DevProbe| {
        let by = |s: &str| match classify(s) {
            Spec::Uuid(v) => p.uuid.as_deref().is_some_and(|u| norm(u) == norm(v)),
            Spec::Label(v) => p.label.as_deref() == Some(v),
            Spec::PartUuid(v) => p.partuuid.as_deref().is_some_and(|u| norm(u) == norm(v)),
            _ => false,
        };
        fstab.iter().any(|f| by(&f.spec))
            || crypttab.iter().any(|c| by(&c.source))
            || arrays.iter().any(|a| {
                a.uuid
                    .as_deref()
                    .is_some_and(|u| p.uuid.as_deref().is_some_and(|pu| norm(pu) == norm(u)))
            })
    };
    for (di, d) in set.disks.iter().enumerate() {
        if d.role == DiskRole::Root {
            continue;
        }
        for p in &d.parts {
            let kind = match p.fstype.as_deref() {
                None | Some("") | Some("swap") | Some("LVM2_member") | Some("vfat") => continue,
                Some("crypto_LUKS") => "LUKS container",
                Some("linux_raid_member") => "md RAID member",
                Some(_) => "filesystem",
            };
            if p.uuid.is_none() && p.label.is_none() || referenced(p) {
                continue;
            }
            report.push(
                Finding::new(
                    "MDISK-020",
                    CAT,
                    Severity::Info,
                    Confidence::Heuristic,
                    format!("{kind} on a supplied disk is not referenced by the root disk"),
                    "Add an fstab/crypttab/mdadm.conf entry if the guest should use it, or leave it out of the disk set if it is not part of this VM.",
                )
                .detail(format!(
                    "{} partition {} ({}) has no matching fstab, crypttab or mdadm.conf reference.",
                    disk_label(set, di),
                    p.partnum.map(|n| n.to_string()).unwrap_or_else(|| "(whole disk)".into()),
                    p.fstype.as_deref().unwrap_or("?")
                ))
                .subject(
                    p.uuid
                        .as_deref()
                        .map(|u| format!("UUID={u}"))
                        .or_else(|| p.label.as_deref().map(|l| format!("LABEL={l}")))
                        .unwrap_or_default(),
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::root::fixture::Tree;
    use super::*;

    fn part(n: u32, fstype: &str, uuid: &str) -> DevProbe {
        DevProbe {
            dev: format!("sda{n}"),
            partnum: Some(n),
            fstype: Some(fstype.into()),
            uuid: Some(uuid.into()),
            ..Default::default()
        }
    }

    fn disk(path: &str, role: DiskRole, parts: Vec<DevProbe>) -> DiskInfo {
        DiskInfo {
            path: path.into(),
            role,
            probed: true,
            parts,
        }
    }

    fn run(tree: &Tree, set: &DiskSet, boot: bool) -> AuditReport {
        let mut r = AuditReport::new("x");
        audit_multidisk(&tree.root(), set, boot, &mut r);
        r.finish();
        r
    }

    fn ids(r: &AuditReport) -> Vec<&str> {
        r.findings.iter().map(|f| f.id.as_str()).collect()
    }

    #[test]
    fn kernel_names_map_to_disk_index() {
        assert_eq!(kernel_name("/dev/sda"), Some((0, None)));
        assert_eq!(kernel_name("/dev/vdb1"), Some((1, Some(1))));
        assert_eq!(kernel_name("/dev/xvdc2"), Some((2, Some(2))));
        assert_eq!(kernel_name("/dev/sdaa"), Some((26, None)));
        assert_eq!(kernel_name("/dev/nvme1n1p3"), Some((1, Some(3))));
        assert_eq!(kernel_name("/dev/mapper/x"), None);
        assert_eq!(kernel_name("/dev/sd"), None);
    }

    #[test]
    fn mapper_names_unescape() {
        assert_eq!(
            split_mapper("vg0-data"),
            Some(("vg0".into(), "data".into()))
        );
        assert_eq!(
            split_mapper("my--vg-lv--1"),
            Some(("my-vg".into(), "lv-1".into()))
        );
        assert_eq!(split_mapper("cryptroot"), None);
    }

    #[test]
    fn fstab_missing_data_disk_severity_follows_nofail() {
        let t = Tree::new();
        t.file(
            "/etc/fstab",
            "UUID=ROOT / ext4 defaults 0 1\n\
             UUID=DATA /data xfs defaults 0 2\n\
             UUID=OPT /opt xfs defaults,nofail 0 2\n\
             UUID=SWAP none swap sw 0 0\n\
             LABEL=gone /g ext4 defaults 0 2\n",
        );
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![part(1, "ext4", "ROOT")]),
                disk("b.img", DiskRole::InventoryOnly, vec![]),
            ],
        };
        let r = run(&t, &set, false);
        let m: Vec<_> = r.findings.iter().filter(|f| f.id == "MDISK-001").collect();
        assert_eq!(m.len(), 4);
        let sev = |s: &str| {
            m.iter()
                .find(|f| f.subject.as_deref() == Some(s))
                .unwrap()
                .severity
        };
        assert_eq!(sev("UUID=DATA"), Severity::High);
        assert_eq!(sev("UUID=OPT"), Severity::Low);
        assert_eq!(sev("UUID=SWAP"), Severity::Medium);
        assert!(m[0].detail.contains("b.img"));
        // The boot rules own these when they run in the same report.
        assert!(!ids(&run(&t, &set, true)).contains(&"MDISK-001"));
    }

    #[test]
    fn nothing_reported_when_all_disks_supplied_and_resolved() {
        let t = Tree::new();
        t.file(
            "/etc/fstab",
            "UUID=ROOT / ext4 defaults 0 1\nPARTUUID=pp-1 /data xfs defaults 0 2\n",
        );
        let mut data = part(1, "xfs", "D1");
        data.partuuid = Some("PP-1".into());
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![part(1, "ext4", "root")]),
                disk("b.img", DiskRole::InventoryOnly, vec![data]),
            ],
        };
        let r = run(&t, &set, false);
        assert!(r.findings.is_empty(), "{:?}", r.findings);
        // The disk listing is always a note.
        assert!(r
            .notes
            .iter()
            .any(|n| n.contains("disk #2 (b.img)") && n.contains("not mounted")));
    }

    #[test]
    fn kernel_names_unstable_and_past_the_end() {
        let t = Tree::new();
        t.file(
            "/etc/fstab",
            "/dev/vda1 / ext4 defaults 0 1\n/dev/vdb1 /data xfs defaults 0 2\n/dev/vdc1 /x ext4 nofail 0 2\n",
        );
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![part(1, "ext4", "r")]),
                disk(
                    "b.img",
                    DiskRole::InventoryOnly,
                    vec![part(1, "xfs", "DATA-UUID")],
                ),
            ],
        };
        let r = run(&t, &set, false);
        assert_eq!(r.findings.iter().filter(|f| f.id == "MDISK-010").count(), 2);
        let b = r
            .findings
            .iter()
            .find(|f| f.subject.as_deref() == Some("/dev/vdb1"))
            .unwrap();
        assert!(b.detail.contains("UUID=DATA-UUID"));
        let past = r.findings.iter().find(|f| f.id == "MDISK-006").unwrap();
        assert_eq!(past.severity, Severity::Low); // nofail
                                                  // Single disk: names are not judged.
        let single = DiskSet {
            disks: vec![disk("a.img", DiskRole::Root, vec![])],
        };
        assert!(run(&t, &single, false).findings.is_empty());
    }

    #[test]
    fn crypttab_missing_source() {
        let t = Tree::new();
        t.file(
            "/etc/crypttab",
            "vault UUID=LUKS-1 /root/key luks\nscratch UUID=LUKS-2 none luks,nofail\nok UUID=LUKS-3 none luks\n",
        );
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![]),
                disk(
                    "b.img",
                    DiskRole::InventoryOnly,
                    vec![part(2, "crypto_LUKS", "luks-3")],
                ),
            ],
        };
        let r = run(&t, &set, false);
        let c: Vec<_> = r.findings.iter().filter(|f| f.id == "MDISK-002").collect();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].severity, Severity::High);
        assert_eq!(c[1].severity, Severity::Low);
    }

    fn md(n: u32, uuid: &str) -> DevProbe {
        part(n, "linux_raid_member", uuid)
    }

    #[test]
    fn mdadm_missing_and_degraded() {
        let t = Tree::new();
        t.file(
            "/etc/mdadm/mdadm.conf",
            "DEVICE partitions\nARRAY /dev/md0 metadata=1.2 level=raid1 num-devices=2 UUID=aaaa:bbbb:cccc:dddd\nARRAY /dev/md1 level=raid0 num-devices=2\n   UUID=1111:2222:3333:4444\nARRAY /dev/md2 UUID=9999:9999:9999:9999\n",
        );
        t.file("/etc/fstab", "/dev/md2 /bulk ext4 defaults 0 2\n");
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![md(1, "AAAA:BBBB:CCCC:DDDD")]),
                disk(
                    "b.img",
                    DiskRole::InventoryOnly,
                    vec![md(1, "11112222:33334444")],
                ),
            ],
        };
        let r = run(&t, &set, false);
        let md0 = r
            .findings
            .iter()
            .find(|f| f.subject.as_deref() == Some("/dev/md0"))
            .unwrap();
        assert_eq!(
            (md0.id.as_str(), md0.severity),
            ("MDISK-004", Severity::Medium)
        );
        let md1 = r
            .findings
            .iter()
            .find(|f| f.subject.as_deref() == Some("/dev/md1"))
            .unwrap();
        assert_eq!(
            (md1.id.as_str(), md1.severity),
            ("MDISK-004", Severity::High)
        );
        let md2 = r
            .findings
            .iter()
            .find(|f| f.subject.as_deref() == Some("/dev/md2"))
            .unwrap();
        assert_eq!(
            (md2.id.as_str(), md2.severity),
            ("MDISK-003", Severity::High)
        );
    }

    const VG_TEXT: &str = r#"
contents = "Text Format Volume Group"
vg0 {
id = "vgid-1"
seqno = 3
physical_volumes {
pv0 {
id = "AAAAAA-1111-2222-3333-4444-5555-666666"
device = "/dev/vda2"
}
pv1 {
id = "BBBBBB-1111-2222-3333-4444-5555-666666"
device = "/dev/vdb1"
}
}
logical_volumes {
root {
id = "lv-1"
}
data {
id = "lv-2"
}
}
}
"#;

    #[test]
    fn lvm_text_parses_vg_pvs_and_lvs() {
        let m = parse_lvm_text(VG_TEXT).unwrap();
        assert_eq!(m.vg, "vg0");
        assert_eq!(m.pv_ids.len(), 2);
        assert_eq!(m.pv_ids[0], "aaaaaa11112222333344445555666666");
        assert_eq!(m.lvs, vec!["root", "data"]);
        assert!(parse_lvm_text("garbage").is_none());
    }

    fn pv(vg_text: &str, uuid32: &str) -> Vec<u8> {
        let mut b = vec![0u8; 1 << 20];
        b[512..520].copy_from_slice(LVM_LABEL);
        let h = 512 + 32;
        b[h..h + 32].copy_from_slice(uuid32.as_bytes());
        // device size, no data areas, one metadata area at 4096.
        let p = h + 32 + 8;
        b[p..p + 16].copy_from_slice(&[0; 16]);
        b[p + 16..p + 24].copy_from_slice(&4096u64.to_le_bytes());
        b[4096 + 4..4096 + 20].copy_from_slice(LVM_MDA_MAGIC);
        let text = vg_text.as_bytes();
        b[4096 + 40..4096 + 48].copy_from_slice(&512u64.to_le_bytes());
        b[4096 + 48..4096 + 56].copy_from_slice(&(text.len() as u64).to_le_bytes());
        b[4096 + 512..4096 + 512 + text.len()].copy_from_slice(text);
        b
    }

    #[test]
    fn lvm_pv_label_and_metadata_area() {
        let m = parse_lvm_pv(&pv(VG_TEXT, "AAAAAA11112222333344445555666666")).unwrap();
        assert_eq!(m.vg, "vg0");
        assert!(parse_lvm_pv(&[0u8; 8192]).is_none());
        // Truncated buffers and hostile offsets must not panic.
        assert!(parse_lvm_pv(&pv(VG_TEXT, "AAAAAA11112222333344445555666666")[..600]).is_none());
        let mut bad = pv(VG_TEXT, "AAAAAA11112222333344445555666666");
        bad[4096 + 40..4096 + 48].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse_lvm_pv(&bad).is_none());
    }

    fn lvm_probe(this: &str) -> DevProbe {
        let mut m = parse_lvm_text(VG_TEXT).unwrap();
        m.this_pv = this.into();
        DevProbe {
            dev: "x".into(),
            partnum: Some(2),
            fstype: Some("LVM2_member".into()),
            lvm: Some(m),
            ..Default::default()
        }
    }

    #[test]
    fn partial_vg_and_lv_references() {
        let t = Tree::new();
        t.file(
            "/etc/fstab",
            "/dev/mapper/vg0-data /data xfs defaults 0 2\n/dev/vg0/scratch /s xfs nofail 0 2\n/dev/mapper/vgx-lv /x xfs nofail 0 2\n",
        );
        let set = DiskSet {
            disks: vec![
                disk(
                    "a.img",
                    DiskRole::Root,
                    vec![lvm_probe("aaaaaa11112222333344445555666666")],
                ),
                disk("b.img", DiskRole::InventoryOnly, vec![]),
            ],
        };
        let r = run(&t, &set, true);
        let p = r.findings.iter().find(|f| f.id == "MDISK-005").unwrap();
        assert_eq!(p.severity, Severity::High);
        assert_eq!(p.confidence, Confidence::Confirmed);
        assert!(p.detail.contains("1 not on the supplied disks"));
        // LV not in VG (scratch) and VG not found (vgx).
        let l: Vec<_> = r.findings.iter().filter(|f| f.id == "MDISK-001").collect();
        assert_eq!(l.len(), 2);
        assert!(l
            .iter()
            .any(|f| f.title.contains("not in its volume group")));
        // Both PVs supplied: no partial VG.
        let full = DiskSet {
            disks: vec![
                disk(
                    "a.img",
                    DiskRole::Root,
                    vec![lvm_probe("aaaaaa11112222333344445555666666")],
                ),
                disk(
                    "b.img",
                    DiskRole::InventoryOnly,
                    vec![lvm_probe("bbbbbb11112222333344445555666666")],
                ),
            ],
        };
        assert!(!ids(&run(&t, &full, true)).contains(&"MDISK-005"));
    }

    #[test]
    fn unreadable_disk_suppresses_missing_findings() {
        let t = Tree::new();
        t.file("/etc/fstab", "UUID=NOPE /data xfs defaults 0 2\n");
        let mut b = disk("b.img", DiskRole::InventoryOnly, vec![]);
        b.probed = false;
        let set = DiskSet {
            disks: vec![disk("a.img", DiskRole::Root, vec![]), b],
        };
        let r = run(&t, &set, false);
        assert!(r.findings.is_empty());
        assert!(r.notes.iter().any(|n| n.contains("could not be read")));
    }

    #[test]
    fn unreferenced_extra_disk_filesystem_is_info() {
        let t = Tree::new();
        t.file("/etc/fstab", "UUID=ROOT / ext4 defaults 0 1\n");
        let set = DiskSet {
            disks: vec![
                disk("a.img", DiskRole::Root, vec![part(1, "ext4", "ROOT")]),
                disk(
                    "b.img",
                    DiskRole::InventoryOnly,
                    vec![part(1, "xfs", "STRAY")],
                ),
            ],
        };
        let r = run(&t, &set, false);
        assert_eq!(ids(&r), vec!["MDISK-020"]);
        assert_eq!(r.findings[0].severity, Severity::Info);
    }
}
