// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Offline cloud-init validation (`--scope cloudinit`).
//!
//! Reads `/etc/cloud/cloud.cfg`, `/etc/cloud/cloud.cfg.d/*.cfg` and any NoCloud
//! seed under `/var/lib/cloud/seed/nocloud*/` as *data*. cloud-init, its
//! modules and every `runcmd`/`bootcmd` entry are never executed.
//!
//! Limits, stated plainly:
//!
//! * The effective configuration is approximated: top-level keys of later files
//!   replace earlier ones and seed user-data replaces system config. cloud-init
//!   deep-merges some keys (merge_how), so lockout findings are `Likely`, not
//!   `Confirmed`.
//! * Credentials delivered at runtime by a cloud platform (metadata keys) are
//!   invisible offline.
//! * The known top-level key list is a snapshot of the upstream
//!   `schema-cloud-config-v1.json` plus the system-config keys that are not part
//!   of that schema. A newer or older cloud-init may differ, so unknown keys are
//!   `Low` severity and `Heuristic`.
//! * Secret values (passwords, hashes, keys, command lines) are never copied
//!   into a finding: only key names, paths and counts.

use super::boot_ready::{parse_yaml, yaml_files};
use super::finding::{AuditReport, Confidence, Finding, Severity};
use super::hardening::read_or_note;
use super::root::{join_guest, GuestRoot};
use serde_yaml::Value;
use std::collections::BTreeSet;

const CAT: &str = "cloudinit";
const SEED_DIR: &str = "/var/lib/cloud/seed";

/// Top-level keys of `schema-cloud-config-v1.json` (upstream `main`, read
/// 2026-12-02).
const SCHEMA_KEYS: &[&str] = &[
    "allow_public_ssh_keys",
    "ansible",
    "apk_repos",
    "apt",
    "apt_pipelining",
    "apt_reboot_if_required",
    "apt_update",
    "apt_upgrade",
    "authkey_hash",
    "autoinstall",
    "bootcmd",
    "byobu_by_default",
    "ca-certs",
    "ca_certs",
    "chef",
    "chpasswd",
    "cloud_config_modules",
    "cloud_final_modules",
    "cloud_init_modules",
    "create_hostname_file",
    "device_aliases",
    "disable_ec2_metadata",
    "disable_root",
    "disable_root_opts",
    "disk_setup",
    "drivers",
    "fan",
    "final_message",
    "fqdn",
    "fs_setup",
    "groups",
    "growpart",
    "grub-dpkg",
    "grub_dpkg",
    "hostname",
    "keyboard",
    "landscape",
    "launch-index",
    "locale",
    "locale_configfile",
    "lxd",
    "manage_etc_hosts",
    "manage_resolv_conf",
    "mcollective",
    "merge_how",
    "merge_type",
    "migrate",
    "mount_default_fields",
    "mounts",
    "no_ssh_fingerprints",
    "ntp",
    "output",
    "package_reboot_if_required",
    "package_update",
    "package_upgrade",
    "packages",
    "password",
    "phone_home",
    "power_state",
    "prefer_fqdn_over_hostname",
    "preserve_hostname",
    "puppet",
    "random_seed",
    "reporting",
    "resize_rootfs",
    "resolv_conf",
    "rh_subscription",
    "rpi",
    "rsyslog",
    "runcmd",
    "salt_minion",
    "snap",
    "spacewalk",
    "ssh",
    "ssh_authorized_keys",
    "ssh_deletekeys",
    "ssh_fp_console_blacklist",
    "ssh_genkeytypes",
    "ssh_import_id",
    "ssh_key_console_blacklist",
    "ssh_keys",
    "ssh_publish_hostkeys",
    "ssh_pwauth",
    "ssh_quiet_keygen",
    "swap",
    "system_info",
    "timezone",
    "ubuntu_advantage",
    "ubuntu_pro",
    "updates",
    "user",
    "users",
    "vendor_data",
    "version",
    "wireguard",
    "write_files",
    "yum_repo_dir",
    "yum_repos",
    "zypper",
];

/// Keys that appear in shipped `cloud.cfg` files or older/newer releases but are
/// not top-level properties of the schema above.
const EXTRA_KEYS: &[&str] = &[
    "datasource",
    "datasource_list",
    "network",
    "def_log_file",
    "syslog_fix_perms",
    "log_cfgs",
    "logcfg",
    "vendor_data2",
    "manual_cache_clean",
    "apt_sources",
    "apt_mirror",
    "apt_mirror_search",
    "apt_mirror_search_dns",
    "apt_preserve_sources_list",
    "apt_proxy",
    "apt_http_proxy",
    "apt_https_proxy",
    "apt_ftp_proxy",
    "debconf_selections",
    "ssh_svcname",
    "unverified_modules",
    "disable_vmware_customization",
    "ubuntu-advantage",
    "ca-certs",
    "instance-id",
    "local-hostname",
    "package-update-upgrade-install",
];

/// Datasources that only answer on their own platform. On a different
/// hypervisor they probe an endpoint that never replies.
const CLOUD_ONLY_SOURCES: &[&str] = &[
    "Ec2",
    "Azure",
    "GCE",
    "Oracle",
    "DigitalOcean",
    "Hetzner",
    "Scaleway",
    "AliYun",
    "IBMCloud",
    "Brightbox",
    "UpCloud",
    "Vultr",
    "Akamai",
    "SmartOS",
    "RbxCloud",
    "E24Cloud",
    "Exoscale",
    "CloudSigma",
    "CloudStack",
    "MAAS",
];

/// First lines that mean "not a cloud-config document" on purpose.
const OTHER_USERDATA_HEADERS: &[&str] = &[
    "#!",
    "#include",
    "#cloud-boothook",
    "#part-handler",
    "#upstart-job",
    "#ignore",
    "## template:",
    "content-type:",
    "mime-version:",
    "#cloud-config-archive",
    "#cloud-config-jsonp",
];

const SHELL_WORDS: &[&str] = &[
    "cd", "echo", "exit", "export", "set", "source", ".", "test", "true", "false", "if", "then",
    "else", "fi", "for", "while", "do", "done", "case", "esac", "eval", "exec", "read", "printf",
    "umask", "ulimit", "trap", "wait", "unset", "alias", "type", "command", "shift", "return", ":",
    "[", "[[", "!", "{", "}", "function", "local", "break", "continue",
];

const BIN_DIRS: &[&str] = &[
    "/usr/local/sbin",
    "/usr/local/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
    "/snap/bin",
];

/// A parsed configuration document.
struct Doc {
    path: String,
    map: serde_yaml::Mapping,
}

#[derive(Default)]
struct Creds {
    keys: bool,
    password: bool,
}

pub fn audit_cloudinit(root: &GuestRoot, report: &mut AuditReport) {
    report.checks_run += 1;
    let has_etc = root.is_dir("/etc/cloud");
    let seeds = find_seeds(root, report);
    if !has_etc && seeds.is_empty() {
        return;
    }

    // ---- system config, in cloud-init's load order
    let mut sys: Vec<Doc> = Vec::new();
    let mut complete = true;
    let mut cfg_paths = Vec::new();
    if root.exists("/etc/cloud/cloud.cfg") {
        cfg_paths.push("/etc/cloud/cloud.cfg".to_string());
    }
    cfg_paths.extend(yaml_files(root, "/etc/cloud/cloud.cfg.d", "*.cfg", report));
    for p in &cfg_paths {
        let Some(text) = read_or_note(root, report, p) else {
            complete = false;
            continue;
        };
        match load_yaml(&text, p, report) {
            Some(map) => {
                report_unknown_keys(&map, p, report);
                sys.push(Doc {
                    path: p.clone(),
                    map,
                });
            }
            None => complete = false,
        }
    }

    // ---- seeds
    let mut seed_docs: Vec<Doc> = Vec::new();
    let mut public_keys = false;
    for s in &seeds {
        let ud = format!("{s}/user-data");
        if let Some(text) = read_or_note(root, report, &ud) {
            match classify_user_data(&text) {
                UserData::CloudConfig => {
                    if let Some(map) = load_yaml(&text, &ud, report) {
                        report_unknown_keys(&map, &ud, report);
                        seed_docs.push(Doc {
                            path: ud.clone(),
                            map,
                        });
                    } else {
                        complete = false;
                    }
                }
                UserData::Other => complete = false,
                UserData::Empty => {}
                UserData::MissingHeader => {
                    complete = false;
                    missing_header(&text, &ud, report);
                }
            }
        }
        for name in ["meta-data", "vendor-data"] {
            let p = format!("{s}/{name}");
            let Some(text) = read_or_note(root, report, &p) else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            if name == "vendor-data" {
                // Vendor data is user-data: only a #cloud-config part is YAML.
                if text.starts_with("#cloud-config") {
                    if let Some(map) = load_yaml(&text, &p, report) {
                        report_unknown_keys(&map, &p, report);
                    }
                }
                continue;
            }
            if let Some(map) = load_yaml(&text, &p, report) {
                if ["public-keys", "public_keys", "ssh_authorized_keys"]
                    .iter()
                    .any(|k| non_empty(map.get(*k)))
                {
                    public_keys = true;
                }
            }
        }
    }

    let eff = Effective::new(&sys, &seed_docs);
    datasource_rules(&eff, !seeds.is_empty(), report);
    if !seeds.is_empty() {
        seed_presence_rules(root, report);
    }
    if complete {
        lockout_rules(
            &eff,
            &sys,
            &seed_docs,
            !seeds.is_empty(),
            public_keys,
            report,
        );
    }
    command_rules(root, sys.iter().chain(seed_docs.iter()), report);
}

// ------------------------------------------------------------- parsing

fn load_yaml(text: &str, path: &str, report: &mut AuditReport) -> Option<serde_yaml::Mapping> {
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    match parse_yaml(text) {
        Err(e) => {
            let first = e.lines().next().unwrap_or("").to_string();
            if first.contains("duplicate entry") {
                // PyYAML keeps the last value; serde_yaml refuses. Not a
                // syntax error for cloud-init, but almost always a mistake.
                report.push(
                    Finding::new(
                        "CI-004",
                        CAT,
                        Severity::Low,
                        Confidence::Likely,
                        "cloud-init configuration repeats a key",
                        "Remove the duplicate; cloud-init silently keeps only the last value.",
                    )
                    .detail(first)
                    .at(path)
                    .subject(name),
                );
            } else {
                report.push(
                    Finding::new("CI-001", CAT, Severity::High, Confidence::Confirmed,
                        "cloud-init configuration is not valid YAML",
                        "Fix the syntax; cloud-init skips or fails on an unparsable file, so users, keys and network setup will not run.")
                        .detail(first).at(path).subject(name),
                );
            }
            None
        }
        Ok(Value::Mapping(m)) => Some(m),
        Ok(Value::Null) => Some(serde_yaml::Mapping::new()),
        Ok(_) => {
            report.push(
                Finding::new(
                    "CI-003",
                    CAT,
                    Severity::High,
                    Confidence::Confirmed,
                    "cloud-init configuration is not a YAML mapping",
                    "The document must be a mapping of module keys; a list or scalar is ignored.",
                )
                .at(path)
                .subject(name),
            );
            None
        }
    }
}

enum UserData {
    CloudConfig,
    /// Another valid user-data type (script, include, MIME, jinja...).
    Other,
    Empty,
    MissingHeader,
}

fn classify_user_data(text: &str) -> UserData {
    let t = text.trim_start_matches('\u{feff}');
    if t.trim().is_empty() {
        return UserData::Empty;
    }
    let first = t.lines().next().unwrap_or("").trim_end();
    if first.starts_with("#cloud-config")
        && !first.starts_with("#cloud-config-archive")
        && !first.starts_with("#cloud-config-jsonp")
    {
        return UserData::CloudConfig;
    }
    let lower = first.to_ascii_lowercase();
    if OTHER_USERDATA_HEADERS.iter().any(|h| lower.starts_with(h)) {
        return UserData::Other;
    }
    UserData::MissingHeader
}

fn missing_header(text: &str, path: &str, report: &mut AuditReport) {
    let looks_yaml = matches!(parse_yaml(text), Ok(Value::Mapping(_)));
    report.push(
        Finding::new("CI-002", CAT, if looks_yaml { Severity::High } else { Severity::Medium },
            if looks_yaml { Confidence::Confirmed } else { Confidence::Likely },
            "seed user-data has no `#cloud-config` first line",
            "Start the file with `#cloud-config` (first line, exactly); without it cloud-init does not treat the content as configuration.")
            .detail(if looks_yaml {
                "The content parses as a YAML mapping, so it was probably meant as cloud-config and will be ignored."
            } else {
                "The first line is not a known user-data header (#cloud-config, #!, #include, MIME ...)."
            })
            .at(path).subject("user-data"),
    );
}

fn report_unknown_keys(map: &serde_yaml::Mapping, path: &str, report: &mut AuditReport) {
    let known: BTreeSet<&str> = SCHEMA_KEYS.iter().chain(EXTRA_KEYS).copied().collect();
    for k in map.keys() {
        let Some(k) = k.as_str() else {
            report.push(
                Finding::new(
                    "CI-010",
                    CAT,
                    Severity::Low,
                    Confidence::Heuristic,
                    "cloud-init configuration has a non-string top-level key",
                    "Module keys are strings; check for a stray `-`, number or typo.",
                )
                .at(path)
                .subject("<non-string>"),
            );
            continue;
        };
        if !known.contains(k) {
            report.push(
                Finding::new("CI-010", CAT, Severity::Low, Confidence::Heuristic,
                    format!("unknown top-level cloud-init key `{k}`"),
                    "Check for a typo or a module of a different cloud-init version; cloud-init ignores unknown keys (newer versions log a schema warning).")
                    .detail("Compared against a snapshot of the upstream cloud-config schema; older or newer releases may differ.")
                    .at(path).subject(k),
            );
        }
    }
}

// ------------------------------------------------------ effective view

struct Effective<'a> {
    /// Later documents win; seed user-data comes last.
    docs: Vec<&'a Doc>,
}

impl<'a> Effective<'a> {
    fn new(sys: &'a [Doc], seed: &'a [Doc]) -> Self {
        Self {
            docs: sys.iter().chain(seed.iter()).collect(),
        }
    }
    fn get(&self, key: &str) -> Option<(&'a Value, &'a str)> {
        self.docs
            .iter()
            .rev()
            .find_map(|d| d.map.get(key).map(|v| (v, d.path.as_str())))
    }
}

fn non_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Sequence(s)) => !s.is_empty(),
        Some(Value::Mapping(m)) => !m.is_empty(),
        Some(_) => true,
    }
}

fn as_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Some(true),
            "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

// ---------------------------------------------------------- datasources

fn datasource_rules(eff: &Effective, seed_present: bool, report: &mut AuditReport) {
    let Some((Value::Sequence(list), path)) = eff.get("datasource_list") else {
        return;
    };
    let names: Vec<String> = list
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    if names.is_empty() {
        return;
    }
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    let cloud_only = |n: &String| CLOUD_ONLY_SOURCES.iter().any(|c| c.eq_ignore_ascii_case(n));
    let has_none = lower.iter().any(|n| n == "none");
    if names
        .iter()
        .all(|n| cloud_only(n) || n.eq_ignore_ascii_case("none"))
        && !has_none
    {
        report.push(
            Finding::new("CI-020", CAT, Severity::Medium, Confidence::Likely,
                "datasource_list only holds platform-specific sources",
                "Add `NoCloud` and/or `ConfigDrive` (and `None` as the last entry) if the image also runs on KVM, Proxmox or bare libvirt; otherwise first boot waits for metadata endpoints that never answer.")
                .detail(format!("Sources: {}. Only the matching cloud answers; elsewhere cloud-init retries before giving up (a long boot delay) and applies no users, keys or network config.", names.join(", ")))
                .at(path).subject("datasource_list"),
        );
    }
    if seed_present && !lower.iter().any(|n| n == "nocloud" || n == "nocloud-net") {
        report.push(
            Finding::new("CI-021", CAT, Severity::Medium, Confidence::Likely,
                "a NoCloud seed is present but NoCloud is not in datasource_list",
                "Add `NoCloud` to datasource_list or remove the seed; the seed is never read as it stands.")
                .detail(format!("Sources: {}.", names.join(", ")))
                .at(path).subject("datasource_list"),
        );
    }
}

// ------------------------------------------------------ seed and package

fn find_seeds(root: &GuestRoot, report: &mut AuditReport) -> Vec<String> {
    let (names, trunc) = root.list_dir(SEED_DIR);
    if trunc {
        report.note(format!("{SEED_DIR}: directory listing truncated"));
    }
    names
        .into_iter()
        .filter(|n| n.starts_with("nocloud"))
        .filter_map(|n| join_guest(SEED_DIR, &n))
        .filter(|d| root.is_dir(d))
        .filter(|d| {
            root.exists(&format!("{d}/user-data")) || root.exists(&format!("{d}/meta-data"))
        })
        .collect()
}

fn seed_presence_rules(root: &GuestRoot, report: &mut AuditReport) {
    let installed = [
        "/usr/bin/cloud-init",
        "/usr/local/bin/cloud-init",
        "/bin/cloud-init",
        "/usr/lib/systemd/system/cloud-init.service",
        "/lib/systemd/system/cloud-init.service",
        "/etc/systemd/system/cloud-init.service",
    ]
    .iter()
    .any(|p| root.exists(p));
    if !installed {
        report.push(
            Finding::new("CI-050", CAT, Severity::Medium, Confidence::Likely,
                "a cloud-init seed is baked in but cloud-init is not installed",
                "Install the cloud-init package or remove the seed; nothing will read it at boot, so its users and keys never apply.")
                .detail("No cloud-init executable or systemd unit was found in the image.")
                .at(SEED_DIR).subject("seed-without-package"),
        );
    }
    if root.exists("/etc/cloud/cloud-init.disabled") {
        report.push(
            Finding::new("CI-051", CAT, Severity::Medium, Confidence::Confirmed,
                "a cloud-init seed is baked in but cloud-init is disabled",
                "Remove /etc/cloud/cloud-init.disabled or the seed; with the marker file present the seed is never applied.")
                .at("/etc/cloud/cloud-init.disabled").subject("seed-with-disabled"),
        );
    }
}

// -------------------------------------------------------------- lockout

fn creds_of_user(v: &Value, c: &mut Creds) {
    let Some(m) = v.as_mapping() else { return };
    if [
        "ssh_authorized_keys",
        "ssh-authorized-keys",
        "ssh_import_id",
    ]
    .iter()
    .any(|k| non_empty(m.get(*k)))
    {
        c.keys = true;
    }
    let locked = m.get("lock_passwd").and_then(as_bool) == Some(true)
        || m.get("lock-passwd").and_then(as_bool) == Some(true);
    if !locked
        && ["passwd", "hashed_passwd", "plain_text_passwd"]
            .iter()
            .any(|k| non_empty(m.get(*k)))
    {
        c.password = true;
    }
}

fn users_has_default(users: Option<&Value>) -> bool {
    match users {
        None => true,
        Some(Value::String(s)) => s == "default",
        Some(Value::Sequence(s)) => s.iter().any(|u| {
            u.as_str() == Some("default")
                || u.get("name").and_then(Value::as_str) == Some("default")
        }),
        Some(Value::Mapping(m)) => m.get("name").and_then(Value::as_str) == Some("default"),
        Some(_) => false,
    }
}

fn lockout_rules(
    eff: &Effective,
    sys: &[Doc],
    seed: &[Doc],
    seed_present: bool,
    meta_keys: bool,
    report: &mut AuditReport,
) {
    let users = eff.get("users");
    let default_user = users_has_default(users.map(|u| u.0));
    let mut c = Creds {
        keys: meta_keys,
        password: false,
    };
    match users.map(|u| u.0) {
        Some(Value::Sequence(s)) => s.iter().for_each(|u| creds_of_user(u, &mut c)),
        Some(v @ Value::Mapping(_)) => creds_of_user(v, &mut c),
        _ => {}
    }
    for d in sys.iter().chain(seed.iter()) {
        if default_user {
            if let Some(du) = d.map.get("system_info").and_then(|s| s.get("default_user")) {
                creds_of_user(du, &mut c);
            }
            if let Some(u) = d.map.get("user") {
                creds_of_user(u, &mut c);
            }
            if ["ssh_authorized_keys", "ssh_import_id"]
                .iter()
                .any(|k| non_empty(d.map.get(*k)))
            {
                c.keys = true;
            }
        }
        if non_empty(d.map.get("password")) {
            c.password = true;
        }
        match d.map.get("chpasswd") {
            Some(Value::Mapping(m)) => {
                if non_empty(m.get("list")) || non_empty(m.get("users")) {
                    c.password = true;
                }
            }
            v if non_empty(v) => c.password = true,
            _ => {}
        }
    }
    let disable_root = eff
        .get("disable_root")
        .and_then(|(v, _)| as_bool(v))
        .unwrap_or(true);
    let pwauth = eff.get("ssh_pwauth").and_then(|(v, _)| as_bool(v));
    let loc = users
        .map(|u| u.1)
        .or_else(|| eff.get("ssh_pwauth").map(|u| u.1))
        .or_else(|| seed.first().map(|d| d.path.as_str()))
        .unwrap_or("/etc/cloud/cloud.cfg");
    let any = c.keys || c.password;

    if !default_user && disable_root && !any {
        report.push(
            Finding::new("CI-031", CAT, Severity::High, Confidence::Likely,
                "`users` omits `default`, root login is disabled and no user has a key or password",
                "Add `default` to `users`, give a listed user `ssh_authorized_keys` or a password, or set `disable_root: false`; metadata keys have no account to land in.")
                .detail("Keys injected by a platform at runtime are applied to the default user (or root when disable_root is false); neither exists here.")
                .at(loc).subject("users"),
        );
    } else if seed_present && !any {
        report.push(
            Finding::new("CI-030", CAT, Severity::High, Confidence::Likely,
                "the NoCloud seed gives no way to log in",
                "Add `ssh_authorized_keys` (or meta-data `public-keys`) or a password for a user; the default user is created with a locked password.")
                .detail("No SSH key, password or chpasswd entry was found in the seed or system config. Console access may still exist through the image's own accounts.")
                .at(loc).subject("credentials"),
        );
    }
    if c.password && !c.keys && pwauth == Some(false) {
        report.push(
            Finding::new("CI-032", CAT, Severity::Low, Confidence::Likely,
                "only passwords are configured but `ssh_pwauth` is false",
                "Add an SSH key or set `ssh_pwauth: true`; as it stands the password works on the console only.")
                .at(loc).subject("ssh_pwauth"),
        );
    }
}

// ------------------------------------------------------------- commands

fn command_rules<'a>(
    root: &GuestRoot,
    docs: impl Iterator<Item = &'a Doc>,
    report: &mut AuditReport,
) {
    if !root.exists("/usr") && !root.exists("/bin") {
        return;
    }
    for d in docs {
        let created: BTreeSet<String> = d
            .map
            .get("write_files")
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(|f| f.get("path").and_then(Value::as_str).map(str::to_string))
            .collect();
        let mut seen = BTreeSet::new();
        for key in ["bootcmd", "runcmd"] {
            let Some(items) = d.map.get(key).and_then(Value::as_sequence) else {
                continue;
            };
            for item in items {
                let Some(bin) = command_binary(item) else {
                    continue;
                };
                if created.contains(&bin) || !seen.insert((key, bin.clone())) {
                    continue;
                }
                let found = if bin.starts_with('/') {
                    root.exists(&bin)
                } else {
                    BIN_DIRS
                        .iter()
                        .any(|dir| root.exists(&format!("{dir}/{bin}")))
                };
                if !found {
                    report.push(
                        Finding::new("CI-040", CAT, Severity::Info, Confidence::Heuristic,
                            format!("`{key}` runs `{bin}`, which is not in the image"),
                            "Install the program in the image, or ignore this if cloud-init installs it earlier (`packages`) or the command is guarded.")
                            .detail("Only the first word of each command is checked; PATH is assumed to be the standard system directories.")
                            .at(d.path.clone()).subject(format!("{key}:{bin}")),
                    );
                }
            }
        }
    }
}

/// The program a `runcmd`/`bootcmd` entry starts with, when that can be told
/// without interpreting shell.
fn command_binary(item: &Value) -> Option<String> {
    let first = match item {
        Value::String(s) => {
            let line = s.lines().find(|l| !l.trim().is_empty())?.trim();
            line.split_whitespace().next()?.to_string()
        }
        Value::Sequence(s) => s.first()?.as_str()?.to_string(),
        _ => return None,
    };
    let bad_start = [
        '.', '~', '$', '"', '\'', '`', '(', '<', '>', '#', '&', '|', ';',
    ];
    if first.is_empty()
        || first.starts_with(bad_start)
        || first.contains(['$', '=', '`', '*', '?', '\\', '{', '}', ';', '|', '&'])
        || SHELL_WORDS.contains(&first.as_str())
    {
        return None;
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::root::fixture::Tree;

    fn run(t: &Tree) -> AuditReport {
        let mut r = AuditReport::new("test");
        audit_cloudinit(&t.root(), &mut r);
        r.finish();
        r
    }

    fn ids(r: &AuditReport) -> Vec<String> {
        r.findings.iter().map(|f| f.id.clone()).collect()
    }

    fn installed(t: &Tree) {
        t.file("/usr/bin/cloud-init", "");
        t.file(
            "/etc/cloud/cloud.cfg",
            "#cloud-config\nusers:\n  - default\n",
        );
    }

    #[test]
    fn no_cloud_init_means_no_findings() {
        let t = Tree::new();
        t.file("/etc/os-release", "ID=x\n");
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn clean_config_is_quiet() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/90_dpkg.cfg",
            "datasource_list: [ NoCloud, ConfigDrive, None ]\n",
        );
        assert!(run(&t).findings.is_empty(), "{:?}", run(&t).findings);
    }

    #[test]
    fn yaml_errors_in_config_and_seed_are_found() {
        let t = Tree::new();
        installed(&t);
        t.file("/etc/cloud/cloud.cfg.d/10_bad.cfg", "a: [1, 2\nb: : :\n");
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nusers:\n  - name: x\n   bad: 1\n",
        );
        t.file("/var/lib/cloud/seed/nocloud/meta-data", "instance-id: [\n");
        let r = run(&t);
        let n = ids(&r).iter().filter(|i| *i == "CI-001").count();
        assert_eq!(n, 3, "{:?}", r.findings);
    }

    #[test]
    fn duplicate_key_is_not_called_a_syntax_error() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/10.cfg",
            "hostname: a\nhostname: b\n",
        );
        assert_eq!(ids(&run(&t)), vec!["CI-004"]);
    }

    #[test]
    fn non_mapping_document() {
        let t = Tree::new();
        installed(&t);
        t.file("/etc/cloud/cloud.cfg.d/10.cfg", "- a\n- b\n");
        assert_eq!(ids(&run(&t)), vec!["CI-003"]);
    }

    #[test]
    fn missing_header_on_seed_user_data() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "users:\n  - name: a\n    ssh_authorized_keys: [k]\n",
        );
        let r = run(&t);
        let f = r.findings.iter().find(|f| f.id == "CI-002").unwrap();
        assert_eq!(f.severity, Severity::High);
        assert_eq!(f.confidence, Confidence::Confirmed);
        // No lockout verdict is guessed on content cloud-init will not parse.
        assert!(!ids(&r).contains(&"CI-030".to_string()));
    }

    #[test]
    fn scripts_and_includes_do_not_need_the_header() {
        for body in [
            "#!/bin/sh\necho hi\n",
            "#include\nhttp://x/y\n",
            "## template: jinja\n#cloud-config\n",
        ] {
            let t = Tree::new();
            installed(&t);
            t.file("/var/lib/cloud/seed/nocloud-net/user-data", body);
            t.file(
                "/var/lib/cloud/seed/nocloud-net/meta-data",
                "instance-id: i-1\n",
            );
            let r = run(&t);
            assert!(r.findings.is_empty(), "{body}: {:?}", r.findings);
        }
    }

    #[test]
    fn unknown_top_level_keys_are_low_heuristic_and_known_ones_pass() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/20.cfg",
            "runcmdd: [ls]\nwrite_files: []\ndatasource: {}\nssh_pwauth: true\n",
        );
        let r = run(&t);
        assert_eq!(ids(&r), vec!["CI-010"]);
        assert_eq!(r.findings[0].severity, Severity::Low);
        assert_eq!(r.findings[0].confidence, Confidence::Heuristic);
        assert_eq!(r.findings[0].subject.as_deref(), Some("runcmdd"));
    }

    #[test]
    fn ec2_only_datasource_list_warns_but_none_or_nocloud_does_not() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/90.cfg",
            "datasource_list: [ Ec2 ]\n",
        );
        assert_eq!(ids(&run(&t)), vec!["CI-020"]);
        t.file(
            "/etc/cloud/cloud.cfg.d/90.cfg",
            "datasource_list: [ Ec2, None ]\n",
        );
        assert!(run(&t).findings.is_empty());
        t.file(
            "/etc/cloud/cloud.cfg.d/90.cfg",
            "datasource_list: [ Azure, NoCloud ]\n",
        );
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn later_file_replaces_datasource_list() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/10.cfg",
            "datasource_list: [ Ec2 ]\n",
        );
        t.file(
            "/etc/cloud/cloud.cfg.d/99.cfg",
            "datasource_list: [ NoCloud, None ]\n",
        );
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn seed_with_datasource_list_lacking_nocloud() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/etc/cloud/cloud.cfg.d/90.cfg",
            "datasource_list: [ ConfigDrive, None ]\n",
        );
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nssh_authorized_keys: [k]\n",
        );
        assert_eq!(ids(&run(&t)), vec!["CI-021"]);
    }

    #[test]
    fn seed_without_credentials_is_a_lockout() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nhostname: web\npackages: [nginx]\n",
        );
        let r = run(&t);
        assert_eq!(ids(&r), vec!["CI-030"]);
        assert_eq!(r.findings[0].severity, Severity::High);
        assert_eq!(r.findings[0].confidence, Confidence::Likely);
    }

    #[test]
    fn credentials_in_any_form_satisfy_the_lockout_check() {
        let cases = [
            "#cloud-config\nssh_authorized_keys: [ssh-ed25519 AAAA]\n",
            "#cloud-config\nusers:\n  - default\n  - name: a\n    ssh_authorized_keys: [k]\n",
            "#cloud-config\nchpasswd:\n  list: |\n    ubuntu:SECRETPW\n",
            "#cloud-config\npassword: SECRETPW\nssh_pwauth: true\n",
            "#cloud-config\nusers:\n  - name: a\n    passwd: $6$hash\n",
        ];
        for ud in cases {
            let t = Tree::new();
            installed(&t);
            t.file("/var/lib/cloud/seed/nocloud/user-data", ud);
            let r = run(&t);
            assert!(r.findings.is_empty(), "{ud}: {:?}", r.findings);
        }
        // meta-data public-keys count too.
        let t = Tree::new();
        installed(&t);
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nhostname: a\n",
        );
        t.file(
            "/var/lib/cloud/seed/nocloud/meta-data",
            "instance-id: i\npublic-keys:\n  - ssh-rsa AAA\n",
        );
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn locked_password_is_not_a_credential() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nusers:\n  - default\n  - name: a\n    passwd: $6$x\n    lock_passwd: true\n",
        );
        assert_eq!(ids(&run(&t)), vec!["CI-030"]);
    }

    #[test]
    fn users_without_default_and_root_disabled_is_a_lockout_even_without_seed() {
        let t = Tree::new();
        t.file("/usr/bin/cloud-init", "");
        t.file(
            "/etc/cloud/cloud.cfg",
            "users:\n  - name: svc\n    shell: /bin/false\ndisable_root: true\n",
        );
        let r = run(&t);
        assert_eq!(ids(&r), vec!["CI-031"]);
        // disable_root: false gives metadata keys a home.
        t.file(
            "/etc/cloud/cloud.cfg",
            "users:\n  - name: svc\ndisable_root: false\n",
        );
        assert!(run(&t).findings.is_empty());
        // So does a key on the listed user.
        t.file(
            "/etc/cloud/cloud.cfg",
            "users:\n  - name: svc\n    ssh_authorized_keys: [k]\n",
        );
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn password_only_with_ssh_pwauth_false() {
        let t = Tree::new();
        installed(&t);
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nssh_pwauth: false\nchpasswd:\n  list: |\n    a:SECRETPW\n",
        );
        let r = run(&t);
        assert_eq!(ids(&r), vec!["CI-032"]);
        assert!(!serde_json::to_string(&r).unwrap().contains("SECRETPW"));
    }

    #[test]
    fn seed_without_package_or_with_disabled_marker() {
        let t = Tree::new();
        t.file("/usr/bin/true", "");
        t.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nssh_authorized_keys: [k]\n",
        );
        assert_eq!(ids(&run(&t)), vec!["CI-050"]);
        let t2 = Tree::new();
        installed(&t2);
        t2.file("/etc/cloud/cloud-init.disabled", "");
        t2.file(
            "/var/lib/cloud/seed/nocloud/user-data",
            "#cloud-config\nssh_authorized_keys: [k]\n",
        );
        assert_eq!(ids(&run(&t2)), vec!["CI-051"]);
    }

    #[test]
    fn missing_binaries_in_runcmd_and_bootcmd_are_info() {
        let t = Tree::new();
        installed(&t);
        t.file("/usr/bin/systemctl", "");
        t.file("/opt/app/start", "");
        t.file(
            "/etc/cloud/cloud.cfg.d/50.cfg",
            "runcmd:\n  - systemctl enable x\n  - [ nosuchtool, --flag ]\n  - /opt/app/start\n  - /opt/app/gone\n  - echo hi\n  - FOO=1 env\n  - ./local.sh\n  - /usr/local/bin/made\nbootcmd:\n  - ghostcmd arg\nwrite_files:\n  - path: /usr/local/bin/made\n    content: x\n",
        );
        let r = run(&t);
        let mut subj: Vec<_> = r
            .findings
            .iter()
            .map(|f| f.subject.clone().unwrap())
            .collect();
        subj.sort();
        assert_eq!(
            subj,
            vec![
                "bootcmd:ghostcmd",
                "runcmd:/opt/app/gone",
                "runcmd:nosuchtool"
            ]
        );
        assert!(r
            .findings
            .iter()
            .all(|f| f.id == "CI-040" && f.severity == Severity::Info));
    }

    #[test]
    fn usr_merged_symlinked_bin_dir_resolves() {
        let t = Tree::new();
        installed(&t);
        t.file("/usr/bin/tool", "");
        t.link("/bin", "usr/bin");
        t.file("/etc/cloud/cloud.cfg.d/50.cfg", "runcmd:\n  - tool x\n");
        assert!(run(&t).findings.is_empty());
    }

    #[test]
    fn hostile_symlinked_config_is_confined() {
        let t = Tree::new();
        installed(&t);
        t.link("/etc/cloud/cloud.cfg.d/10.cfg", "/../../../../etc/passwd");
        let r = run(&t);
        assert!(!ids(&r).contains(&"CI-001".to_string()), "{:?}", r.findings);
    }
}
