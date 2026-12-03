// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! `guestkit image-audit` and `guestkit image-audit-diff`: offline hardening
//! and boot-readiness audit of a disk image, and a machine-readable diff of
//! two such audits. Read-only: the image is opened and mounted read-only.

use super::{init_guestfs_ro, mount_all_ro};
use crate::offline::{
    apply_baseline, audit_multidisk, diff_reports, run_audit, to_sarif, AuditDiff, AuditReport,
    AuditScope, AuditVerdict, DevProbe, DiskInfo, DiskRole, DiskSet, GuestRoot, KnownFilesystem,
    RuleSet, Severity, WaiverSet, AUDIT_SCHEMA,
};
use anyhow::{Context, Result};
use owo_colors::OwoColorize;
use std::path::{Path, PathBuf};

/// Inventory of the image's filesystems (UUID/label) for fstab/root= resolution.
fn known_filesystems(g: &mut crate::Guestfs, root_dev: &str) -> Vec<KnownFilesystem> {
    let mut devices: Vec<String> = Vec::new();
    if let Ok(fs) = g.list_filesystems() {
        devices.extend(fs.keys().cloned());
    }
    if let Ok(mp) = g.inspect_get_mountpoints(root_dev) {
        devices.extend(mp.values().cloned());
    }
    // Partitions with no filesystem the in-process parser knows still carry tags.
    devices.extend(g.list_partitions().unwrap_or_default());
    devices.sort();
    devices.dedup();
    devices
        .into_iter()
        .map(|d| {
            // blkid reads XFS, FAT, btrfs and swap tags; the in-process parser
            // only knows ext labels and UUIDs, so it is the fallback.
            let tags: std::collections::HashMap<String, String> =
                g.blkid(&d).unwrap_or_default().into_iter().collect();
            let uuid = tags.get("UUID").cloned();
            let label = tags.get("LABEL").cloned();
            let uuid = uuid.or_else(|| g.vfs_uuid(&d).ok().filter(|s| !s.is_empty()));
            let label = label.or_else(|| g.vfs_label(&d).ok().filter(|s| !s.is_empty()));
            KnownFilesystem {
                partuuid: tags.get("PARTUUID").cloned(),
                device: d,
                uuid,
                label,
            }
        })
        .collect()
}

/// Extra inputs of `image-audit` beyond the image and scope.
#[derive(Debug, Default, Clone)]
pub struct ImageAuditExtras<'a> {
    /// YAML file with user rules (`--rules`).
    pub rules: Option<&'a Path>,
    /// YAML file with waivers (`--waivers`).
    pub waivers: Option<&'a Path>,
    /// Saved `image-audit -o json` report; findings already in it are suppressed.
    pub baseline: Option<&'a Path>,
}

/// Open `image` read-only, mount it, run the audit and return the report.
/// `image` may also be an already mounted guest root directory.
pub fn collect_image_audit(image: &Path, scope: AuditScope, verbose: bool) -> Result<AuditReport> {
    collect_image_audit_with(image, scope, &RuleSet::default(), verbose)
}

fn collect_image_audit_with(
    image: &Path,
    scope: AuditScope,
    rules: &RuleSet,
    verbose: bool,
) -> Result<AuditReport> {
    if image.is_dir() {
        // An already mounted (or extracted) guest root: same confined reader,
        // no libguestfs. Filesystem references cannot be resolved without an
        // image, which the boot rules report as unverifiable.
        let root = GuestRoot::new(image)
            .with_context(|| format!("guest root {} is not accessible", image.display()))?;
        let mut report = run_audit(&root, scope, &[], &image.display().to_string());
        report.note("audited a directory tree, not a disk image: filesystem UUID/label references could not be verified");
        rules.run(&root, &mut report);
        return Ok(report);
    }
    let resolved = crate::storage::resolve_to_local_path(
        image
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid path"))?,
    )
    .unwrap_or_else(|_| image.to_path_buf());
    let mut g = init_guestfs_ro(&resolved, verbose)?;
    let root_dev = mount_all_ro(&mut g).context("No operating system found in disk image")?;
    let known = known_filesystems(&mut g, &root_dev);
    let root_dir = g.guest_root_dir()?;
    let root = GuestRoot::new(&root_dir)
        .with_context(|| format!("guest root {} is not accessible", root_dir.display()))?;
    let mut report = run_audit(&root, scope, &known, &image.display().to_string());
    rules.run(&root, &mut report);
    let _ = g.shutdown();
    Ok(report)
}

/// Signatures of every partition (and the whole disk) of the disk the handle
/// has open. A probe that fails is skipped; the caller decides what a disk
/// with no records means.
fn probe_disk(g: &mut crate::Guestfs) -> (Vec<DevProbe>, bool) {
    let mut devs: Vec<(String, Option<u32>)> = Vec::new();
    for d in g.list_devices().unwrap_or_default() {
        devs.push((d, None));
    }
    for p in g.list_partitions().unwrap_or_default() {
        let n: Option<u32> = p
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .ok();
        devs.push((p, n));
    }
    let mut ok = false;
    let mut out = Vec::new();
    for (dev, partnum) in devs {
        let Ok(tags) = g.blkid(&dev) else { continue };
        ok = true;
        let tags: std::collections::HashMap<String, String> = tags.into_iter().collect();
        let fstype = tags.get("TYPE").cloned();
        let lvm = if fstype.as_deref() == Some("LVM2_member") {
            // First 2 MiB hold the label and the metadata area.
            g.resolve_block_device_path(&dev)
                .ok()
                .and_then(|p| {
                    use std::io::Read;
                    let mut buf = Vec::new();
                    std::fs::File::open(p)
                        .ok()?
                        .take(2 << 20)
                        .read_to_end(&mut buf)
                        .ok()?;
                    Some(buf)
                })
                .and_then(|b| crate::offline::multidisk::parse_lvm_pv(&b))
        } else {
            None
        };
        if fstype.is_none() && !tags.contains_key("PARTUUID") {
            continue;
        }
        out.push(DevProbe {
            dev: dev.trim_start_matches("/dev/").to_string(),
            partnum,
            fstype,
            uuid: tags.get("UUID").cloned(),
            label: tags.get("LABEL").cloned(),
            partuuid: tags.get("PARTUUID").cloned(),
            lvm,
        });
    }
    (out, ok)
}

/// Audit a VM given as several disks. Each disk is opened read-only on its own
/// (GuestKit attaches one disk per handle): the first one that carries an
/// operating system is mounted and audited; every other disk contributes its
/// filesystem, LUKS, md-RAID and LVM signatures. The union then replaces the
/// single-image inventory for fstab resolution and feeds the `multidisk` rules.
fn collect_multidisk(
    images: &[PathBuf],
    scope: AuditScope,
    rules: &RuleSet,
    verbose: bool,
) -> Result<AuditReport> {
    if let Some(d) = images.iter().find(|p| p.is_dir()) {
        anyhow::bail!(
            "{} is a directory: a mounted guest root cannot be combined with other disks (pass a single directory on its own)",
            d.display()
        );
    }
    let mut set = DiskSet::default();
    let mut primary: Option<(usize, crate::Guestfs)> = None;
    for (i, image) in images.iter().enumerate() {
        let resolved = crate::storage::resolve_to_local_path(
            image
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Invalid path"))?,
        )
        .unwrap_or_else(|_| image.to_path_buf());
        let mut info = DiskInfo {
            path: image.display().to_string(),
            role: DiskRole::InventoryOnly,
            probed: false,
            parts: Vec::new(),
        };
        match init_guestfs_ro(&resolved, verbose) {
            Ok(mut g) => {
                let (parts, ok) = probe_disk(&mut g);
                info.parts = parts;
                info.probed = ok;
                if primary.is_none() {
                    if let Some(_root_dev) = mount_all_ro(&mut g) {
                        info.role = DiskRole::Root;
                        primary = Some((i, g));
                        set.disks.push(info);
                        continue;
                    }
                }
                let _ = g.shutdown();
            }
            Err(e) => {
                log::warn!("could not open {}: {e:#}", image.display());
            }
        }
        set.disks.push(info);
    }
    let Some((_, mut g)) = primary else {
        anyhow::bail!(
            "No operating system found on any of the {} supplied disk(s). A root filesystem on LVM or md RAID that spans disks cannot be mounted one disk at a time; audit the root disk on its own",
            images.len()
        );
    };
    let known: Vec<KnownFilesystem> = set
        .disks
        .iter()
        .flat_map(|d| d.parts.iter())
        .map(|p| KnownFilesystem {
            device: p.dev.clone(),
            uuid: p.uuid.clone(),
            label: p.label.clone(),
            partuuid: p.partuuid.clone(),
        })
        .collect();
    let root_dir = g.guest_root_dir()?;
    let root = GuestRoot::new(&root_dir)
        .with_context(|| format!("guest root {} is not accessible", root_dir.display()))?;
    let names = images
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" + ");
    let boot_runs = matches!(scope, AuditScope::Boot | AuditScope::All);
    let mut report = run_audit(&root, scope, &known, &names);
    if matches!(scope, AuditScope::Multidisk) || (scope == AuditScope::All && images.len() > 1) {
        audit_multidisk(&root, &set, boot_runs, &mut report);
        report.finish();
    }
    rules.run(&root, &mut report);
    let _ = g.shutdown();
    Ok(report)
}

/// Audit plus the optional rules, waivers and baseline. Inputs are validated
/// before the image is opened so a typo fails fast.
pub fn build_image_audit(
    images: &[PathBuf],
    scope: AuditScope,
    extras: &ImageAuditExtras,
    verbose: bool,
) -> Result<AuditReport> {
    let rules = match extras.rules {
        Some(p) => RuleSet::load(p)?,
        None => RuleSet::default(),
    };
    let waivers = extras.waivers.map(WaiverSet::load).transpose()?;
    let baseline = match extras.baseline {
        Some(p) => Some(load_saved_report(p).ok_or_else(|| {
            anyhow::anyhow!(
                "baseline {} is not a saved `image-audit -o json` report (schema {AUDIT_SCHEMA})",
                p.display()
            )
        })?),
        None => None,
    };
    let mut report = match images {
        [] => anyhow::bail!("image-audit needs at least one disk image"),
        [one] if scope != AuditScope::Multidisk => {
            collect_image_audit_with(one, scope, &rules, verbose)?
        }
        many => collect_multidisk(many, scope, &rules, verbose)?,
    };
    if let Some(b) = &baseline {
        apply_baseline(&mut report, b);
    }
    if let Some(w) = &waivers {
        w.apply(&mut report, chrono::Utc::now().date_naive());
    }
    Ok(report)
}

/// Render a report as `text` (None), json, yaml or sarif.
pub fn render_audit(format: &str, report: &AuditReport) -> Result<Option<String>> {
    if format.eq_ignore_ascii_case("sarif") {
        return Ok(Some(format!(
            "{}\n",
            serde_json::to_string_pretty(&to_sarif(report))?
        )));
    }
    crate::cli::output::render_structured(format, report)
}

fn print_finding(f: &crate::offline::Finding) {
    let sev = format!("{:?}", f.severity).to_uppercase();
    let sev = match f.severity {
        Severity::Critical | Severity::High => sev.red().bold().to_string(),
        Severity::Medium => sev.yellow().to_string(),
        _ => sev.dimmed().to_string(),
    };
    println!("  [{sev}] {} {} ({:?})", f.id, f.title, f.confidence);
    if let Some(l) = &f.location {
        println!("      at {l}");
    }
    if !f.detail.is_empty() {
        println!("      {}", f.detail);
    }
    println!("      fix: {}", f.remediation);
}

fn print_report(r: &AuditReport) {
    println!("{}", "Offline Image Audit".bold().cyan());
    println!("  image: {}", r.image);
    println!(
        "  {} finding(s): {} critical, {} high, {} medium, {} low, {} info ({} rule groups)",
        r.findings.len(),
        r.counts.critical,
        r.counts.high,
        r.counts.medium,
        r.counts.low,
        r.counts.info,
        r.checks_run
    );
    for f in &r.findings {
        print_finding(f);
    }
    if !r.waived.is_empty() {
        println!("\n{} finding(s) waived or in baseline:", r.waived.len());
        for w in &r.waived {
            println!("  - {} {} ({})", w.finding.id, w.finding.title, w.reason);
        }
    }
    if !r.notes.is_empty() {
        println!("\n{}", "Limits of this audit:".yellow());
        for n in &r.notes {
            println!("  - {n}");
        }
    }
}

pub fn image_audit_command(
    image: &[PathBuf],
    scope: &str,
    output_format: &str,
    fail_on: Option<&str>,
    extras: &ImageAuditExtras,
    verbose: bool,
) -> Result<()> {
    if !output_format.eq_ignore_ascii_case("sarif") {
        crate::cli::output::StructuredFormat::parse(output_format)?;
    }
    let scope = AuditScope::parse(scope)?;
    let threshold = fail_on.map(Severity::parse).transpose()?;
    let report = build_image_audit(image, scope, extras, verbose)?;
    match render_audit(output_format, &report)? {
        Some(s) => print!("{s}"),
        None => print_report(&report),
    }
    if let Some(t) = threshold {
        let n = report.at_least(t);
        if n > 0 {
            eprintln!("image-audit: {n} finding(s) at or above {t:?}");
            std::process::exit(2);
        }
    }
    Ok(())
}

/// Load a saved audit report if `path` is JSON with the audit schema.
fn load_saved_report(path: &Path) -> Option<AuditReport> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let meta = f.metadata().ok()?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return None;
    }
    let mut buf = Vec::new();
    f.by_ref()
        .take(32 * 1024 * 1024)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return None;
    }
    let r: AuditReport = serde_json::from_slice(&buf).ok()?;
    (r.schema == AUDIT_SCHEMA).then_some(r)
}

fn report_for(path: &Path, scope: AuditScope, verbose: bool) -> Result<AuditReport> {
    match load_saved_report(path) {
        Some(r) => Ok(r),
        None => collect_image_audit(path, scope, verbose),
    }
}

fn print_diff(d: &AuditDiff) {
    println!("{}", "Offline Audit Diff".bold().cyan());
    println!("  old: {}\n  new: {}", d.old_image, d.new_image);
    println!(
        "  verdict: {:?}  (+{} new, -{} resolved, {} severity change(s), {} unchanged)",
        d.verdict,
        d.added.len(),
        d.resolved.len(),
        d.severity_changed.len(),
        d.unchanged
    );
    if !d.added.is_empty() {
        println!("\n{}", "New findings:".red());
        for f in &d.added {
            print_finding(f);
        }
    }
    for c in &d.severity_changed {
        println!(
            "  ~ {} {} {:?} -> {:?}",
            c.id,
            c.subject.as_deref().unwrap_or(""),
            c.from,
            c.to
        );
    }
    if !d.resolved.is_empty() {
        println!("\n{}", "Resolved:".green());
        for f in &d.resolved {
            println!(
                "  - {} {} {}",
                f.id,
                f.title,
                f.subject.as_deref().unwrap_or("")
            );
        }
    }
}

pub fn image_audit_diff_command(
    old: &Path,
    new: &Path,
    scope: &str,
    output_format: &str,
    fail_on_regression: Option<&str>,
    verbose: bool,
) -> Result<()> {
    crate::cli::output::StructuredFormat::parse(output_format)?;
    let scope = AuditScope::parse(scope)?;
    let threshold = fail_on_regression.map(Severity::parse).transpose()?;
    let a = report_for(old, scope, verbose)?;
    let b = report_for(new, scope, verbose)?;
    let diff = diff_reports(&a, &b);
    match crate::cli::output::render_structured(output_format, &diff)? {
        Some(s) => print!("{s}"),
        None => print_diff(&diff),
    }
    if let Some(t) = threshold {
        let n = diff.regressions_at_least(t);
        if n > 0 || (diff.verdict == AuditVerdict::Regressed && t == Severity::Info) {
            eprintln!("image-audit-diff: {n} regression(s) at or above {t:?}");
            std::process::exit(2);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_report_loading_is_strict() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("a.json");
        let mut r = AuditReport::new("img");
        r.finish();
        std::fs::write(&good, serde_json::to_string(&r).unwrap()).unwrap();
        assert!(load_saved_report(&good).is_some());

        // Wrong schema, not JSON, binary junk, a directory and a missing file
        // all fall through to "treat as a disk image" without panicking.
        let wrong = dir.path().join("b.json");
        std::fs::write(&wrong, r#"{"schema":"other","image":"x","checks_run":0,"findings":[],"notes":[],"counts":{"critical":0,"high":0,"medium":0,"low":0,"info":0}}"#).unwrap();
        assert!(load_saved_report(&wrong).is_none());
        let junk = dir.path().join("c.img");
        std::fs::write(&junk, [0u8, 1, 2, 0xff, b'{']).unwrap();
        assert!(load_saved_report(&junk).is_none());
        assert!(load_saved_report(dir.path()).is_none());
        assert!(load_saved_report(&dir.path().join("missing")).is_none());
    }

    #[test]
    fn unknown_formats_and_scopes_are_rejected_before_opening_the_image() {
        let missing = Path::new("/nonexistent/disk.img");
        assert!(image_audit_command(
            &[missing.to_path_buf()],
            "all",
            "jsno",
            None,
            &ImageAuditExtras::default(),
            false
        )
        .is_err());
        assert!(image_audit_command(
            &[missing.to_path_buf()],
            "bogus",
            "json",
            None,
            &ImageAuditExtras::default(),
            false
        )
        .is_err());
        assert!(image_audit_command(
            &[missing.to_path_buf()],
            "all",
            "json",
            Some("severe"),
            &ImageAuditExtras::default(),
            false
        )
        .is_err());
        assert!(image_audit_diff_command(missing, missing, "all", "table", None, false).is_err());
    }
}
