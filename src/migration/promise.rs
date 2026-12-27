// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Promise check: what a VM was doing before a migration, and whether it still does.
//!
//! A promise is something observed on the running VM: a service that runs, a TCP
//! port that listens, a filesystem that is mounted, a peer it was connected to.
//! A section that could not be read is `None`, and is reported as not checked
//! rather than broken.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Promises {
    /// Running services.
    #[serde(default)]
    pub services: Option<BTreeSet<String>>,
    /// Listening TCP ports, leaving out the ephemeral range, which changes on every boot.
    #[serde(default)]
    pub ports: Option<BTreeSet<u16>>,
    /// Mountpoints of disk and network filesystems. Device names are expected to change.
    #[serde(default)]
    pub mounts: Option<BTreeSet<String>>,
    /// `address:port` of hosts this VM had open connections to.
    #[serde(default)]
    pub peers: Option<BTreeSet<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseKind {
    Service,
    Port,
    Mount,
    Peer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseStatus {
    Kept,
    Broken,
    /// Gone because the migration removes it (source hypervisor tools).
    ExpectedGone,
    /// A peer with no connection right now. It may simply not have reconnected.
    NotSeen,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromiseResult {
    pub kind: PromiseKind,
    pub name: String,
    pub status: PromiseStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromiseReport {
    pub kept: usize,
    pub broken: usize,
    /// Everything that is not kept, broken first. Kept promises are only counted.
    pub not_kept: Vec<PromiseResult>,
    /// Sections that could not be compared.
    pub unchecked: Vec<PromiseKind>,
}

/// Services of the source hypervisor, which should not run after leaving it.
const SOURCE_TOOLS: &[&str] = &[
    "open-vm-tools.service",
    "vmtoolsd.service",
    "vgauth.service",
    "vgauthd.service",
    "vmware-tools.service",
];

fn compare_section<T: Ord + ToString>(
    report: &mut PromiseReport,
    kind: PromiseKind,
    before: &Option<BTreeSet<T>>,
    after: &Option<BTreeSet<T>>,
) {
    let (Some(before), Some(after)) = (before, after) else {
        report.unchecked.push(kind);
        return;
    };
    for item in before {
        if after.contains(item) {
            report.kept += 1;
            continue;
        }
        let name = item.to_string();
        let status = match kind {
            PromiseKind::Peer => PromiseStatus::NotSeen,
            PromiseKind::Service if SOURCE_TOOLS.contains(&name.as_str()) => {
                PromiseStatus::ExpectedGone
            }
            _ => PromiseStatus::Broken,
        };
        if status == PromiseStatus::Broken {
            report.broken += 1;
        }
        report.not_kept.push(PromiseResult { kind, name, status });
    }
}

/// Which of the promises recorded `before` still hold `after`.
pub fn compare(before: &Promises, after: &Promises) -> PromiseReport {
    let mut report = PromiseReport::default();
    compare_section(
        &mut report,
        PromiseKind::Service,
        &before.services,
        &after.services,
    );
    compare_section(&mut report, PromiseKind::Port, &before.ports, &after.ports);
    compare_section(
        &mut report,
        PromiseKind::Mount,
        &before.mounts,
        &after.mounts,
    );
    compare_section(&mut report, PromiseKind::Peer, &before.peers, &after.peers);
    report
        .not_kept
        .sort_by_key(|r| r.status != PromiseStatus::Broken);
    report
}

/// Ports listening and peers connected to, from `/proc/net/tcp` and `tcp6` text.
/// A connection whose local port is listening was made to us, so it is not a peer.
fn parse_tcp(tables: &[String], ephemeral: (u16, u16)) -> (BTreeSet<u16>, BTreeSet<String>) {
    let mut listening = BTreeSet::new();
    let mut established = Vec::new();
    for line in tables.iter().flat_map(|t| t.lines().skip(1)) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(local), Some(remote), Some(state)) =
            (fields.get(1), fields.get(2), fields.get(3))
        else {
            continue;
        };
        let (Some((_, local_port)), Some(remote)) = (parse_addr(local), parse_addr(remote)) else {
            continue;
        };
        match *state {
            "0A" => {
                listening.insert(local_port);
            }
            "01" => established.push((local_port, remote)),
            _ => {}
        }
    }
    let peers = established
        .into_iter()
        .filter(|(local, (ip, _))| !listening.contains(local) && !ip.is_loopback())
        .map(|(_, (ip, port))| std::net::SocketAddr::new(ip, port).to_string())
        .collect();
    listening.retain(|p| !(ephemeral.0..=ephemeral.1).contains(p));
    (listening, peers)
}

/// `0100007F:0016` as the kernel prints it: 32-bit words in host byte order.
fn parse_addr(text: &str) -> Option<(std::net::IpAddr, u16)> {
    let (addr, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let mut bytes = Vec::with_capacity(16);
    for i in (0..addr.len()).step_by(8) {
        let word = u32::from_str_radix(addr.get(i..i + 8)?, 16).ok()?;
        bytes.extend_from_slice(&word.to_ne_bytes());
    }
    let ip = match bytes.len() {
        4 => std::net::IpAddr::from(<[u8; 4]>::try_from(bytes).ok()?),
        16 => std::net::IpAddr::from(<[u8; 16]>::try_from(bytes).ok()?).to_canonical(),
        _ => return None,
    };
    Some((ip, port))
}

/// Disk and network filesystems in `/proc/mounts` text.
fn parse_mounts(text: &str) -> BTreeSet<String> {
    const KEPT: &[&str] = &[
        "ext2",
        "ext3",
        "ext4",
        "xfs",
        "btrfs",
        "vfat",
        "ntfs",
        "ntfs3",
        "zfs",
        "nfs",
        "nfs4",
        "cifs",
        "ceph",
        "glusterfs",
    ];
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace().skip(1);
            let (point, fstype) = (fields.next()?, fields.next()?);
            let transient = ["/run/", "/var/lib/kubelet/", "/var/lib/docker/"]
                .iter()
                .any(|p| point.starts_with(p));
            (KEPT.contains(&fstype) && !transient).then(|| point.replace("\\040", " "))
        })
        .collect()
}

/// Record what the running VM is doing now.
#[cfg(feature = "agent")]
pub fn collect(evidence: &crate::evidence::EvidenceSnapshot) -> Promises {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    let ephemeral = read("/proc/sys/net/ipv4/ip_local_port_range")
        .and_then(|s| {
            let mut n = s.split_whitespace().map(str::parse::<u16>);
            Some((n.next()?.ok()?, n.next()?.ok()?))
        })
        .unwrap_or((32768, 60999));
    let (ports, peers) = match read("/proc/net/tcp") {
        Some(v4) => {
            let tables = [v4, read("/proc/net/tcp6").unwrap_or_default()];
            let (ports, peers) = parse_tcp(&tables, ephemeral);
            (Some(ports), Some(peers))
        }
        None => (None, None),
    };
    // No running services at all means the list could not be read.
    let services: BTreeSet<String> = evidence
        .systemd
        .as_ref()
        .and_then(|s| s.runtime.as_ref())
        .map(|r| {
            r.units
                .iter()
                .filter(|u| u.name.ends_with(".service") && u.sub_state == "running")
                // Per-login services come and go with the people logged in.
                .filter(|u| !u.name.starts_with("user@"))
                .map(|u| u.name.clone())
                .collect()
        })
        .unwrap_or_default();
    Promises {
        services: (!services.is_empty()).then_some(services),
        ports,
        mounts: read("/proc/mounts").map(|m| parse_mounts(&m)),
        peers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set<T: Ord + Clone>(items: &[T]) -> Option<BTreeSet<T>> {
        Some(items.iter().cloned().collect())
    }

    fn names(items: &[&str]) -> Option<BTreeSet<String>> {
        Some(items.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn a_stopped_service_and_a_closed_port_are_broken() {
        let before = Promises {
            services: names(&["nginx.service", "ssh.service", "open-vm-tools.service"]),
            ports: set(&[22, 443]),
            mounts: names(&["/", "/data"]),
            peers: names(&["10.0.0.9:5432"]),
        };
        let after = Promises {
            services: names(&["ssh.service"]),
            ports: set(&[22]),
            mounts: names(&["/", "/data"]),
            peers: names(&[]),
        };
        let report = compare(&before, &after);
        assert_eq!((report.kept, report.broken), (4, 2));
        let status = |name: &str| {
            report
                .not_kept
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.status)
        };
        assert_eq!(status("nginx.service"), Some(PromiseStatus::Broken));
        assert_eq!(status("443"), Some(PromiseStatus::Broken));
        assert_eq!(
            status("open-vm-tools.service"),
            Some(PromiseStatus::ExpectedGone)
        );
        assert_eq!(status("10.0.0.9:5432"), Some(PromiseStatus::NotSeen));
        assert_eq!(report.not_kept[0].status, PromiseStatus::Broken);
    }

    #[test]
    fn an_unreadable_section_is_unchecked_not_broken() {
        let before = Promises {
            services: names(&["nginx.service"]),
            ..Default::default()
        };
        let report = compare(&before, &Promises::default());
        assert_eq!(report.broken, 0);
        assert!(report.unchecked.contains(&PromiseKind::Service));
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn tcp_tables_give_listening_ports_and_outbound_peers() {
        let v4 = "header\n\
            0: 00000000:0016 00000000:0000 0A 0\n\
            1: 00000000:9C40 00000000:0000 0A 0\n\
            2: 0500000A:0016 0700000A:D431 01 0\n\
            3: 0500000A:C001 0900000A:1538 01 0\n\
            4: 0100007F:C002 0100007F:0016 01 0\n";
        let v6 = "header\n\
            0: 0000000000000000FFFF00000500000A:C003 0000000000000000FFFF00000800000A:01BB 01 0\n";
        let (ports, peers) = parse_tcp(&[v4.into(), v6.into()], (32768, 60999));
        assert_eq!(Some(ports), set(&[22]));
        assert_eq!(Some(peers), names(&["10.0.0.8:443", "10.0.0.9:5432"]));
    }

    #[test]
    fn only_disk_and_network_mounts_count() {
        let mounts = parse_mounts(
            "/dev/vda1 / ext4 rw 0 0\nproc /proc proc rw 0 0\nfs:/x /srv/my\\040data nfs4 rw 0 0\n/dev/sdb /run/media/x vfat rw 0 0\n",
        );
        assert_eq!(Some(mounts), names(&["/", "/srv/my data"]));
    }
}
