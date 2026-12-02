// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Offline image audit: hardening rules and boot-readiness checks that run
//! over a *mounted, read-only* guest root without booting it and without any
//! agent.
//!
//! Design rules (see `docs/features/offline-audit.md`):
//!
//! * Read-only. Nothing in this module writes to the guest tree.
//! * Hostile input is expected: every read goes through [`GuestRoot`], which
//!   confines symlinks to the guest root, refuses non-regular files (FIFOs,
//!   devices) and enforces file-size, directory fan-out and include-depth caps.
//! * Findings carry a [`Confidence`]: a check that cannot be proven offline is
//!   reported as `Likely` or `Heuristic`, never as `Confirmed`.
//! * Secrets are never copied into a report: only names, locations and counts.

pub mod boot_ready;
pub mod cloudinit;
pub mod diff;
pub mod finding;
pub mod hardening;
pub mod identity;
pub mod multidisk;
pub mod network;
pub mod root;
pub mod rules;
pub mod sarif;
pub mod telecom;
pub mod waivers;

pub use boot_ready::{audit_boot_readiness, KnownFilesystem};
pub use cloudinit::audit_cloudinit;
pub use diff::{diff_reports, AuditDiff, AuditVerdict, AUDIT_DIFF_SCHEMA};
pub use finding::{AuditReport, Confidence, Finding, Severity, AUDIT_SCHEMA};
pub use hardening::audit_hardening;
pub use identity::audit_identity;
pub use multidisk::{audit_multidisk, DevProbe, DiskInfo, DiskRole, DiskSet, LvmMeta};
pub use network::audit_network_config;
pub use root::{GuestRoot, Limits, ReadOutcome};
pub use rules::{CustomRule, RuleSet};
pub use sarif::to_sarif;
pub use telecom::audit_telecom;
pub use waivers::{apply_baseline, WaivedFinding, Waiver, WaiverSet, WaiverSummary};

/// Which rule sets to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditScope {
    Hardening,
    Boot,
    /// Baked-in identity and leftover state (machine-id, history, leases...).
    Identity,
    /// Telecom / NFV data-plane readiness (hugepages, isolation, IOMMU, VFIO,
    /// NIC drivers, tuned). Opt-in: **not** part of `All`.
    Telecom,
    /// Multi-NIC network-config validation (cloud-init, netplan, NM, ifupdown).
    Network,
    /// Cross-disk storage checks for a VM with several disks (fstab, crypttab,
    /// mdadm.conf, LVM against all supplied disks). Needs the disk inventory,
    /// so [`run_audit`] does nothing for it; `image-audit DISK1 DISK2 ...`
    /// runs it, and runs it under `All` when more than one disk is given.
    Multidisk,
    /// Offline cloud-init configuration and NoCloud seed validation.
    CloudInit,
    /// Hardening, boot, identity, network and cloud-init. Telecom is deliberately excluded.
    All,
}

impl AuditScope {
    pub fn parse(s: &str) -> anyhow::Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "hardening" => Ok(Self::Hardening),
            "boot" => Ok(Self::Boot),
            "identity" => Ok(Self::Identity),
            "cloudinit" | "cloud-init" => Ok(Self::CloudInit),
            "telecom" => Ok(Self::Telecom),
            "network" => Ok(Self::Network),
            "multidisk" => Ok(Self::Multidisk),
            "all" => Ok(Self::All),
            other => {
                anyhow::bail!(
                    "unknown audit scope `{other}` (hardening, boot, identity, network, cloudinit, multidisk, telecom, all)"
                )
            }
        }
    }
}

/// Run the selected rule sets over `root` and build one report.
pub fn run_audit(
    root: &GuestRoot,
    scope: AuditScope,
    known_fs: &[KnownFilesystem],
    image: &str,
) -> AuditReport {
    let mut report = AuditReport::new(image);
    if matches!(scope, AuditScope::Hardening | AuditScope::All) {
        audit_hardening(root, &mut report);
    }
    if matches!(scope, AuditScope::Boot | AuditScope::All) {
        audit_boot_readiness(root, known_fs, &mut report);
    }
    if matches!(scope, AuditScope::Network | AuditScope::All) {
        audit_network_config(root, &mut report);
    }
    if matches!(scope, AuditScope::Identity | AuditScope::All) {
        audit_identity(root, &mut report);
    }
    if matches!(scope, AuditScope::CloudInit | AuditScope::All) {
        audit_cloudinit(root, &mut report);
    }
    if scope == AuditScope::Telecom {
        audit_telecom(root, &mut report);
    }
    report.finish();
    report
}
