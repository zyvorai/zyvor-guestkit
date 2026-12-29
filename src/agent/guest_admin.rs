// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Host-driven guest administration: enabling and masking services, locking and
//! expiring users, and asking whether a reboot is pending.
//!
//! Everything that changes the guest ships disabled. [`run`] checks policy itself,
//! so the check is repeated inside the privileged helper, which does the work.

use crate::agent::account_admin;
use crate::agent::packages::{self, Manager};
use crate::agent::policy::AgentPolicy;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// The policy switch guarding `method`, and whether it is on.
fn switch(method: &str, policy: &AgentPolicy) -> Option<(&'static str, bool)> {
    let caps = &policy.capabilities;
    let name = method.strip_prefix("guestkit.")?;
    let (group, op) = name.split_once('.')?;
    Some(match (group, op) {
        ("units", _) => ("unit_files", caps.unit_files),
        ("users", _) => ("user_management", caps.user_management),
        ("packages", "rebootRequired") => ("packages.updates", caps.packages.updates),
        _ => return None,
    })
}

pub fn check(method: &str, policy: &AgentPolicy) -> Result<(), String> {
    match switch(method, policy) {
        Some((_, true)) => Ok(()),
        Some((what, false)) => Err(format!("{what} disabled by local policy")),
        None => Err(format!("unknown method: {method}")),
    }
}

pub fn run(method: &str, params: &Value) -> Result<Value> {
    let policy = AgentPolicy::load();
    check(method, &policy).map_err(anyhow::Error::msg)?;
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor(
            "admin",
            json!({ "method": method, "params": params }),
        );
    }
    if !cfg!(target_os = "linux") {
        bail!("{method} is only supported on Linux");
    }
    let out = match method {
        "guestkit.units.enable" => unit_file("enable", params, &policy),
        "guestkit.units.disable" => unit_file("disable", params, &policy),
        "guestkit.units.mask" => unit_file("mask", params, &policy),
        "guestkit.units.unmask" => unit_file("unmask", params, &policy),
        "guestkit.users.lock" => lock(params),
        "guestkit.users.unlock" => unlock(params),
        "guestkit.users.setExpiry" => set_expiry(params),
        "guestkit.packages.rebootRequired" => reboot_required(),
        other => bail!("unknown method: {other}"),
    }?;
    if !read_only(method) {
        crate::agent::audit::audit(method, "ok", &params.to_string());
    }
    Ok(out)
}

pub fn read_only(method: &str) -> bool {
    guestkit_agent_protocol::capabilities::ADMIN_READ_ONLY_METHODS.contains(&method)
}

fn text<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    params
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("missing required param: {key}"))
}

fn output(program: &str, args: &[&str]) -> Result<std::process::Output> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("run {program}"))
}

fn must(program: &str, args: &[&str]) -> Result<String> {
    let out = output(program, args)?;
    if !out.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---- unit files

fn unit_name(params: &Value) -> Result<&str> {
    let unit = text(params, "unit")?;
    let ok = !unit.starts_with(['-', '.'])
        && !unit.is_empty()
        && unit.len() <= 128
        && unit
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c));
    if !ok {
        bail!("invalid unit name");
    }
    Ok(unit)
}

fn is_agent_unit(unit: &str) -> bool {
    let base = unit.split('.').next().unwrap_or(unit);
    matches!(
        base,
        "guestkit-agent" | "zyvor-guest-agent" | "zyvor-guest-agent-exec"
    )
}

fn unit_file(op: &str, params: &Value, policy: &AgentPolicy) -> Result<Value> {
    let unit = unit_name(params)?;
    if matches!(op, "disable" | "mask") && is_agent_unit(unit) {
        bail!("refusing to {op} the agent's own service");
    }
    let allowed = &policy.actions.restart_unit.allowed_units;
    if !allowed.is_empty() && !allowed.iter().any(|a| a == unit) {
        bail!("{unit} is not in the policy's allowed_units");
    }
    must("systemctl", &[op, unit])?;
    Ok(json!({ "unit": unit, "action": op }))
}

// ---- users

/// An existing ordinary account (never root, system accounts or the agent's).
fn ordinary_user(params: &Value) -> Result<&str> {
    let name = account_admin::username(params)?;
    let uid = account_admin::uid_of(&account_admin::passwd()?, name)
        .with_context(|| format!("user '{name}' does not exist"))?;
    if account_admin::protected(name, uid).is_some() {
        bail!("system accounts cannot be changed");
    }
    Ok(name)
}

/// Where `users.lock` keeps the expiry it replaced. Root-owned on purpose: the
/// privileged helper reads it back, so the agent's own user must not write it.
const LOCKED_DIR: &str = "/etc/zyvor/locked-accounts";
/// The expiry `users.lock` sets: the second day of 1970, long past.
const LOCKED_EXPIRY: &str = "1";

fn shadow_line(name: &str) -> Result<String> {
    must("getent", &["shadow", name])
}

/// The account-expiry field of a `shadow` line: days since 1970, or empty.
fn expiry_field(line: &str) -> &str {
    line.trim_end().split(':').nth(7).unwrap_or("")
}

/// The `usermod --expiredate` argument that undoes a lock, or `None` to leave the
/// expiry alone because the lock's own value is no longer there.
fn restored_expiry(current: &str, saved: Option<&str>) -> Option<String> {
    if current != LOCKED_EXPIRY {
        return None;
    }
    let date = saved
        .and_then(|days| days.trim().parse::<u64>().ok())
        .and_then(|days| chrono::NaiveDate::default().checked_add_days(chrono::Days::new(days)));
    Some(date.map(|d| d.to_string()).unwrap_or_default())
}

fn lock(params: &Value) -> Result<Value> {
    let name = ordinary_user(params)?;
    let entry = shadow_line(name)?;
    let current = expiry_field(&entry);
    // A second lock must not overwrite the saved date with the lock's own.
    if current != LOCKED_EXPIRY {
        fs::create_dir_all(LOCKED_DIR).context("create the locked-accounts directory")?;
        fs::write(Path::new(LOCKED_DIR).join(name), current).context("save the expiry date")?;
    }
    // Expiring the account as well stops SSH key logins, which -L alone does not.
    must("usermod", &["--lock", "--expiredate", LOCKED_EXPIRY, name])?;
    Ok(json!({ "locked": name }))
}

fn unlock(params: &Value) -> Result<Value> {
    let name = ordinary_user(params)?;
    let saved_path = Path::new(LOCKED_DIR).join(name);
    let saved = fs::read_to_string(&saved_path).ok();
    let entry = shadow_line(name)?;
    if let Some(expiry) = restored_expiry(expiry_field(&entry), saved.as_deref()) {
        must("usermod", &["--expiredate", &expiry, name])?;
    }
    // usermod refuses to unlock an account that never had a password on some
    // distros and succeeds on others, so read the result instead of its status.
    output("usermod", &["--unlock", name])?;
    let password = has_password(&shadow_line(name)?);
    // Nothing to restore from once unlocked; a missing file is normal.
    let _ = fs::remove_file(&saved_path);
    Ok(json!({ "unlocked": name, "password_enabled": password }))
}

/// Whether a `shadow` line holds a password that can be used to sign in.
fn has_password(line: &str) -> bool {
    line.trim_end()
        .split(':')
        .nth(1)
        .is_some_and(|hash| !hash.is_empty() && !hash.starts_with(['!', '*']))
}

fn valid_date(date: &str) -> bool {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() && date.len() == 10
}

/// The `chage -E` argument: a date, or `-1` when `date` is absent or null. Any other
/// value is refused, so a malformed request never removes an expiry.
fn expiry_arg(params: &Value) -> Result<&str> {
    match params.get("date") {
        None | Some(Value::Null) => Ok("-1"),
        Some(Value::String(d)) if valid_date(d) => Ok(d),
        Some(_) => bail!("date must be YYYY-MM-DD"),
    }
}

/// `{"username": .., "date": "2027-01-31"}`; no `date` removes the expiry.
fn set_expiry(params: &Value) -> Result<Value> {
    let name = ordinary_user(params)?;
    let date = expiry_arg(params)?;
    must("chage", &["-E", date, name])?;
    Ok(json!({ "username": name, "expires": params.get("date") }))
}

// ---- reboot

/// The version suffix of each `vmlinuz-*` in `/boot`.
fn installed_kernels() -> Vec<String> {
    fs::read_dir("/boot")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_prefix("vmlinuz-").map(str::to_string)
        })
        .filter(|v| !v.contains("rescue"))
        .collect()
}

/// Debian writes `/var/run/reboot-required` only with an optional package, so a
/// kernel newer than the running one counts too.
fn newer_kernel_installed() -> Result<bool> {
    let running = fs::read_to_string("/proc/sys/kernel/osrelease").context("read osrelease")?;
    let running = running.trim();
    for installed in installed_kernels() {
        if output("dpkg", &["--compare-versions", &installed, "gt", running])?
            .status
            .success()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn reboot_required() -> Result<Value> {
    let required = match packages::detect_manager() {
        Manager::Apt => Path::new("/var/run/reboot-required").exists() || newer_kernel_installed()?,
        Manager::Dnf | Manager::Yum => {
            let out = output("needs-restarting", &["-r"])
                .context("needs-restarting is missing (install dnf-utils)")?;
            match out.status.code() {
                Some(0) => false,
                Some(1) => true,
                _ => bail!(
                    "needs-restarting failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            }
        }
        Manager::Zypper => output("zypper", &["needs-rebooting"])?.status.code() == Some(102),
        _ => bail!("not supported on this system"),
    };
    Ok(json!({ "reboot_required": required }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use guestkit_agent_protocol::capabilities::ADMIN_METHODS;

    #[test]
    fn every_change_is_off_by_default() {
        let policy = AgentPolicy::default();
        for method in ADMIN_METHODS {
            assert!(switch(method, &policy).is_some(), "{method} has no switch");
            assert_eq!(
                check(method, &policy).is_ok(),
                read_only(method),
                "{method}"
            );
        }
    }

    #[test]
    fn a_marker_in_shadow_is_not_a_password() {
        assert!(has_password("dev:$y$j9T$salt$hash:20000:0:99999:7:::"));
        for line in [
            "dev:!:20000",
            "dev:!!:20000",
            "dev:*:20000",
            "dev:!$y$hash:1",
            "dev::1",
            "",
        ] {
            assert!(!has_password(line), "{line}");
        }
    }

    #[test]
    fn unlock_restores_the_expiry_that_lock_replaced() {
        assert_eq!(expiry_field("dev:!:20000:0:99999:7::20849:"), "20849");
        assert_eq!(expiry_field("dev:!:20000:0:99999:7:::\n"), "");
        assert_eq!(restored_expiry("1", Some("20849")).unwrap(), "2027-01-31");
        assert_eq!(restored_expiry("1", Some("")).unwrap(), "");
        assert_eq!(restored_expiry("1", None).unwrap(), "");
        assert_eq!(restored_expiry("20849", Some("")), None);
        assert_eq!(restored_expiry("", Some("20849")), None);
    }

    #[test]
    fn only_an_absent_or_null_date_removes_an_expiry() {
        assert_eq!(expiry_arg(&json!({})).unwrap(), "-1");
        assert_eq!(expiry_arg(&json!({ "date": null })).unwrap(), "-1");
        assert_eq!(
            expiry_arg(&json!({ "date": "2027-01-31" })).unwrap(),
            "2027-01-31"
        );
        for bad in [json!(7), json!(true), json!([]), json!({}), json!("-1")] {
            assert!(expiry_arg(&json!({ "date": bad })).is_err(), "{bad}");
        }
    }

    #[test]
    fn inputs_cannot_smuggle_options_or_lines() {
        for bad in [
            "--now",
            ".service",
            "..service",
            "",
            "a/b.service",
            "a b",
            "x;id",
        ] {
            assert!(unit_name(&json!({ "unit": bad })).is_err(), "{bad:?}");
        }
        assert!(!valid_date("2027-1-1"));
        assert!(valid_date("2027-01-31"));
    }

    #[test]
    fn the_agent_cannot_disable_itself() {
        for unit in [
            "guestkit-agent",
            "guestkit-agent.service",
            "zyvor-guest-agent.service",
            "zyvor-guest-agent-exec.service",
        ] {
            assert!(is_agent_unit(unit), "{unit}");
        }
        assert!(!is_agent_unit("nginx.service"));
    }
}
