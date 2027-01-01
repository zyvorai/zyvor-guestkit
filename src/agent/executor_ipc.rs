// Copyright 2027 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Privileged executor IPC over Unix socket.

use anyhow::{Context, Result};
use guestkit_agent_protocol::{read_frame, write_frame};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

pub const EXEC_SOCKET_PATH: &str = "/var/run/guestkit-exec/exec.sock";
const LEGACY_EXEC_SOCKET_PATH: &str = "/var/run/zyvor/guest-agent-exec.sock";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecRequest {
    pub action: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[cfg(unix)]
pub fn spawn_executor_server() -> Result<()> {
    IN_HELPER.store(true, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::var("ZYVOR_EXEC_SOCKET").unwrap_or_else(|_| EXEC_SOCKET_PATH.to_string());
    if Path::new(&path).exists() {
        fs::remove_file(&path).ok();
    }
    let parent = Path::new(&path)
        .parent()
        .unwrap_or(Path::new("/var/run/guestkit-exec"));
    fs::create_dir_all(parent).ok();

    let listener =
        UnixListener::bind(&path).with_context(|| format!("bind executor socket {path}"))?;
    secure_executor_socket(&path);
    log::info!("Zyvor guest agent executor listening on {path}");

    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            thread::spawn(move || {
                if let Err(e) = serve_connection(conn) {
                    log::debug!("executor client error: {e}");
                }
            });
        }
    });

    Ok(())
}

#[cfg(unix)]
fn secure_executor_socket(path: &str) {
    use nix::unistd::{chown, Group, Uid};
    use std::os::unix::fs::PermissionsExt;

    if let Ok(Some(group)) = Group::from_name("zyvor-agent") {
        let _ = chown(path, Some(Uid::from_raw(0)), Some(group.gid));
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o660);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

#[cfg(not(unix))]
fn secure_executor_socket(_path: &str) {}

/// Everything running as `zyvor-agent` can open the socket, guest-exec commands
/// included. Only the agent daemon itself (systemd's MainPID) or root gets an answer.
/// A socket path overridden in the helper's own environment (tests) is not checked.
#[cfg(target_os = "linux")]
fn peer_allowed(stream: &UnixStream) -> bool {
    use std::os::unix::io::AsRawFd;
    if std::env::var_os("ZYVOR_EXEC_SOCKET").is_some() {
        return true;
    }
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are valid for writes of the size passed.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            std::ptr::addr_of_mut!(cred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return false;
    }
    cred.uid == 0 || agent_main_pid() == Some(cred.pid)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn peer_allowed(_stream: &UnixStream) -> bool {
    true
}

#[cfg(target_os = "linux")]
fn agent_main_pid() -> Option<i32> {
    let out = std::process::Command::new("systemctl")
        .args([
            "show",
            "--property=MainPID",
            "--value",
            "guestkit-agent.service",
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .ok()
        .filter(|pid| *pid > 0)
}

#[cfg(unix)]
fn serve_connection(stream: UnixStream) -> Result<()> {
    if !peer_allowed(&stream) {
        anyhow::bail!("refused: only root or the agent service may use the helper");
    }
    let mut reader = stream.try_clone()?;
    let mut writer = stream;
    let frame = read_frame(&mut reader).map_err(|e| anyhow::anyhow!("{e}"))?;
    let req: ExecRequest = serde_json::from_slice(&frame).context("parse exec request")?;
    let executor = crate::agent::executor::Executor::new();
    let resp = dispatch(&executor, &req);
    let bytes = serde_json::to_vec(&resp)?;
    write_frame(&mut writer, &bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

#[cfg(unix)]
fn dispatch(executor: &crate::agent::executor::Executor, req: &ExecRequest) -> ExecResponse {
    match req.action.as_str() {
        "restart_unit" => {
            let unit = req
                .params
                .get("unit")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match executor.restart_unit(unit) {
                Ok(msg) => ExecResponse {
                    ok: true,
                    result: Some(Value::String(msg)),
                    error: None,
                },
                Err(e) => ExecResponse {
                    ok: false,
                    result: None,
                    error: Some(e.to_string()),
                },
            }
        }
        "execute_remediation_plan" => {
            let plan_id = req
                .params
                .get("plan_id")
                .and_then(|v| v.as_str())
                .unwrap_or("local");
            let actions: Vec<crate::agent::executor::RemediationActionSpec> = req
                .params
                .get("actions")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let result = executor.execute_remediation_plan(plan_id, &actions);
            ExecResponse {
                ok: true,
                result: Some(serde_json::to_value(result).unwrap_or(Value::Null)),
                error: None,
            }
        }
        "collect_support_bundle" => match executor.collect_support_bundle() {
            Ok(bytes) => {
                use base64::{engine::general_purpose::STANDARD, Engine};
                ExecResponse {
                    ok: true,
                    result: Some(serde_json::json!({
                        "format": "tar.zst",
                        "encoding": "base64",
                        "data": STANDARD.encode(bytes),
                    })),
                    error: None,
                }
            }
            Err(e) => ExecResponse {
                ok: false,
                result: None,
                error: Some(e.to_string()),
            },
        },
        "start_unit" | "stop_unit" => {
            let op = req.action.trim_end_matches("_unit");
            let unit = req
                .params
                .get("unit")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match executor.control_unit(op, unit) {
                Ok(msg) => ExecResponse {
                    ok: true,
                    result: Some(Value::String(msg)),
                    error: None,
                },
                Err(e) => ExecResponse {
                    ok: false,
                    result: None,
                    error: Some(e.to_string()),
                },
            }
        }
        "power_action" => {
            let action = req
                .params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("reboot");
            let delay_secs = req
                .params
                .get("delay_secs")
                .and_then(|v| v.as_u64())
                .unwrap_or(1);
            let force = req
                .params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let status = crate::agent::packages::job_status();
            if let Some(why) = crate::agent::packages::blocks_power_action(&status, force) {
                return reply(Err(why.to_string()));
            }
            match run_power_action(action, delay_secs) {
                Ok(msg) => ExecResponse {
                    ok: true,
                    result: Some(Value::String(msg)),
                    error: None,
                },
                Err(e) => ExecResponse {
                    ok: false,
                    result: None,
                    error: Some(e.to_string()),
                },
            }
        }
        "expand_filesystem" => {
            let command = req
                .params
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let allowed = crate::agent::policy::AgentPolicy::load()
                .capabilities
                .storage_ops
                .expand;
            reply(if !allowed {
                Err("storage expand disabled by local policy".into())
            } else {
                run_expansion(command)
            })
        }
        // The socket is reachable by anything running as zyvor-agent (guest-exec
        // included), so each of these checks policy here, not only in the agent.
        "account" => {
            use crate::agent::qga_accounts as accounts;
            let op = req.params.get("op").and_then(|v| v.as_str()).unwrap_or("");
            let args = req.params.get("args").cloned().unwrap_or(Value::Null);
            reply(match op {
                "ssh_add" => accounts::ssh_add(&args),
                "ssh_remove" => accounts::ssh_remove(&args),
                "ssh_get" => accounts::ssh_get(&args),
                "set_user_password" => accounts::set_user_password(&args),
                other => Err(format!("unsupported account op: {other}")),
            })
        }
        "install_packages" | "upgrade_packages" => {
            let allowed = crate::agent::policy::AgentPolicy::load()
                .capabilities
                .packages
                .install;
            reply(if !allowed {
                Err("package install disabled by local policy".into())
            } else {
                use crate::agent::packages;
                let (name, run): (_, fn(&Value) -> Result<Value>) =
                    if req.action == "install_packages" {
                        ("install", packages::install)
                    } else {
                        ("upgrade", packages::upgrade)
                    };
                packages::start_job(name, req.params.clone(), run, packages::JOB_WAIT)
            })
        }
        "package_status" => reply(Ok(crate::agent::packages::job_status())),
        // `guest_admin::run` checks the policy switch itself.
        "admin" => {
            let method = req
                .params
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let params = req.params.get("params").cloned().unwrap_or(Value::Null);
            reply(crate::agent::guest_admin::run(method, &params).map_err(|e| e.to_string()))
        }
        "create_user" | "delete_user" => {
            let allowed = crate::agent::policy::AgentPolicy::load()
                .capabilities
                .user_management;
            reply(if !allowed {
                Err("user management disabled by local policy".into())
            } else if req.action == "create_user" {
                crate::agent::account_admin::create(&req.params).map_err(|e| e.to_string())
            } else {
                crate::agent::account_admin::delete(&req.params).map_err(|e| e.to_string())
            })
        }
        "fsfreeze" => {
            let op = req.params.get("op").and_then(|v| v.as_str()).unwrap_or("");
            let thaw = match op {
                "freeze" => false,
                "thaw" => true,
                other => {
                    return ExecResponse {
                        ok: false,
                        result: None,
                        error: Some(format!("unsupported fsfreeze op: {other}")),
                    }
                }
            };
            match local_fsfreeze(thaw) {
                Ok(()) => ExecResponse {
                    ok: true,
                    result: Some(Value::String(op.to_string())),
                    error: None,
                },
                Err(e) => ExecResponse {
                    ok: false,
                    result: None,
                    error: Some(e.to_string()),
                },
            }
        }
        "time_sync" => match run_time_sync() {
            Ok(msg) => ExecResponse {
                ok: true,
                result: Some(Value::String(msg)),
                error: None,
            },
            Err(e) => ExecResponse {
                ok: false,
                result: None,
                error: Some(e.to_string()),
            },
        },
        "apply_staged_update"
            if !crate::agent::policy::AgentPolicy::load()
                .actions
                .self_update
                .enabled =>
        {
            reply(Err("self update disabled by local policy".into()))
        }
        "apply_staged_update" => match crate::agent::updater::apply_staged_update_privileged() {
            Ok(msg) => ExecResponse {
                ok: true,
                result: Some(serde_json::json!({ "message": msg })),
                error: None,
            },
            Err(e) => ExecResponse {
                ok: false,
                result: None,
                error: Some(e.to_string()),
            },
        },
        other => ExecResponse {
            ok: false,
            result: None,
            error: Some(format!("unsupported executor action: {other}")),
        },
    }
}

#[cfg(unix)]
fn reply(result: Result<Value, String>) -> ExecResponse {
    match result {
        Ok(value) => ExecResponse {
            ok: true,
            result: Some(value),
            error: None,
        },
        Err(e) => ExecResponse {
            ok: false,
            result: None,
            error: Some(e),
        },
    }
}

/// The argv for an expansion command, if it is exactly one the agent generates.
/// No shell is involved: the text comes from a socket any zyvor-agent process can use.
pub fn expansion_argv(command: &str) -> Option<Vec<&str>> {
    let path = |p: &str| {
        p.starts_with('/')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_.-".contains(c))
    };
    let argv: Vec<&str> = command.split(' ').collect();
    let ok = match argv.as_slice() {
        ["xfs_growfs" | "resize2fs", target] => path(target),
        ["btrfs", "filesystem", "resize", "max", target] => path(target),
        ["lvextend", "-l", "+100%FREE", "-r", target] => path(target),
        _ => false,
    };
    ok.then_some(argv)
}

#[cfg(unix)]
fn run_expansion(command: &str) -> Result<Value, String> {
    let argv =
        expansion_argv(command).ok_or_else(|| format!("refused expansion command: {command}"))?;
    match std::process::Command::new(argv[0])
        .args(&argv[1..])
        .status()
    {
        Ok(s) if s.success() => Ok(Value::String(format!("expanded via {command}"))),
        Ok(s) => Err(format!("{command}: {s}")),
        Err(e) => Err(e.to_string()),
    }
}

/// Freeze (`thaw == false`) or thaw the root filesystem with `fsfreeze(8)` in this process.
/// Needs CAP_SYS_ADMIN, so it only works as root: the unprivileged agent must go through
/// [`fsfreeze`], which uses the privileged helper when it is running.
pub fn local_fsfreeze(thaw: bool) -> Result<()> {
    let flag = if thaw { "-u" } else { "-f" };
    let out = std::process::Command::new("fsfreeze")
        .args([flag, "/"])
        .output()
        .context("run fsfreeze")?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
    anyhow::bail!(
        "fsfreeze {flag} / failed: {}{}",
        out.status,
        if why.is_empty() {
            String::new()
        } else {
            format!(": {why}")
        }
    )
}

/// Freeze or thaw the root filesystem on behalf of the agent. The agent runs unprivileged
/// with no capabilities (see `templates/agent/guestkit-agent.service`), so the request is sent
/// to the privileged helper (`guestkitd-exec`); without a helper the call is made in-process,
/// which only works when the agent itself runs as root.
pub fn fsfreeze(thaw: bool) -> Result<()> {
    if executor_available() {
        call_executor(
            "fsfreeze",
            serde_json::json!({ "op": if thaw { "thaw" } else { "freeze" } }),
        )
        .map(|_| ())
    } else {
        local_fsfreeze(thaw)
    }
}

/// Schedule a reboot/shutdown via the platform shutdown command.
pub fn run_power_action(action: &str, delay_secs: u64) -> Result<String> {
    use std::process::Command;
    let status = if cfg!(target_os = "windows") {
        let flag = if action == "reboot" { "/r" } else { "/s" };
        Command::new("shutdown")
            .args([flag, "/t", &delay_secs.to_string()])
            .status()?
    } else {
        // shutdown(8) takes minutes; round the delay up.
        let minutes = delay_secs.div_ceil(60);
        let flag = if action == "reboot" { "-r" } else { "-h" };
        Command::new("shutdown")
            .args([flag, &format!("+{minutes}")])
            .status()?
    };
    if status.success() {
        Ok(format!("{action} scheduled in {delay_secs}s"))
    } else {
        anyhow::bail!("shutdown command failed: {status}")
    }
}

/// Trigger an immediate clock sync via chrony/timedatectl (or w32tm).
pub fn run_time_sync() -> Result<String> {
    use std::process::Command;
    let attempts: &[(&str, &[&str])] = if cfg!(target_os = "windows") {
        &[("w32tm", &["/resync"])]
    } else {
        &[
            ("chronyc", &["makestep"]),
            ("timedatectl", &["set-ntp", "true"]),
        ]
    };
    for (cmd, args) in attempts {
        if let Ok(output) = Command::new(cmd).args(*args).output() {
            if output.status.success() {
                return Ok(format!("time sync triggered via {cmd}"));
            }
        }
    }
    anyhow::bail!("no time sync mechanism succeeded (tried chronyc/timedatectl or w32tm)")
}

#[cfg(not(unix))]
pub fn call_executor(_action: &str, _params: Value) -> Result<Value> {
    anyhow::bail!("privileged helper IPC is Unix-only; Windows runs in-process")
}

#[cfg(not(unix))]
pub fn spawn_executor_server() -> Result<()> {
    anyhow::bail!("privileged helper IPC is Unix-only")
}

#[cfg(unix)]
pub fn call_executor(action: &str, params: Value) -> Result<Value> {
    let path = client_socket_path();
    if !Path::new(&path).exists() {
        return Err(anyhow::anyhow!("executor socket not available at {path}"));
    }
    let mut stream = UnixStream::connect(&path).with_context(|| format!("connect {path}"))?;
    let req = ExecRequest {
        action: action.to_string(),
        params,
    };
    let bytes = serde_json::to_vec(&req)?;
    write_frame(&mut stream, &bytes)?;
    let mut reader = stream.try_clone()?;
    let frame = read_frame(&mut reader).map_err(|e| anyhow::anyhow!("{e}"))?;
    let resp: ExecResponse = serde_json::from_slice(&frame).context("parse exec response")?;
    if resp.ok {
        Ok(resp.result.unwrap_or(Value::Null))
    } else {
        Err(anyhow::anyhow!(
            "{}",
            resp.error.unwrap_or_else(|| "executor failed".into())
        ))
    }
}

/// Where to reach the helper. Self-update replaces only `guestkitd`, so a new agent
/// can be running beside an older helper that still listens on the old path.
#[cfg_attr(not(unix), allow(dead_code))]
fn client_socket_path() -> String {
    if let Ok(path) = std::env::var("ZYVOR_EXEC_SOCKET") {
        return path;
    }
    if !Path::new(EXEC_SOCKET_PATH).exists() && Path::new(LEGACY_EXEC_SOCKET_PATH).exists() {
        return LEGACY_EXEC_SOCKET_PATH.to_string();
    }
    EXEC_SOCKET_PATH.to_string()
}

/// Set inside the privileged helper process so executor methods invoked by
/// `dispatch` run their local fallback instead of connecting back to the
/// helper's own socket (which would recurse indefinitely).
static IN_HELPER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn executor_available() -> bool {
    if cfg!(not(unix)) {
        return false;
    }
    if IN_HELPER.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let path = client_socket_path();
    Path::new(&path).exists()
}

#[cfg(all(test, unix))]
mod fsfreeze_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn dispatch_refuses_unknown_fsfreeze_ops() {
        let executor = crate::agent::executor::Executor::new();
        for op in ["", "status", "freeze; reboot", "-f"] {
            let resp = dispatch(
                &executor,
                &ExecRequest {
                    action: "fsfreeze".into(),
                    params: serde_json::json!({ "op": op }),
                },
            );
            assert!(!resp.ok, "op {op:?} must be refused");
            assert!(resp.error.unwrap().contains("unsupported fsfreeze op"));
        }
    }

    /// `local_fsfreeze` runs `fsfreeze -f /` / `-u /` and reports failure with the tool's own
    /// message, instead of claiming success because the binary could be spawned.
    #[test]
    fn local_fsfreeze_checks_the_exit_status_and_passes_the_right_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("args");
        let bin = dir.path().join("fsfreeze");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\necho \"$@\" >> {}\n[ \"$FAKE_FSFREEZE_FAIL\" = 1 ] && {{ echo 'Operation not permitted' >&2; exit 1; }}\nexit 0\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{old}", dir.path().display()));

        std::env::remove_var("FAKE_FSFREEZE_FAIL");
        local_fsfreeze(false).unwrap();
        local_fsfreeze(true).unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "-f /\n-u /\n");

        std::env::set_var("FAKE_FSFREEZE_FAIL", "1");
        let err = local_fsfreeze(false).unwrap_err().to_string();
        assert!(err.contains("Operation not permitted"), "{err}");

        std::env::remove_var("FAKE_FSFREEZE_FAIL");
        std::env::set_var("PATH", old);
    }
}

#[cfg(test)]
mod expansion_tests {
    use super::expansion_argv;

    #[test]
    fn only_the_generated_commands_are_accepted() {
        for good in [
            "xfs_growfs /",
            "resize2fs /dev/vda1",
            "btrfs filesystem resize max /data",
            "lvextend -l +100%FREE -r /dev/mapper/rl-root",
        ] {
            assert!(expansion_argv(good).is_some(), "{good}");
        }
        for bad in [
            "resize2fs $(id)",
            "xfs_growfs `id`",
            "xfs_growfs /\nid",
            "resize2fs /dev/vda1; id",
            "lvextend --config x /dev/a",
            "sh -c id",
        ] {
            assert!(expansion_argv(bad).is_none(), "{bad:?}");
        }
    }
}
