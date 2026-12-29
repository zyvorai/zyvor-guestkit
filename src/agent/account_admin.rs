// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Creating and deleting local users. Opt-in (`capabilities.user_management`).
//!
//! New users get no supplementary groups, so this cannot hand out sudo. Deletion is
//! limited to ordinary accounts (UID 1000 and up).

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::process::Command;

const MIN_UID: u32 = 1000;
/// Above `UID_MAX`: distros give these to services (`ceph`, `libvirt-qemu`, `nobody`).
const RESERVED_UIDS: std::ops::RangeInclusive<u32> = 60_000..=65_535;

/// Whether `uid` belongs to a service rather than a person. Root is neither.
pub(crate) fn is_system_uid(uid: u32) -> bool {
    (uid != 0 && uid < MIN_UID) || RESERVED_UIDS.contains(&uid)
}

pub(crate) fn username(params: &Value) -> Result<&str> {
    let name = params
        .get("username")
        .and_then(Value::as_str)
        .context("missing required param: username")?;
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_');
    let rest_ok = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c));
    if !first_ok || !rest_ok || name.len() > 32 {
        bail!("invalid user name");
    }
    Ok(name)
}

pub(crate) fn uid_of(passwd: &str, name: &str) -> Option<u32> {
    passwd.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.len() >= 7 && f[0] == name).then(|| f[2].parse().ok())?
    })
}

/// Why this account must not be deleted, if it must not.
pub(crate) fn protected(name: &str, uid: u32) -> Option<&'static str> {
    if name == "zyvor-agent" {
        return Some("the agent's own account cannot be deleted");
    }
    (uid == 0 || is_system_uid(uid)).then_some("system accounts cannot be deleted")
}

fn run(cmd: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .with_context(|| format!("run {cmd}"))?;
    if !out.status.success() {
        bail!(
            "{cmd} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

pub(crate) fn passwd() -> Result<String> {
    std::fs::read_to_string("/etc/passwd").context("read /etc/passwd")
}

/// `{"username": "...", "shell": "/bin/bash"}`
pub fn create(params: &Value) -> Result<Value> {
    let name = username(params)?;
    let shell = params
        .get("shell")
        .and_then(Value::as_str)
        .unwrap_or("/bin/bash");
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor("create_user", params.clone());
    }
    if !cfg!(target_os = "linux") {
        bail!("user management is only supported on Linux");
    }
    let shells = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    if !shells.lines().any(|l| l.trim() == shell) {
        bail!("shell is not listed in /etc/shells");
    }
    if uid_of(&passwd()?, name).is_some() {
        bail!("user '{name}' already exists");
    }
    run("useradd", &["--create-home", "--shell", shell, name])?;
    crate::agent::audit::audit("users.create", "ok", name);
    Ok(json!({ "created": name, "uid": uid_of(&passwd()?, name) }))
}

/// `{"username": "...", "remove_home": false}`
pub fn delete(params: &Value) -> Result<Value> {
    let name = username(params)?;
    let remove_home = params
        .get("remove_home")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor("delete_user", params.clone());
    }
    if !cfg!(target_os = "linux") {
        bail!("user management is only supported on Linux");
    }
    let uid = uid_of(&passwd()?, name).with_context(|| format!("user '{name}' does not exist"))?;
    if let Some(why) = protected(name, uid) {
        bail!(why);
    }
    if remove_home {
        run("userdel", &["--remove", name])?;
    } else {
        run("userdel", &[name])?;
    }
    crate::agent::audit::audit("users.delete", "ok", name);
    Ok(json!({ "deleted": name, "home_removed": remove_home }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY_UID: u32 = 65534;

    #[test]
    fn user_names_cannot_smuggle_options_or_lines() {
        for bad in ["", "-o", "Root", "a b", "a:b", "a\nb", "../x", "0day"] {
            assert!(username(&json!({ "username": bad })).is_err(), "{bad:?}");
        }
        assert_eq!(
            username(&json!({ "username": "dev-1_a" })).unwrap(),
            "dev-1_a"
        );
    }

    #[test]
    fn system_and_agent_accounts_are_protected() {
        assert!(protected("root", 0).is_some());
        assert!(protected("sshd", 74).is_some());
        assert!(protected("nobody", NOBODY_UID).is_some());
        assert!(protected("zyvor-agent", 1005).is_some());
        assert!(protected("alice", 1000).is_none());
    }
}
