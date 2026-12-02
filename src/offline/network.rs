// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Offline multi-NIC network-config validation (`--scope network`).
//!
//! Parses the network configuration a guest will use on first boot without
//! executing anything from the image: cloud-init `network-config` (v1 and v2,
//! inline in `/etc/cloud/cloud.cfg*` and in the `/var/lib/cloud/seed` NoCloud
//! seeds), netplan, NetworkManager keyfiles, ifupdown and RHEL `ifcfg` files.
//! All of them are normalised into one small model, then checked for the
//! mistakes that break a VM when it moves to another hypervisor or is cloned.
//!
//! Already covered by `--scope boot` and deliberately not repeated here:
//! netplan YAML errors (BOOT-050), cloud-init YAML errors in `cloud.cfg.d`
//! (BOOT-040), MAC pins in netplan and `ifcfg` (BOOT-051), the existence of
//! `70-persistent-net.rules` (BOOT-052) and the netplan version (BOOT-053).
//! `NET-007` adds what is pinned and by which file.

use super::boot_ready::parse_yaml;
use super::finding::{AuditReport, Confidence, Finding, Severity};
use super::hardening::{read_or_note, wild_match};
use super::root::{join_guest, GuestRoot};
use serde_yaml::Value;
use std::collections::{BTreeMap, BTreeSet};

const CAT: &str = "network";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
enum Family {
    #[default]
    Netplan,
    CloudInit,
    NetworkManager,
    Ifupdown,
    Ifcfg,
}

impl Family {
    fn label(self) -> &'static str {
        match self {
            Self::Netplan => "netplan",
            Self::CloudInit => "cloud-init",
            Self::NetworkManager => "NetworkManager",
            Self::Ifupdown => "ifupdown",
            Self::Ifcfg => "ifcfg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    Ethernet,
    Vlan,
    Bond,
    Bridge,
    Other,
}

/// A reference from one device to others that must be defined next to it.
#[derive(Debug, Clone)]
struct Ref {
    target: String,
    /// `true` when the tool fails without the target (a bond member or a
    /// netplan VLAN link); `false` when the target may be a plain kernel NIC
    /// that simply has no profile.
    strict: bool,
    what: &'static str,
}

#[derive(Debug, Clone, Default)]
struct Iface {
    name: String,
    file: String,
    /// Scope for cross references: the family, and the file for cloud-init.
    scope: String,
    family: Family,
    kind: Kind,
    aliases: Vec<String>,
    has_match: bool,
    match_mac: bool,
    match_driver: bool,
    match_name: bool,
    mac_in_v1: bool,
    set_name: Option<String>,
    dhcp: bool,
    static_addr: bool,
    /// `iface X inet static` (ifupdown): needs an `address`.
    static_method: bool,
    /// Deliberately addressed some other way (manual, link-local, slave...).
    other_ip: bool,
    gateway: bool,
    dns: bool,
    refs: Vec<Ref>,
    renderer: Option<String>,
    /// Member of a bond or bridge (needs no address of its own).
    is_member: bool,
}

/// `eth0`, `ens3`, `enp1s0`, `eno1`: names the kernel or udev derive from the
/// virtual hardware, which differ between hypervisors and machine types.
fn volatile_name(n: &str) -> bool {
    ["eth", "ens", "enp", "eno"].iter().any(|p| {
        n.strip_prefix(p).is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_digit())
                && rest.chars().all(|c| c.is_ascii_alphanumeric())
        })
    })
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.to_ascii_lowercase().as_str(), "true" | "yes" | "on"),
        _ => false,
    }
}

fn file_name(p: &str) -> String {
    p.rsplit('/').next().unwrap_or(p).to_string()
}

fn is_default_dest(s: &str) -> bool {
    matches!(s, "default" | "0.0.0.0/0" | "::/0")
}

// ------------------------------------------------------------ netplan / v2

fn parse_v2(net: &Value, file: &str, fam: Family, scope: &str, out: &mut Vec<Iface>) {
    let global_renderer = net.get("renderer").and_then(|r| r.as_str());
    let Some(map) = net.as_mapping() else { return };
    for (sect, devs) in map {
        let (Some(sect), Some(devs)) = (sect.as_str(), devs.as_mapping()) else {
            continue;
        };
        let kind = match sect {
            "ethernets" => Kind::Ethernet,
            "vlans" => Kind::Vlan,
            "bonds" => Kind::Bond,
            "bridges" => Kind::Bridge,
            "wifis" | "modems" | "tunnels" | "vrfs" | "dummy-devices" | "nm-devices" => Kind::Other,
            _ => continue,
        };
        let sect_renderer = devs.get("renderer").and_then(|r| r.as_str());
        for (id, cfg) in devs {
            let Some(id) = id.as_str() else { continue };
            if id == "renderer" {
                continue;
            }
            let mut i = Iface {
                name: id.to_string(),
                file: file.to_string(),
                scope: scope.to_string(),
                family: fam,
                kind,
                ..Iface::default()
            };
            i.renderer = cfg
                .get("renderer")
                .and_then(|r| r.as_str())
                .or(sect_renderer)
                .or(global_renderer)
                .map(str::to_string);
            if let Some(m) = cfg.get("match") {
                i.has_match = true;
                i.match_mac = m.get("macaddress").is_some();
                i.match_driver = m.get("driver").is_some();
                i.match_name = m.get("name").is_some();
            }
            i.set_name = cfg
                .get("set-name")
                .and_then(|s| s.as_str())
                .map(str::to_string);
            i.dhcp = truthy(cfg.get("dhcp4")) || truthy(cfg.get("dhcp6"));
            if let Some(a) = cfg.get("addresses").and_then(|a| a.as_sequence()) {
                i.static_addr = !a.is_empty();
            }
            i.other_ip = cfg.get("link-local").is_some()
                || truthy(cfg.get("critical"))
                || cfg.get("activation-mode").is_some()
                || truthy(cfg.get("optional"));
            i.gateway = cfg.get("gateway4").is_some() || cfg.get("gateway6").is_some();
            if let Some(rs) = cfg.get("routes").and_then(|r| r.as_sequence()) {
                for r in rs {
                    if r.get("to")
                        .and_then(|t| t.as_str())
                        .is_some_and(is_default_dest)
                    {
                        i.gateway = true;
                    }
                }
            }
            i.dns = cfg
                .get("nameservers")
                .and_then(|n| n.get("addresses"))
                .and_then(|a| a.as_sequence())
                .is_some_and(|a| !a.is_empty());
            if let Some(link) = cfg.get("link").and_then(|l| l.as_str()) {
                i.refs.push(Ref {
                    target: link.to_string(),
                    strict: fam == Family::Netplan,
                    what: "VLAN parent",
                });
            }
            if let Some(ms) = cfg.get("interfaces").and_then(|m| m.as_sequence()) {
                for m in ms.iter().filter_map(|m| m.as_str()) {
                    i.refs.push(Ref {
                        target: m.to_string(),
                        strict: fam == Family::Netplan,
                        what: if kind == Kind::Bond {
                            "bond member"
                        } else {
                            "bridge port"
                        },
                    });
                }
            }
            out.push(i);
        }
    }
}

// ------------------------------------------------------------ cloud-init v1

/// Returns global (gateway, dns) facts from `route` and `nameserver` items.
fn parse_v1(net: &Value, file: &str, out: &mut Vec<Iface>) -> Vec<(bool, bool)> {
    let mut global = Vec::new();
    let Some(items) = net.get("config").and_then(|c| c.as_sequence()) else {
        return global;
    };
    for it in items {
        let ty = it.get("type").and_then(|t| t.as_str()).unwrap_or("");
        match ty {
            "nameserver" => global.push((false, true)),
            "route" => {
                let d = it.get("destination").and_then(|d| d.as_str()).unwrap_or("");
                global.push((is_default_dest(d), false));
            }
            "physical" | "bond" | "bridge" | "vlan" => {
                let Some(name) = it.get("name").and_then(|n| n.as_str()) else {
                    continue;
                };
                let kind = match ty {
                    "bond" => Kind::Bond,
                    "bridge" => Kind::Bridge,
                    "vlan" => Kind::Vlan,
                    _ => Kind::Ethernet,
                };
                let mut i = Iface {
                    name: name.to_string(),
                    file: file.to_string(),
                    scope: file.to_string(),
                    family: Family::CloudInit,
                    kind,
                    mac_in_v1: it.get("mac_address").is_some(),
                    ..Iface::default()
                };
                for (key, what) in [
                    ("vlan_link", "VLAN parent"),
                    ("bond_interfaces", "bond member"),
                    ("bridge_interfaces", "bridge port"),
                ] {
                    let list: Vec<&str> = match it.get(key) {
                        Some(Value::Sequence(s)) => s.iter().filter_map(|x| x.as_str()).collect(),
                        Some(Value::String(s)) => vec![s.as_str()],
                        _ => Vec::new(),
                    };
                    for t in list {
                        i.refs.push(Ref {
                            target: t.to_string(),
                            strict: false,
                            what,
                        });
                    }
                }
                let subnets = it.get("subnets").and_then(|s| s.as_sequence());
                for s in subnets.into_iter().flatten() {
                    match s.get("type").and_then(|t| t.as_str()).unwrap_or("") {
                        "dhcp" | "dhcp4" | "dhcp6" => i.dhcp = true,
                        "static" | "static6" => i.static_addr = true,
                        _ => i.other_ip = true,
                    }
                    i.gateway |= s.get("gateway").is_some();
                    i.dns |= s.get("dns_nameservers").is_some();
                }
                out.push(i);
            }
            _ => {}
        }
    }
    global
}

// ----------------------------------------------------- NetworkManager keyfile

type Ini = Vec<(String, Vec<(String, String)>)>;

/// Parse a keyfile. `Err(line)` carries the first malformed line number.
fn parse_ini(text: &str) -> Result<Ini, usize> {
    let mut out: Ini = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some(h) = l.strip_prefix('[') {
            let Some(h) = h.strip_suffix(']') else {
                return Err(n + 1);
            };
            out.push((h.to_string(), Vec::new()));
        } else if let Some((k, v)) = l.split_once('=') {
            match out.last_mut() {
                Some(s) => s.1.push((k.trim().to_string(), v.trim().to_string())),
                None => return Err(n + 1),
            }
        } else {
            return Err(n + 1);
        }
    }
    Ok(out)
}

fn ini_get<'a>(ini: &'a Ini, sections: &[&str], key: &str) -> Option<&'a str> {
    ini.iter()
        .filter(|(s, _)| sections.contains(&s.as_str()))
        .flat_map(|(_, kv)| kv.iter())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn ini_has_prefix(ini: &Ini, section: &str, prefix: &str) -> bool {
    ini.iter()
        .filter(|(s, _)| s == section)
        .flat_map(|(_, kv)| kv.iter())
        .any(|(k, v)| k.starts_with(prefix) && !v.is_empty())
}

fn nm_iface(ini: &Ini, file: &str) -> Iface {
    let ty = ini_get(ini, &["connection"], "type").unwrap_or("");
    let id = ini_get(ini, &["connection"], "id").unwrap_or("");
    let ifname = ini_get(ini, &["connection"], "interface-name").unwrap_or("");
    let stem = file_name(file);
    let name = if !ifname.is_empty() {
        ifname
    } else if !id.is_empty() {
        id
    } else {
        stem.trim_end_matches(".nmconnection")
    };
    let mut i = Iface {
        name: name.to_string(),
        file: file.to_string(),
        scope: "nm".into(),
        family: Family::NetworkManager,
        kind: match ty {
            "vlan" => Kind::Vlan,
            "bond" => Kind::Bond,
            "bridge" => Kind::Bridge,
            "ethernet" | "802-3-ethernet" => Kind::Ethernet,
            _ => Kind::Other,
        },
        ..Iface::default()
    };
    for a in [id, ini_get(ini, &["connection"], "uuid").unwrap_or("")] {
        if !a.is_empty() {
            i.aliases.push(a.to_string());
        }
    }
    let ether = ["ethernet", "802-3-ethernet"];
    i.match_mac = ini_get(ini, &ether, "mac-address").is_some();
    i.match_name = !ifname.is_empty();
    let method = ini_get(ini, &["ipv4"], "method").unwrap_or("auto");
    let method6 = ini_get(ini, &["ipv6"], "method");
    i.dhcp = (method == "auto" && ini.iter().any(|(s, _)| s == "ipv4"))
        || matches!(method6, Some("auto" | "dhcp"));
    i.static_addr = method == "manual"
        || ini_has_prefix(ini, "ipv4", "address")
        || ini_has_prefix(ini, "ipv6", "address");
    i.other_ip = matches!(method, "link-local" | "shared" | "disabled");
    i.gateway = ini_get(ini, &["ipv4", "ipv6"], "gateway").is_some()
        || ini_has_prefix(ini, "ipv4", "route")
        || ini_has_prefix(ini, "ipv6", "route");
    i.dns = ini_has_prefix(ini, "ipv4", "dns") || ini_has_prefix(ini, "ipv6", "dns");
    if let Some(p) = ini_get(ini, &["vlan"], "parent") {
        i.refs.push(Ref {
            target: p.to_string(),
            strict: false,
            what: "VLAN parent",
        });
    }
    let master = ini_get(ini, &["connection"], "controller")
        .or_else(|| ini_get(ini, &["connection"], "master"));
    if let Some(m) = master {
        i.is_member = true;
        i.refs.push(Ref {
            target: m.to_string(),
            strict: true,
            what: "bond or bridge controller",
        });
    }
    i
}

// ------------------------------------------------------------------ ifupdown

fn parse_ifupdown(text: &str, file: &str, out: &mut Vec<Iface>, autos: &mut Vec<(String, String)>) {
    let mut cur: Option<usize> = None;
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut w = l.split_whitespace();
        let key = w.next().unwrap_or("");
        let rest: Vec<&str> = w.collect();
        match key {
            "auto" | "allow-auto" | "allow-hotplug" => {
                for n in rest {
                    autos.push((n.to_string(), file.to_string()));
                }
                cur = None;
            }
            "iface" => {
                let name = rest.first().copied().unwrap_or("");
                let method = rest.get(2).copied().unwrap_or("");
                let mut i = Iface {
                    name: name.to_string(),
                    file: file.to_string(),
                    scope: "ifupdown".into(),
                    family: Family::Ifupdown,
                    kind: if name.contains('.') || name.starts_with("vlan") {
                        Kind::Vlan
                    } else {
                        Kind::Ethernet
                    },
                    ..Iface::default()
                };
                match method {
                    "dhcp" | "auto" => i.dhcp = true,
                    "static" => i.static_method = true,
                    _ => i.other_ip = true,
                }
                out.push(i);
                cur = Some(out.len() - 1);
            }
            "source" | "source-directory" | "mapping" => cur = None,
            _ => {
                let Some(ix) = cur else { continue };
                let i = &mut out[ix];
                let val = rest.first().copied().unwrap_or("");
                let key = key.replace('_', "-");
                let mut members = |kind: Kind, what: &'static str| {
                    i.kind = kind;
                    for p in rest.iter().filter(|p| **p != "none") {
                        i.refs.push(Ref {
                            target: p.to_string(),
                            strict: false,
                            what,
                        });
                    }
                };
                match key.as_str() {
                    "address" => i.static_addr = true,
                    "gateway" => i.gateway = true,
                    "dns-nameservers" => i.dns = true,
                    "vlan-raw-device" => members(Kind::Vlan, "VLAN parent"),
                    "bridge-ports" => members(Kind::Bridge, "bridge port"),
                    "bond-slaves" => members(Kind::Bond, "bond member"),
                    "bond-master" => {
                        i.is_member = true;
                        i.refs.push(Ref {
                            target: val.to_string(),
                            strict: true,
                            what: "bond controller",
                        });
                    }
                    _ => {}
                }
            }
        }
    }
}

// --------------------------------------------------------------------- ifcfg

fn parse_ifcfg(text: &str, file: &str) -> Iface {
    let mut kv: BTreeMap<String, String> = BTreeMap::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            kv.insert(
                k.trim().to_string(),
                v.trim().trim_matches(|c| c == '"' || c == '\'').to_string(),
            );
        }
    }
    let stem = file_name(file);
    let name = kv
        .get("DEVICE")
        .cloned()
        .unwrap_or_else(|| stem.trim_start_matches("ifcfg-").to_string());
    let yes = |k: &str| {
        kv.get(k)
            .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "yes" | "true"))
    };
    let ty = kv.get("TYPE").map(String::as_str).unwrap_or("");
    let mut i = Iface {
        name: name.clone(),
        file: file.to_string(),
        scope: "ifcfg".into(),
        family: Family::Ifcfg,
        kind: if yes("VLAN") || ty == "Vlan" {
            Kind::Vlan
        } else if ty == "Bond" {
            Kind::Bond
        } else if ty == "Bridge" {
            Kind::Bridge
        } else {
            Kind::Ethernet
        },
        ..Iface::default()
    };
    i.match_mac = kv.contains_key("HWADDR");
    let proto = kv.get("BOOTPROTO").map(String::as_str).unwrap_or("");
    i.dhcp = matches!(proto, "dhcp" | "bootp");
    i.static_addr = kv.keys().any(|k| k.starts_with("IPADDR")) || kv.contains_key("PREFIX");
    i.other_ip = yes("SLAVE") || kv.contains_key("MASTER") || kv.contains_key("BRIDGE");
    i.gateway = kv.contains_key("GATEWAY");
    i.dns = kv.keys().any(|k| k.starts_with("DNS"));
    if i.kind == Kind::Vlan {
        let parent = kv
            .get("PHYSDEV")
            .cloned()
            .or_else(|| name.split_once('.').map(|(p, _)| p.to_string()));
        if let Some(p) = parent {
            i.refs.push(Ref {
                target: p,
                strict: false,
                what: "VLAN parent",
            });
        }
    }
    for (k, what) in [
        ("MASTER", "bond controller"),
        ("TEAM_MASTER", "team controller"),
        ("BRIDGE", "bridge"),
    ] {
        if let Some(m) = kv.get(k) {
            i.is_member = true;
            i.refs.push(Ref {
                target: m.clone(),
                strict: true,
                what,
            });
        }
    }
    i
}

// ------------------------------------------------------------------ gathering

struct Gathered {
    ifaces: Vec<Iface>,
    /// Facts from cloud-init v1 `route` / `nameserver` items: (gateway, dns).
    global: Vec<(bool, bool)>,
    autos: Vec<(String, String)>,
    netplan_files: usize,
}

fn list_files(
    root: &GuestRoot,
    dir: &str,
    report: &mut AuditReport,
    keep: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let (names, trunc) = root.list_dir(dir);
    if trunc {
        report.note(format!("{dir}: directory listing truncated"));
    }
    names
        .into_iter()
        .filter(|n| !n.starts_with('.') && keep(n))
        .filter_map(|n| join_guest(dir, &n))
        .take(root.limits().max_files_per_group)
        .collect()
}

fn gather(root: &GuestRoot, report: &mut AuditReport) -> Gathered {
    let mut g = Gathered {
        ifaces: Vec::new(),
        global: Vec::new(),
        autos: Vec::new(),
        netplan_files: 0,
    };
    let cap = root.limits().max_files_per_group;

    // netplan (YAML errors are BOOT-050)
    for f in list_files(root, "/etc/netplan", report, &|n| wild_match("*.yaml", n)) {
        g.netplan_files += 1;
        let Some(text) = read_or_note(root, report, &f) else {
            continue;
        };
        if let Ok(v) = parse_yaml(&text) {
            if let Some(net) = v.get("network") {
                parse_v2(net, &f, Family::Netplan, "netplan", &mut g.ifaces);
            }
        }
    }

    // cloud-init: inline `network:` (YAML errors are BOOT-040) and seeds
    let mut ci_docs: Vec<(String, Value)> = Vec::new();
    let mut inline = vec!["/etc/cloud/cloud.cfg".to_string()];
    inline.extend(list_files(root, "/etc/cloud/cloud.cfg.d", report, &|n| {
        wild_match("*.cfg", n)
    }));
    for f in inline {
        let Some(text) = read_or_note(root, report, &f) else {
            continue;
        };
        if let Some(net) = parse_yaml(&text)
            .ok()
            .and_then(|v| v.get("network").cloned())
        {
            ci_docs.push((f, net));
        }
    }
    let (seeds, _) = root.list_dir("/var/lib/cloud/seed");
    for s in seeds.iter().take(cap) {
        let Some(dir) = join_guest("/var/lib/cloud/seed", s) else {
            continue;
        };
        let Some(f) = join_guest(&dir, "network-config") else {
            continue;
        };
        let Some(text) = read_or_note(root, report, &f) else {
            continue;
        };
        match parse_yaml(&text) {
            Err(e) => report.push(
                Finding::new("NET-001", CAT, Severity::High, Confidence::Confirmed,
                    "cloud-init network-config is not valid YAML",
                    "Fix the syntax; cloud-init falls back to DHCP on the first NIC or configures nothing.")
                    .detail(e.lines().next().unwrap_or("").to_string())
                    .at(f.clone()).subject(format!("{s}/network-config")),
            ),
            Ok(v) => {
                let net = v.get("network").cloned().unwrap_or(v);
                ci_docs.push((f, net));
            }
        }
    }
    for (f, net) in ci_docs {
        if net.get("config").and_then(|c| c.as_str()) == Some("disabled") {
            continue;
        }
        match net.get("version").and_then(|v| v.as_u64()) {
            Some(1) => {
                if net.get("config").is_some_and(|c| !c.is_sequence()) {
                    report.push(
                        Finding::new("NET-001", CAT, Severity::High, Confidence::Confirmed,
                            "cloud-init network config v1 `config` is not a list",
                            "Make `config:` a list of `type: physical|bond|bridge|vlan|nameserver|route` items.")
                            .at(f.clone()).subject(file_name(&f)),
                    );
                } else {
                    let g1 = parse_v1(&net, &f, &mut g.ifaces);
                    g.global.extend(g1);
                }
            }
            Some(2) => parse_v2(&net, &f, Family::CloudInit, &f, &mut g.ifaces),
            _ => report.push(
                Finding::new("NET-001", CAT, Severity::Medium, Confidence::Confirmed,
                    "cloud-init network config `version` is missing or not 1 or 2",
                    "Set `version: 1` or `version: 2`; cloud-init rejects other values and ignores the config.")
                    .at(f.clone()).subject(file_name(&f)),
            ),
        }
    }

    // NetworkManager keyfiles
    let nm_dir = "/etc/NetworkManager/system-connections";
    for f in list_files(root, nm_dir, report, &|n| !n.ends_with('~')) {
        let Some(text) = read_or_note(root, report, &f) else {
            continue;
        };
        match parse_ini(&text) {
            Err(line) => report.push(
                Finding::new("NET-001", CAT, Severity::High, Confidence::Confirmed,
                    "NetworkManager keyfile is not valid",
                    "Fix the syntax: `[section]` headers and `key=value` lines only; NetworkManager skips a keyfile it cannot parse.")
                    .detail(format!("First bad line: {line}."))
                    .at(format!("{f}:{line}")).subject(file_name(&f)),
            ),
            Ok(ini) => {
                if root.mode(&f).is_some_and(|m| m & 0o077 != 0) {
                    report.push(
                        Finding::new("NET-012", CAT, Severity::Medium, Confidence::Confirmed,
                            "NetworkManager keyfile is accessible by group or others",
                            "chmod 600 and chown root; NetworkManager ignores keyfiles that are not owned by root with mode 0600, so the connection never comes up.")
                            .at(f.clone()).subject(file_name(&f)),
                    );
                }
                g.ifaces.push(nm_iface(&ini, &f));
            }
        }
    }

    // ifupdown
    let mut sources = Vec::new();
    if root.exists("/etc/network/interfaces") {
        sources.push("/etc/network/interfaces".to_string());
    }
    sources.extend(list_files(
        root,
        "/etc/network/interfaces.d",
        report,
        &|n| {
            n.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        },
    ));
    for f in sources {
        if let Some(text) = read_or_note(root, report, &f) {
            parse_ifupdown(&text, &f, &mut g.ifaces, &mut g.autos);
        }
    }

    // ifcfg
    let scripts = "/etc/sysconfig/network-scripts";
    for f in list_files(root, scripts, report, &|n| {
        n.starts_with("ifcfg-") && n != "ifcfg-lo"
    }) {
        if let Some(text) = read_or_note(root, report, &f) {
            g.ifaces.push(parse_ifcfg(&text, &f));
        }
    }
    g
}

// ------------------------------------------------------------------- checks

fn push_ref_findings(ifaces: &[Iface], report: &mut AuditReport) {
    let mut defined: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for i in ifaces {
        let s = defined.entry(i.scope.as_str()).or_default();
        s.insert(i.name.as_str());
        s.extend(i.aliases.iter().map(String::as_str));
    }
    for i in ifaces {
        for r in &i.refs {
            if r.target.is_empty() || defined[i.scope.as_str()].contains(r.target.as_str()) {
                continue;
            }
            let (sev, conf, tail) = if r.strict {
                (
                    Severity::High,
                    Confidence::Likely,
                    "the tool refuses or skips this device",
                )
            } else {
                (
                    Severity::Low,
                    Confidence::Heuristic,
                    "this is fine only if it is a plain kernel NIC that needs no profile",
                )
            };
            report.push(
                Finding::new("NET-009", CAT, sev, conf,
                    format!("{} `{}` of `{}` is not defined", r.what, r.target, i.name),
                    "Define the missing interface in the same configuration or remove the reference.")
                    .detail(format!("{}: {tail}.", i.family.label()))
                    .at(i.file.clone()).subject(format!("{}->{}", i.name, r.target)),
            );
        }
    }
}

fn check_ifaces(g: &Gathered, report: &mut AuditReport) {
    let ifaces = &g.ifaces;
    // members and VLAN parents need no address of their own
    let mut referenced: BTreeSet<(&str, &str)> = BTreeSet::new();
    for i in ifaces {
        for r in &i.refs {
            referenced.insert((i.scope.as_str(), r.target.as_str()));
        }
    }
    let mut set_names: BTreeMap<(&str, &str), Vec<&Iface>> = BTreeMap::new();

    for i in ifaces {
        let fam = i.family;
        let by_name = match fam {
            Family::Netplan => !i.has_match || i.match_name,
            Family::CloudInit => !i.mac_in_v1 && (!i.has_match || i.match_name),
            Family::NetworkManager | Family::Ifcfg => !i.match_mac,
            Family::Ifupdown => true,
        };
        let stable = i.match_mac || i.match_driver || i.mac_in_v1;
        if i.kind == Kind::Ethernet && by_name && !stable && volatile_name(&i.name) {
            report.push(
                Finding::new("NET-002", CAT, Severity::Low, Confidence::Likely,
                    format!("Interface `{}` is matched by a name that differs between hypervisors", i.name),
                    "Name-based config breaks when the same image meets another machine type (`ens3` on one, `eth0` or `enp1s0` on another). Match by `driver`, or let cloud-init render the config on first boot.")
                    .detail(format!("Source: {}.", fam.label()))
                    .at(i.file.clone()).subject(i.name.clone()),
            );
        }
        if let Some(sn) = &i.set_name {
            set_names
                .entry((i.scope.as_str(), sn.as_str()))
                .or_default()
                .push(i);
            if !i.has_match {
                report.push(
                    Finding::new("NET-003", CAT, Severity::Medium, Confidence::Confirmed,
                        format!("`{}` has `set-name` without a `match` block", i.name),
                        "netplan only renames an interface it can select with `match` (macaddress, driver or name); without it `set-name` is rejected.")
                        .at(i.file.clone()).subject(i.name.clone()),
                );
            }
        }
        if i.has_match && !i.match_mac && !i.match_driver && !i.match_name {
            report.push(
                Finding::new("NET-003", CAT, Severity::Medium, Confidence::Confirmed,
                    format!("`{}` has an empty or unrecognised `match` block", i.name),
                    "Give `match` at least one of `name`, `macaddress` or `driver`; an empty match selects nothing useful.")
                    .at(i.file.clone()).subject(i.name.clone()),
            );
        }
        let addressed = i.dhcp || i.static_addr || i.other_ip || i.static_method;
        let member = i.is_member || referenced.contains(&(i.scope.as_str(), i.name.as_str()));
        if matches!(
            i.kind,
            Kind::Ethernet | Kind::Vlan | Kind::Bond | Kind::Bridge
        ) && !addressed
            && !member
        {
            report.push(
                Finding::new("NET-005", CAT, Severity::Low, Confidence::Likely,
                    format!("`{}` has neither DHCP nor a static address", i.name),
                    "Set `dhcp4: true` or `addresses`, or mark the interface `optional`/manual if it is deliberately unconfigured.")
                    .detail(format!("Source: {}.", fam.label()))
                    .at(i.file.clone()).subject(i.name.clone()),
            );
        }
        if i.dhcp && i.static_addr {
            report.push(
                Finding::new("NET-006", CAT, Severity::Low, Confidence::Likely,
                    format!("`{}` mixes DHCP and a static address", i.name),
                    "Pick one method per address family; a DHCP lease next to a fixed address is rarely intended.")
                    .at(i.file.clone()).subject(i.name.clone()),
            );
        }
        if i.static_method && !i.static_addr {
            report.push(
                Finding::new(
                    "NET-005",
                    CAT,
                    Severity::Medium,
                    Confidence::Confirmed,
                    format!("`iface {} ... static` has no `address`", i.name),
                    "Add `address` (and `netmask` or a prefix length), or use `dhcp` or `manual`.",
                )
                .at(i.file.clone())
                .subject(i.name.clone()),
            );
        }
    }

    // set-name collisions
    for ((scope, sn), users) in &set_names {
        if users.len() > 1 {
            let names: Vec<&str> = users.iter().map(|u| u.name.as_str()).collect();
            report.push(
                Finding::new("NET-003", CAT, Severity::Medium, Confidence::Confirmed,
                    format!("`set-name: {sn}` is used by {} interfaces", users.len()),
                    "Each interface needs a unique target name; the second rename fails or swaps NICs.")
                    .detail(format!("Definitions: {}.", names.join(", ")))
                    .at(users[0].file.clone()).subject(format!("set-name:{sn}")),
            );
        }
        let clash = ifaces.iter().find(|o| {
            o.scope == *scope && o.name == *sn && o.set_name.as_deref() != Some(sn) && !o.has_match
        });
        if let Some(o) = clash {
            report.push(
                Finding::new("NET-003", CAT, Severity::Medium, Confidence::Likely,
                    format!("`set-name: {sn}` collides with the definition named `{sn}`"),
                    "Another definition is matched by that very name, so after the rename two configs describe one NIC.")
                    .at(o.file.clone()).subject(format!("set-name:{sn}")),
            );
        }
    }

    // duplicates (cloud-init is skipped: netplan/NM files rendered from it
    // legitimately repeat its interfaces)
    let mut groups: BTreeMap<&str, Vec<&Iface>> = BTreeMap::new();
    for i in ifaces
        .iter()
        .filter(|i| i.family != Family::CloudInit && i.name != "lo" && !i.name.is_empty())
    {
        groups.entry(i.name.as_str()).or_default().push(i);
    }
    for (name, defs) in &groups {
        let fams: BTreeSet<Family> = defs.iter().map(|d| d.family).collect();
        if fams.len() > 1 {
            let labels: Vec<&str> = fams.iter().map(|f| f.label()).collect();
            report.push(
                Finding::new("NET-004", CAT, Severity::Medium, Confidence::Likely,
                    format!("Interface `{name}` is configured by several network managers"),
                    "Keep one source of truth per interface; two managers racing on one NIC give unpredictable addressing.")
                    .detail(format!("Sources: {}.", labels.join(", ")))
                    .at(defs[0].file.clone()).subject(name.to_string()),
            );
            continue;
        }
        // netplan merges files, and ifupdown allows one stanza per address
        // family, so only a different addressing method is a conflict there;
        // NM and ifcfg do not merge, so any repeat is.
        let shapes: BTreeSet<(bool, bool)> = defs.iter().map(|d| (d.dhcp, d.static_addr)).collect();
        let files: BTreeSet<&str> = defs.iter().map(|d| d.file.as_str()).collect();
        let conflicting = match defs[0].family {
            Family::Netplan => files.len() > 1 && shapes.len() > 1,
            Family::Ifupdown => defs.len() > 1 && shapes.len() > 1,
            _ => defs.len() > 1,
        };
        if conflicting {
            let list: Vec<&str> = files.iter().copied().collect();
            report.push(
                Finding::new(
                    "NET-004",
                    CAT,
                    Severity::Low,
                    Confidence::Likely,
                    format!("Interface `{name}` is defined more than once with different settings"),
                    "Remove the stale definition; which one wins depends on file order.",
                )
                .detail(format!("Files: {}.", list.join(", ")))
                .at(defs[0].file.clone())
                .subject(name.to_string()),
            );
        }
    }

    // `auto X` without a stanza
    for (n, f) in &g.autos {
        if n == "lo" || n == "all" {
            continue;
        }
        if !ifaces
            .iter()
            .any(|i| i.family == Family::Ifupdown && &i.name == n)
        {
            report.push(
                Finding::new("NET-005", CAT, Severity::Medium, Confidence::Confirmed,
                    format!("`auto {n}` has no matching `iface {n}` stanza"),
                    "Add an `iface` stanza (dhcp, static or manual) or drop the `auto` line; ifup fails for the interface.")
                    .at(f.clone()).subject(format!("auto:{n}")),
            );
        }
    }
}

/// Static addressing without a default route or any DNS server (info only:
/// a secondary NIC legitimately has neither).
fn check_static_reach(root: &GuestRoot, g: &Gathered, report: &mut AuditReport) {
    let statics: Vec<&Iface> = g.ifaces.iter().filter(|i| i.static_addr).collect();
    if statics.is_empty() {
        return;
    }
    let any_dhcp = g.ifaces.iter().any(|i| i.dhcp);
    let any_gw = g.ifaces.iter().any(|i| i.gateway) || g.global.iter().any(|x| x.0);
    let any_dns = g.ifaces.iter().any(|i| i.dns)
        || g.global.iter().any(|x| x.1)
        || root
            .read_text("/etc/resolv.conf")
            .text()
            .is_some_and(|t| t.lines().any(|l| l.trim_start().starts_with("nameserver")));
    let names = statics
        .iter()
        .map(|i| i.name.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    if !any_gw && !any_dhcp {
        report.push(
            Finding::new("NET-010", CAT, Severity::Info, Confidence::Heuristic,
                "Static addresses are configured but no default gateway or route is",
                "Fine for an isolated network. If the VM must be reachable from elsewhere, add `gateway4` or a default route.")
                .detail(format!("Static: {names}."))
                .at(statics[0].file.clone()).subject("default-route"),
        );
    }
    if !any_dns && !any_dhcp {
        report.push(
            Finding::new("NET-011", CAT, Severity::Info, Confidence::Heuristic,
                "Static addresses are configured but no DNS server is",
                "Add `nameservers` (or a `nameserver` entry in `/etc/resolv.conf`) if the VM resolves names.")
                .detail(format!("Static: {names}."))
                .at(statics[0].file.clone()).subject("dns"),
        );
    }
}

/// Persistent NIC pins from a previous machine: udev rules and `.link` files.
/// MAC addresses themselves are never copied into the report.
fn check_pins(root: &GuestRoot, report: &mut AuditReport) {
    let mut files: Vec<String> = Vec::new();
    for (dir, pat) in [
        ("/etc/udev/rules.d", "*.rules"),
        ("/etc/systemd/network", "*.link"),
    ] {
        files.extend(list_files(root, dir, report, &|n| wild_match(pat, n)));
    }
    for f in files {
        let Some(text) = root.read_text(&f).text() else {
            continue;
        };
        let mut names: Vec<String> = Vec::new();
        let mut in_match = false;
        let mut link_mac = false;
        for l in text.lines() {
            let l = l.trim();
            if l.starts_with('#') {
                continue;
            }
            if f.ends_with(".link") {
                if l.starts_with('[') {
                    in_match = l.eq_ignore_ascii_case("[match]");
                } else if in_match && l.to_ascii_lowercase().starts_with("macaddress") {
                    link_mac = true;
                }
            } else if l.contains("ATTR{address}==") {
                let name = l
                    .split("NAME=\"")
                    .nth(1)
                    .and_then(|r| r.split('"').next())
                    .unwrap_or("?");
                names.push(name.to_string());
            }
        }
        if names.is_empty() && !link_mac {
            continue;
        }
        let dup: BTreeSet<&String> = names
            .iter()
            .filter(|n| *n != "?" && names.iter().filter(|x| x == n).count() > 1)
            .collect();
        let detail = if link_mac {
            "A systemd .link file matches by MAC address.".to_string()
        } else {
            let mut d = format!(
                "{} rule(s) bind a MAC address to a name ({}).",
                names.len(),
                names.join(", ")
            );
            if !dup.is_empty() {
                let l: Vec<&str> = dup.iter().map(|s| s.as_str()).collect();
                d.push_str(&format!(
                    " The same name is bound to several MACs: {}; a clone will get renumbered interfaces.",
                    l.join(", ")
                ));
            }
            d
        };
        report.push(
            Finding::new("NET-007", CAT, Severity::Medium, Confidence::Likely,
                "NIC naming is pinned to MAC addresses of the machine that was imaged",
                "Delete the file (or the rule) before capture; the clone has different MACs, so the pinned names never match and the NIC gets a fallback name like `eth1`.")
                .detail(detail)
                .at(f.clone()).subject(file_name(&f)),
        );
    }
}

fn check_renderers(root: &GuestRoot, g: &Gathered, report: &mut AuditReport) {
    if g.netplan_files == 0 {
        return;
    }
    if !root.exists("/usr/bin") && !root.exists("/usr/sbin") && !root.exists("/bin") {
        report.note("network renderer checks skipped: no /usr or /bin in the mounted tree");
        return;
    }
    let any = |paths: &[&str]| paths.iter().any(|p| root.exists(p));
    if !any(&[
        "/usr/sbin/netplan",
        "/usr/bin/netplan",
        "/sbin/netplan",
        "/bin/netplan",
    ]) {
        report.push(
            Finding::new("NET-008", CAT, Severity::Medium, Confidence::Likely,
                "netplan configuration is present but netplan is not installed",
                "Install netplan.io (or remove /etc/netplan); nothing applies these files, so the NICs stay unconfigured.")
                .at("/etc/netplan").subject("netplan"),
        );
    }
    let networkd = any(&[
        "/usr/lib/systemd/system/systemd-networkd.service",
        "/lib/systemd/system/systemd-networkd.service",
        "/etc/systemd/system/systemd-networkd.service",
        "/usr/lib/systemd/systemd-networkd",
        "/lib/systemd/systemd-networkd",
    ]);
    let nm = any(&[
        "/usr/sbin/NetworkManager",
        "/usr/bin/NetworkManager",
        "/sbin/NetworkManager",
        "/usr/lib/systemd/system/NetworkManager.service",
        "/lib/systemd/system/NetworkManager.service",
    ]);
    let mut wanted: BTreeMap<&str, Vec<&Iface>> = BTreeMap::new();
    for i in g.ifaces.iter().filter(|i| i.family == Family::Netplan) {
        let r = match i.renderer.as_deref() {
            Some(r) if r.eq_ignore_ascii_case("networkmanager") => "NetworkManager",
            _ => "networkd",
        };
        wanted.entry(r).or_default().push(i);
    }
    for (r, users) in wanted {
        if if r == "networkd" { networkd } else { nm } {
            continue;
        }
        let names: Vec<&str> = users.iter().map(|u| u.name.as_str()).collect();
        report.push(
            Finding::new("NET-008", CAT, Severity::Medium, Confidence::Likely,
                format!("netplan renderer `{r}` is not installed in the image"),
                "Install the renderer, or set `renderer:` to one that exists; otherwise netplan generates config nobody applies.")
                .detail(format!("Used by: {}.", names.join(", ")))
                .at(users[0].file.clone()).subject(r.to_string()),
        );
    }
}

/// Run the network-config checks over `root`.
pub fn audit_network_config(root: &GuestRoot, report: &mut AuditReport) {
    if !root.exists("/etc") {
        report.note("network checks skipped: no /etc in the mounted tree (not a Linux root?)");
        return;
    }
    report.checks_run += 1;
    let g = gather(root, report);
    check_ifaces(&g, report);
    push_ref_findings(&g.ifaces, report);
    check_static_reach(root, &g, report);
    check_pins(root, report);
    check_renderers(root, &g, report);
}

#[cfg(test)]
mod tests {
    use super::super::root::fixture::Tree;
    use super::*;

    fn run(t: &Tree) -> AuditReport {
        let mut r = AuditReport::new("t");
        audit_network_config(&t.root(), &mut r);
        r.finish();
        r
    }
    fn has(r: &AuditReport, id: &str, subject: &str) -> bool {
        r.findings
            .iter()
            .any(|f| f.id == id && f.subject.as_deref() == Some(subject))
    }
    fn any(r: &AuditReport, id: &str) -> bool {
        r.findings.iter().any(|f| f.id == id)
    }

    #[test]
    fn clean_driver_matched_netplan_has_no_findings() {
        let t = Tree::new();
        t.file("/etc/netplan/50-cloud-init.yaml", "network:\n  version: 2\n  renderer: networkd\n  ethernets:\n    nic0:\n      match:\n        driver: virtio_net\n      set-name: nic0\n      dhcp4: true\n");
        t.file("/usr/sbin/netplan", "");
        t.file("/usr/lib/systemd/system/systemd-networkd.service", "");
        let r = run(&t);
        assert!(r.findings.is_empty(), "{:?}", r.findings);
    }

    #[test]
    fn volatile_names_in_every_family() {
        let t = Tree::new();
        t.file(
            "/etc/netplan/01.yaml",
            "network:\n  version: 2\n  ethernets:\n    ens3:\n      dhcp4: true\n",
        );
        t.file(
            "/etc/network/interfaces",
            "auto eth0\niface eth0 inet dhcp\n",
        );
        t.file(
            "/etc/sysconfig/network-scripts/ifcfg-enp1s0",
            "DEVICE=enp1s0\nBOOTPROTO=dhcp\n",
        );
        t.file(
            "/etc/NetworkManager/system-connections/a.nmconnection",
            "[connection]\nid=a\ntype=ethernet\ninterface-name=eno1\n\n[ipv4]\nmethod=auto\n",
        );
        let r = run(&t);
        for n in ["ens3", "eth0", "enp1s0", "eno1"] {
            assert!(has(&r, "NET-002", n), "{n}: {:?}", r.findings);
        }
    }

    #[test]
    fn mac_or_driver_match_is_not_volatile() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    eth0:\n      match: {macaddress: '52:54:00:aa:bb:cc'}\n      dhcp4: true\n");
        t.file("/var/lib/cloud/seed/nocloud/network-config", "version: 1\nconfig:\n  - type: physical\n    name: eth0\n    mac_address: '52:54:00:aa:bb:cc'\n    subnets: [{type: dhcp}]\n");
        assert!(!any(&run(&t), "NET-002"));
    }

    #[test]
    fn set_name_and_match_conflicts() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    a:\n      set-name: lan\n      dhcp4: true\n    b:\n      match: {driver: e1000}\n      set-name: wan\n      dhcp4: true\n    c:\n      match: {driver: e1000}\n      set-name: wan\n      dhcp4: true\n    d:\n      match: {}\n      dhcp4: true\n");
        let r = run(&t);
        assert!(has(&r, "NET-003", "a"));
        assert!(has(&r, "NET-003", "d"));
        assert!(has(&r, "NET-003", "set-name:wan"));
    }

    #[test]
    fn duplicate_and_missing_definitions() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    nic0:\n      match: {driver: virtio_net}\n      dhcp4: true\n    nic1:\n      match: {driver: virtio_net}\n");
        t.file("/etc/netplan/02.yaml", "network:\n  version: 2\n  ethernets:\n    nic0:\n      match: {driver: virtio_net}\n      addresses: [10.0.0.5/24]\n");
        t.file(
            "/etc/network/interfaces",
            "auto eth9\niface eth5 inet static\n",
        );
        let r = run(&t);
        assert!(has(&r, "NET-004", "nic0"));
        assert!(has(&r, "NET-005", "nic1"));
        assert!(has(&r, "NET-005", "auto:eth9"));
        assert!(has(&r, "NET-005", "eth5"));
    }

    #[test]
    fn persistent_net_rules_pin_macs() {
        let t = Tree::new();
        t.file("/etc/udev/rules.d/70-persistent-net.rules", "# PCI device\nSUBSYSTEM==\"net\", ACTION==\"add\", ATTR{address}==\"52:54:00:11:22:33\", NAME=\"eth0\"\nSUBSYSTEM==\"net\", ATTR{address}==\"52:54:00:44:55:66\", NAME=\"eth0\"\n");
        t.file(
            "/etc/systemd/network/10-lan.link",
            "[Match]\nMACAddress=52:54:00:11:22:33\n[Link]\nName=lan\n",
        );
        let r = run(&t);
        assert!(has(&r, "NET-007", "70-persistent-net.rules"));
        assert!(has(&r, "NET-007", "10-lan.link"));
        let f = r
            .findings
            .iter()
            .find(|f| f.subject.as_deref() == Some("70-persistent-net.rules"))
            .unwrap();
        assert!(f.detail.contains("several MACs"));
        assert!(!serde_json::to_string(&r).unwrap().contains("52:54"));
    }

    #[test]
    fn renderer_and_netplan_missing() {
        let t = Tree::new();
        t.file("/usr/bin/true", "");
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  renderer: NetworkManager\n  ethernets:\n    nic0: {match: {driver: virtio_net}, dhcp4: true}\n");
        let r = run(&t);
        assert!(has(&r, "NET-008", "netplan"));
        assert!(has(&r, "NET-008", "NetworkManager"));
        t.file("/usr/sbin/NetworkManager", "");
        t.file("/usr/sbin/netplan", "");
        assert!(!any(&run(&t), "NET-008"));
    }

    #[test]
    fn missing_parents_netplan_v1_nm_ifcfg() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  vlans:\n    vlan10: {id: 10, link: nic9, dhcp4: true}\n  bonds:\n    bond0: {interfaces: [nic0, nic1], dhcp4: true}\n  ethernets:\n    nic0: {match: {driver: a}}\n");
        t.file("/var/lib/cloud/seed/nocloud/network-config", "version: 1\nconfig:\n  - type: bridge\n    name: br0\n    bridge_interfaces: [eth7]\n    subnets: [{type: dhcp}]\n");
        t.file("/etc/NetworkManager/system-connections/p.nmconnection", "[connection]\nid=p\ntype=ethernet\ninterface-name=port0\nmaster=bond7\nslave-type=bond\n");
        t.file(
            "/etc/sysconfig/network-scripts/ifcfg-eth1",
            "DEVICE=eth1\nHWADDR=aa:bb:cc:dd:ee:ff\nMASTER=bond3\nSLAVE=yes\n",
        );
        let r = run(&t);
        assert!(has(&r, "NET-009", "vlan10->nic9"));
        assert!(has(&r, "NET-009", "bond0->nic1"));
        assert!(!has(&r, "NET-009", "bond0->nic0"));
        assert!(has(&r, "NET-009", "br0->eth7"));
        assert!(has(&r, "NET-009", "port0->bond7"));
        assert!(has(&r, "NET-009", "eth1->bond3"));
        let sev = |s: &str| {
            r.findings
                .iter()
                .find(|f| f.subject.as_deref() == Some(s))
                .unwrap()
                .severity
        };
        assert_eq!(sev("vlan10->nic9"), Severity::High);
        assert_eq!(sev("br0->eth7"), Severity::Low);
    }

    #[test]
    fn syntax_errors_in_seed_and_keyfile() {
        let t = Tree::new();
        t.file(
            "/var/lib/cloud/seed/nocloud/network-config",
            "version: 2\nethernets: [\n",
        );
        t.file(
            "/etc/NetworkManager/system-connections/bad.nmconnection",
            "[connection\nid=x\n",
        );
        t.file(
            "/etc/NetworkManager/system-connections/orphan.nmconnection",
            "id=x\n",
        );
        t.file("/etc/cloud/cloud.cfg.d/90.cfg", "network:\n  version: 3\n");
        t.file(
            "/etc/cloud/cloud.cfg.d/91.cfg",
            "network:\n  version: 1\n  config: nope\n",
        );
        let r = run(&t);
        assert_eq!(r.findings.iter().filter(|f| f.id == "NET-001").count(), 5);
        // netplan YAML errors stay with BOOT-050
        let t2 = Tree::new();
        t2.file("/etc/netplan/x.yaml", "network: [\n");
        assert!(!any(&run(&t2), "NET-001"));
    }

    #[test]
    fn nm_keyfile_permissions() {
        let t = Tree::new();
        let p = "/etc/NetworkManager/system-connections/a.nmconnection";
        t.file(
            p,
            "[connection]\nid=a\ntype=ethernet\n[ipv4]\nmethod=auto\n",
        );
        t.mode(p, 0o644);
        assert!(any(&run(&t), "NET-012"));
        t.mode(p, 0o600);
        assert!(!any(&run(&t), "NET-012"));
    }

    #[test]
    fn static_without_gateway_and_dns_is_info() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    nic0: {match: {driver: a}, addresses: [10.0.0.5/24]}\n");
        let r = run(&t);
        assert!(has(&r, "NET-010", "default-route"));
        assert!(has(&r, "NET-011", "dns"));
        assert!(r
            .findings
            .iter()
            .filter(|f| f.id.starts_with("NET-01"))
            .all(|f| f.severity == Severity::Info));
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    nic0: {match: {driver: a}, addresses: [10.0.0.5/24], gateway4: 10.0.0.1, nameservers: {addresses: [1.1.1.1]}}\n");
        let r = run(&t);
        assert!(!any(&r, "NET-010") && !any(&r, "NET-011"));
    }

    #[test]
    fn dhcp_plus_static_is_flagged() {
        let t = Tree::new();
        t.file("/etc/netplan/01.yaml", "network:\n  version: 2\n  ethernets:\n    nic0: {match: {driver: a}, dhcp4: true, addresses: [10.0.0.5/24]}\n");
        assert!(has(&run(&t), "NET-006", "nic0"));
    }

    #[test]
    fn two_managers_on_one_nic() {
        let t = Tree::new();
        t.file(
            "/etc/netplan/01.yaml",
            "network:\n  version: 2\n  ethernets:\n    eth0: {dhcp4: true}\n",
        );
        t.file(
            "/etc/network/interfaces",
            "auto eth0\niface eth0 inet dhcp\n",
        );
        assert!(has(&run(&t), "NET-004", "eth0"));
    }

    #[test]
    fn cloud_init_render_of_its_own_netplan_is_not_a_duplicate() {
        let t = Tree::new();
        t.file(
            "/var/lib/cloud/seed/nocloud/network-config",
            "version: 2\nethernets:\n  nic0: {match: {driver: a}, dhcp4: true}\n",
        );
        t.file(
            "/etc/netplan/50-cloud-init.yaml",
            "network:\n  version: 2\n  ethernets:\n    nic0: {match: {driver: a}, dhcp4: true}\n",
        );
        assert!(!any(&run(&t), "NET-004"));
    }

    #[test]
    fn non_linux_tree_is_skipped() {
        let t = Tree::new();
        t.file("/Windows/System32/x", "");
        let r = run(&t);
        assert!(r.findings.is_empty() && !r.notes.is_empty());
    }

    #[test]
    fn hostile_links_do_not_escape() {
        let t = Tree::new();
        t.file("/etc/hostname", "x");
        t.link("/etc/netplan/evil.yaml", "/../../../../etc/passwd");
        t.link("/etc/network/interfaces", "/../../../../etc/passwd");
        let r = run(&t);
        assert!(r.findings.is_empty(), "{:?}", r.findings);
    }
}
