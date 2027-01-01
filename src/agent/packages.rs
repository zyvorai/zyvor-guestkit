// Copyright 2027 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Package and patch management (spec §22).
//!
//! Inventory and update queries are read-only; installation mutates the
//! system and is policy-gated (off by default). Linux uses the native
//! package manager (apt/dnf/zypper); Windows reports installed KBs and
//! pending updates via PowerShell.

use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

const PROBE_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manager {
    Apt,
    Dnf,
    Yum,
    Zypper,
    Windows,
    Unknown,
}

pub(crate) fn detect_manager() -> Manager {
    if cfg!(target_os = "windows") {
        return Manager::Windows;
    }
    if Path::new("/usr/bin/apt-get").exists() {
        Manager::Apt
    } else if Path::new("/usr/bin/dnf").exists() {
        Manager::Dnf
    } else if Path::new("/usr/bin/yum").exists() {
        Manager::Yum
    } else if Path::new("/usr/bin/zypper").exists() {
        Manager::Zypper
    } else {
        Manager::Unknown
    }
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().ok()?;
                return Some(String::from_utf8_lossy(&out.stdout).into_owned());
            }
            Ok(None) if std::time::Instant::now() > deadline => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

fn ps(script: &str) -> Option<String> {
    run(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ],
    )
}

fn manager_name(m: Manager) -> &'static str {
    match m {
        Manager::Apt => "apt",
        Manager::Dnf => "dnf",
        Manager::Yum => "yum",
        Manager::Zypper => "zypper",
        Manager::Windows => "windows-update",
        Manager::Unknown => "unknown",
    }
}

pub fn inventory() -> Value {
    let m = detect_manager();
    let count = match m {
        Manager::Apt => run("dpkg-query", &["-f", "${binary:Package}\n", "-W"])
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0),
        Manager::Dnf | Manager::Yum => run("rpm", &["-qa"])
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0),
        Manager::Zypper => run("rpm", &["-qa"])
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0),
        Manager::Windows => ps("(Get-HotFix -ErrorAction SilentlyContinue | Measure-Object).Count")
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0),
        Manager::Unknown => 0,
    };

    // Installed kernels (Linux) for migration/reboot reasoning.
    let kernels: Vec<String> = match m {
        Manager::Apt => run(
            "dpkg-query",
            &["-f", "${binary:Package}\n", "-W", "linux-image-*"],
        )
        .map(|s| {
            s.lines()
                .filter(|l| l.starts_with("linux-image-") && l.chars().any(|c| c.is_ascii_digit()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default(),
        Manager::Dnf | Manager::Yum | Manager::Zypper => run("rpm", &["-q", "kernel"])
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    let running_kernel = run("uname", &["-r"]).map(|s| s.trim().to_string());

    json!({
        "manager": manager_name(m),
        "installed_count": count,
        "kernels": kernels,
        "running_kernel": running_kernel,
    })
}

pub fn updates() -> Value {
    let m = detect_manager();
    let (available, security, reboot_required) = match m {
        Manager::Apt => apt_updates(),
        Manager::Dnf | Manager::Yum => dnf_updates(m),
        Manager::Zypper => zypper_updates(),
        Manager::Windows => windows_updates(),
        Manager::Unknown => (Vec::new(), 0, false),
    };
    json!({
        "manager": manager_name(m),
        "available_count": available.len(),
        "security_count": security,
        "reboot_required": reboot_required,
        "packages": available.iter().take(200).collect::<Vec<_>>(),
    })
}

fn apt_updates() -> (Vec<String>, usize, bool) {
    // `apt-get -s upgrade` simulates without touching the system.
    let sim = run("apt-get", &["-s", "upgrade"]).unwrap_or_default();
    let available: Vec<String> = sim
        .lines()
        .filter(|l| l.starts_with("Inst "))
        .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
        .collect();
    let security = sim
        .lines()
        .filter(|l| l.starts_with("Inst ") && l.to_lowercase().contains("security"))
        .count();
    let reboot = Path::new("/var/run/reboot-required").exists()
        || Path::new("/run/reboot-required").exists();
    (available, security, reboot)
}

fn dnf_updates(m: Manager) -> (Vec<String>, usize, bool) {
    let tool = if m == Manager::Dnf { "dnf" } else { "yum" };
    // check-update exits 100 when updates exist; capture stdout regardless.
    let out = run(tool, &["-q", "check-update"]).unwrap_or_default();
    let available: Vec<String> = out
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with(' '))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| name.contains('.'))
        .map(str::to_string)
        .collect();
    let security = run(tool, &["-q", "updateinfo", "list", "security"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    // needs-restarting -r returns 1 when a reboot is required.
    let reboot = Command::new("needs-restarting")
        .arg("-r")
        .status()
        .map(|s| !s.success())
        .unwrap_or(false);
    (available, security, reboot)
}

fn zypper_updates() -> (Vec<String>, usize, bool) {
    let out = run("zypper", &["--quiet", "list-updates"]).unwrap_or_default();
    let available: Vec<String> = out
        .lines()
        .filter(|l| l.starts_with("v |") || l.contains(" | "))
        .filter_map(|l| l.split('|').nth(2).map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty() && s != "Name")
        .collect();
    let security = run(
        "zypper",
        &["--quiet", "list-patches", "--category", "security"],
    )
    .map(|s| s.lines().filter(|l| l.contains("security")).count())
    .unwrap_or(0);
    let reboot = Path::new("/var/run/reboot-required").exists();
    (available, security, reboot)
}

fn windows_updates() -> (Vec<String>, usize, bool) {
    // Query the Windows Update session for pending updates.
    let script = "$s=(New-Object -ComObject Microsoft.Update.Session); \
        $r=$s.CreateUpdateSearcher().Search('IsInstalled=0 and IsHidden=0'); \
        $r.Updates | ForEach-Object { $_.Title }";
    let available: Vec<String> = ps(script)
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let security = available
        .iter()
        .filter(|t| t.to_lowercase().contains("security"))
        .count();
    let reboot = crate::collectors::windows_live::collect_pending_reboot().0;
    (available, security, reboot)
}

fn package_names(params: &Value) -> Result<Vec<String>> {
    let packages: Vec<String> = params
        .get("packages")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    for pkg in &packages {
        // A leading '-' would be read by the package manager as an option, and a
        // trailing one asks apt and zypper to remove the package.
        if pkg.is_empty()
            || pkg.starts_with('-')
            || pkg.ends_with('-')
            || !pkg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | ':'))
        {
            bail!("invalid package name: {pkg}");
        }
    }
    Ok(packages)
}

/// apt reads a name it does not know as a pattern (`figl..`) and acts on every
/// match, so every name has to be one it lists.
fn require_exact_names(manager: Manager, packages: &[String]) -> Result<()> {
    if !matches!(manager, Manager::Apt) {
        return Ok(());
    }
    for pkg in packages {
        let name = pkg.split(':').next().unwrap_or(pkg);
        let listed = run("apt-cache", &["pkgnames", name])
            .is_some_and(|out| out.lines().any(|line| line == name));
        if !listed {
            bail!("no package named '{name}'");
        }
    }
    Ok(())
}

/// Run the package manager and keep the end of its error output for the caller.
fn run_manager(what: &str, program: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(program)
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(3)..].join("; ");
        bail!("package {what} failed: {}: {tail}", out.status);
    }
    Ok(())
}

/// How long a request waits before the operation carries on in the background.
/// The agent serves one request at a time, so this must stay short.
pub const JOB_WAIT: Duration = Duration::from_secs(3);

struct Job {
    operation: &'static str,
    started: Instant,
    outcome: Option<std::result::Result<Value, String>>,
}

/// The one package operation this process is running, or the last one it ran.
static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn job_slot() -> std::sync::MutexGuard<'static, Option<Job>> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}

/// Run `run` on its own thread. Returns its result if it finishes within `wait`,
/// and `{"running": true}` otherwise. One operation at a time.
pub fn start_job(
    operation: &'static str,
    params: Value,
    run: fn(&Value) -> Result<Value>,
    wait: Duration,
) -> std::result::Result<Value, String> {
    {
        let mut slot = job_slot();
        if slot.as_ref().is_some_and(|j| j.outcome.is_none()) {
            return Err("a package operation is already running".into());
        }
        *slot = Some(Job {
            operation,
            started: Instant::now(),
            outcome: None,
        });
    }
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        // A panic must not leave the slot "running" for ever.
        let outcome = std::panic::catch_unwind(|| run(&params).map_err(|e| e.to_string()))
            .unwrap_or_else(|_| Err(format!("package {operation} crashed")));
        if let Some(job) = job_slot().as_mut() {
            job.outcome = Some(outcome.clone());
        }
        let _ = done.send(outcome);
    });
    finished
        .recv_timeout(wait)
        .unwrap_or_else(|_| Ok(json!({ "running": true, "operation": operation })))
}

/// `idle`, `running`, `succeeded` or `failed`.
pub fn job_status() -> Value {
    match job_slot().as_ref() {
        None => json!({ "state": "idle" }),
        Some(job) => {
            let base = json!({
                "operation": job.operation,
                "started_secs_ago": job.started.elapsed().as_secs(),
            });
            let mut out = base;
            match &job.outcome {
                None => out["state"] = json!("running"),
                Some(Ok(result)) => {
                    out["state"] = json!("succeeded");
                    out["result"] = result.clone();
                }
                Some(Err(error)) => {
                    out["state"] = json!("failed");
                    out["error"] = json!(error);
                }
            }
            out
        }
    }
}

/// Why a reboot or shutdown must wait: one part-way through a package transaction
/// leaves it half-done. `status` is what [`job_status`] returns.
pub fn blocks_power_action(status: &Value, force: bool) -> Option<&'static str> {
    (status["state"] == "running" && !force)
        .then_some("a package operation is running: pass \"force\": true to do this anyway")
}

/// State of the background install or upgrade, which the privileged helper holds.
pub fn status() -> Result<Value> {
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor("package_status", json!({}));
    }
    Ok(job_status())
}

/// Install specific packages. Policy-gated (off by default) and validated:
/// only package names, no shell metacharacters. Runs in the privileged helper.
pub fn install(params: &Value) -> Result<Value> {
    let packages = package_names(params)?;
    if packages.is_empty() {
        bail!("missing required param: packages (non-empty array)");
    }
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor("install_packages", params.clone());
    }
    let m = detect_manager();
    require_exact_names(m, &packages)?;
    let (program, mut args) = match m {
        Manager::Apt => ("apt-get", vec!["install", "-y"]),
        Manager::Dnf => ("dnf", vec!["install", "-y"]),
        Manager::Yum => ("yum", vec!["install", "-y"]),
        Manager::Zypper => ("zypper", vec!["--non-interactive", "install"]),
        _ => bail!("package installation not supported on {}", manager_name(m)),
    };
    args.extend(packages.iter().map(String::as_str));
    run_manager("install", program, &args)?;
    crate::agent::audit::audit("packages.install", "ok", &packages.join(","));
    Ok(json!({ "installed": packages, "manager": manager_name(m) }))
}

/// Upgrade the named packages, or everything with `{"all": true}`. Never installs
/// a package that is not already there. Same policy switch as [`install`].
pub fn upgrade(params: &Value) -> Result<Value> {
    let packages = package_names(params)?;
    let all = params.get("all").and_then(Value::as_bool).unwrap_or(false);
    if packages.is_empty() != all {
        bail!("pass either packages (non-empty array) or all: true");
    }
    if crate::agent::executor_ipc::executor_available() {
        return crate::agent::executor_ipc::call_executor("upgrade_packages", params.clone());
    }
    let m = detect_manager();
    require_exact_names(m, &packages)?;
    let (program, mut args) = match m {
        Manager::Apt if all => ("apt-get", vec!["upgrade", "-y"]),
        Manager::Apt => ("apt-get", vec!["install", "--only-upgrade", "-y"]),
        Manager::Dnf => ("dnf", vec!["upgrade", "-y"]),
        Manager::Yum => ("yum", vec!["update", "-y"]),
        Manager::Zypper => ("zypper", vec!["--non-interactive", "update"]),
        _ => bail!("package upgrade not supported on {}", manager_name(m)),
    };
    args.extend(packages.iter().map(String::as_str));
    run_manager("upgrade", program, &args)?;
    let what = if all {
        "all".into()
    } else {
        packages.join(",")
    };
    crate::agent::audit::audit("packages.upgrade", "ok", &what);
    Ok(json!({ "upgraded": packages, "all": all, "manager": manager_name(m) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_rejects_removal_suffix() {
        for bad in ["sl-", "sudo-", "pkg:amd64-"] {
            let err = install(&json!({ "packages": [bad] })).unwrap_err();
            assert!(err.to_string().contains("invalid package name"), "{bad}");
        }
    }

    #[test]
    fn a_running_job_blocks_reboot_unless_forced() {
        let running = json!({ "state": "running" });
        assert!(blocks_power_action(&running, false).is_some());
        assert!(blocks_power_action(&running, true).is_none());
        assert!(blocks_power_action(&json!({ "state": "succeeded" }), false).is_none());
        assert!(blocks_power_action(&Value::Null, false).is_none());
    }

    #[test]
    fn install_rejects_shell_metachars() {
        let err = install(&json!({"packages": ["nginx; rm -rf /"]})).unwrap_err();
        assert!(err.to_string().contains("invalid package name"));
    }

    #[test]
    fn install_requires_packages() {
        assert!(install(&json!({}))
            .unwrap_err()
            .to_string()
            .contains("packages"));
    }

    #[test]
    fn a_slow_operation_is_reported_and_blocks_a_second_one() {
        fn slow(_: &Value) -> Result<Value> {
            std::thread::sleep(Duration::from_millis(300));
            bail!("boom")
        }
        let started = start_job("upgrade", json!({}), slow, Duration::from_millis(10)).unwrap();
        assert_eq!(started["running"], true);
        assert_eq!(job_status()["state"], "running");
        assert!(start_job("install", json!({}), slow, Duration::ZERO).is_err());
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(job_status()["state"], "failed");
        assert_eq!(job_status()["error"], "boom");
    }

    #[test]
    fn names_cannot_be_options() {
        for bad in ["--nogpgcheck", "-y", ""] {
            assert!(install(&json!({ "packages": [bad] })).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn upgrade_needs_names_or_all_but_not_both() {
        assert!(upgrade(&json!({})).is_err());
        assert!(upgrade(&json!({ "packages": ["vim"], "all": true })).is_err());
    }

    #[test]
    fn inventory_is_well_formed() {
        let inv = inventory();
        assert!(inv.get("manager").is_some());
        assert!(inv.get("installed_count").is_some());
    }
}
