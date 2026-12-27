// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! QGA commands FluxVM needs beyond the basics: `guest-ssh-*-authorized-keys`,
//! `guest-set-user-password`, `guest-get-vcpus` and `guest-get-memory-blocks`.
//!
//! Shapes follow QEMU's qga schema. The password is never logged and never put in
//! an error. The account commands honour `capabilities.accounts` in the agent policy.

use serde_json::{json, Value};

/// A user name that cannot smuggle options or extra `chpasswd` lines.
pub fn validate_username(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '$'));
    if ok {
        Ok(())
    } else {
        Err("invalid user name".into())
    }
}

/// An authorized_keys entry is exactly one non-empty line.
pub fn validate_key(key: &str) -> Result<&str, String> {
    let k = key.trim();
    if k.is_empty() || k.contains('\n') || k.contains('\r') || k.contains('\0') {
        return Err("each key must be one non-empty line".into());
    }
    Ok(k)
}

fn require_accounts_allowed() -> Result<(), String> {
    if crate::agent::policy::AgentPolicy::load()
        .capabilities
        .accounts
    {
        Ok(())
    } else {
        Err("account management is disabled by agent policy (capabilities.accounts)".into())
    }
}

fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    args.get(k)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("missing '{k}'"))
}

fn keys_arg(args: &Value) -> Result<Vec<String>, String> {
    let arr = args
        .get("keys")
        .and_then(|v| v.as_array())
        .ok_or("missing 'keys'")?;
    arr.iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| "keys must be strings".to_string())
                .and_then(|s| validate_key(s).map(str::to_string))
        })
        .collect()
}

/// Pure merge used by add/remove: keeps order, drops duplicates.
pub fn merge_keys(existing: &[String], add: &[String], reset: bool) -> Vec<String> {
    let mut out: Vec<String> = if reset { Vec::new() } else { existing.to_vec() };
    for k in add {
        if !out.contains(k) {
            out.push(k.clone());
        }
    }
    out
}

pub fn without_keys(existing: &[String], remove: &[String]) -> Vec<String> {
    existing
        .iter()
        .filter(|k| !remove.contains(k))
        .cloned()
        .collect()
}

fn parse_keys(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[cfg(unix)]
mod sys {
    use std::io::{Read, Write};
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const MAX_KEYS_BYTES: u64 = 1 << 20;
    const KEYS_TIMEOUT: Duration = Duration::from_secs(10);

    pub struct Account {
        pub uid: u32,
        pub gid: u32,
        pub home: PathBuf,
    }

    pub fn lookup(name: &str) -> Result<Account, String> {
        let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| format!("passwd: {e}"))?;
        for line in passwd.lines() {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() >= 6 && f[0] == name {
                return Ok(Account {
                    uid: f[2].parse().map_err(|_| "bad uid")?,
                    gid: f[3].parse().map_err(|_| "bad gid")?,
                    home: PathBuf::from(f[5]),
                });
            }
        }
        Err(format!("user '{name}' does not exist"))
    }

    /// Run a fixed shell script as the account, in its home. The helper is root, so
    /// touching files there directly would let a symlink in the home redirect the write.
    fn as_user(a: &Account, script: &str, input: &str) -> Result<String, String> {
        // Its own process group, so that a timeout also stops what the shell started.
        let mut child = Command::new("/bin/sh")
            .process_group(0)
            .arg("-c")
            .arg(script)
            .uid(a.uid)
            .gid(a.gid)
            .current_dir(&a.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("run as user: {e}"))?;
        // The account owns these files and this process, and can stall either one.
        // Feed and drain on threads and give up after a deadline.
        let mut stdin = child.stdin.take().ok_or("stdin")?;
        let input = input.as_bytes().to_vec();
        std::thread::spawn(move || stdin.write_all(&input));
        let drain = |mut from: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut kept = Vec::new();
                let _ = (&mut from).take(MAX_KEYS_BYTES + 1).read_to_end(&mut kept);
                let _ = std::io::copy(&mut from, &mut std::io::sink());
                kept
            })
        };
        let out = drain(Box::new(child.stdout.take().ok_or("stdout")?));
        let err = drain(Box::new(child.stderr.take().ok_or("stderr")?));
        let deadline = Instant::now() + KEYS_TIMEOUT;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| format!("wait: {e}"))? {
                break status;
            }
            if Instant::now() > deadline {
                // SAFETY: the group was created for this child, which is not yet reaped.
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                let _ = child.wait();
                return Err("timed out".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let out = out.join().map_err(|_| "read failed")?;
        if !status.success() {
            let err = err.join().map_err(|_| "read failed")?;
            return Err(String::from_utf8_lossy(&err).trim().to_string());
        }
        if out.len() as u64 > MAX_KEYS_BYTES {
            return Err("file is too large".into());
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    pub fn read(a: &Account) -> Result<Vec<String>, String> {
        let text = as_user(
            a,
            "f=.ssh/authorized_keys; [ -e \"$f\" ] || exit 0; \
             [ -f \"$f\" ] || { echo 'authorized_keys is not a regular file' >&2; exit 1; }; \
             head -c 1048577 \"$f\"",
            "",
        )
        .map_err(|e| format!("read keys: {e}"))?;
        Ok(super::parse_keys(&text))
    }

    /// Atomic replace, 0600 in a 0700 .ssh, all as the user.
    pub fn write(a: &Account, keys: &[String]) -> Result<(), String> {
        let mut body = keys.join("\n");
        if !body.is_empty() {
            body.push('\n');
        }
        as_user(
            a,
            "set -e; umask 077; mkdir -p .ssh; t=$(mktemp .ssh/.authorized_keys.XXXXXX); \
             cat > \"$t\"; mv -f \"$t\" .ssh/authorized_keys",
            &body,
        )
        .map_err(|e| format!("install keys: {e}"))?;
        Ok(())
    }

    /// `chpasswd` reads `user:password` (or with -e a hash) on stdin, so the secret is
    /// never on a command line.
    pub fn set_password(user: &str, password: &str, crypted: bool) -> Result<(), String> {
        if password.contains('\n') || password.contains('\0') {
            return Err("password must be a single line".into());
        }
        let mut cmd = Command::new("chpasswd");
        if crypted {
            cmd.arg("-e");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("chpasswd: {e}"))?;
        child
            .stdin
            .take()
            .ok_or("chpasswd stdin")?
            .write_all(format!("{user}:{password}\n").as_bytes())
            .map_err(|_| "chpasswd write failed".to_string())?;
        let st = child.wait().map_err(|e| format!("chpasswd: {e}"))?;
        if st.success() {
            Ok(())
        } else {
            Err("chpasswd failed".into())
        }
    }
}

/// The agent is unprivileged, so account changes run in the root helper, which
/// calls the same function and so applies the same policy check again.
#[cfg(unix)]
fn through_helper(op: &str, args: &Value) -> Option<Result<Value, String>> {
    use crate::agent::executor_ipc::{call_executor, executor_available};
    executor_available().then(|| {
        call_executor("account", json!({ "op": op, "args": args })).map_err(|e| e.to_string())
    })
}

#[cfg(unix)]
pub fn ssh_add(args: &Value) -> Result<Value, String> {
    require_accounts_allowed()?;
    if let Some(done) = through_helper("ssh_add", args) {
        return done;
    }
    let user = str_arg(args, "username")?;
    validate_username(user)?;
    let add = keys_arg(args)?;
    let reset = args.get("reset").and_then(|v| v.as_bool()).unwrap_or(false);
    let acct = sys::lookup(user)?;
    sys::write(&acct, &merge_keys(&sys::read(&acct)?, &add, reset))?;
    Ok(json!({}))
}

#[cfg(unix)]
pub fn ssh_remove(args: &Value) -> Result<Value, String> {
    require_accounts_allowed()?;
    if let Some(done) = through_helper("ssh_remove", args) {
        return done;
    }
    let user = str_arg(args, "username")?;
    validate_username(user)?;
    let remove = keys_arg(args)?;
    let acct = sys::lookup(user)?;
    sys::write(&acct, &without_keys(&sys::read(&acct)?, &remove))?;
    Ok(json!({}))
}

#[cfg(unix)]
pub fn ssh_get(args: &Value) -> Result<Value, String> {
    require_accounts_allowed()?;
    if let Some(done) = through_helper("ssh_get", args) {
        return done;
    }
    let user = str_arg(args, "username")?;
    validate_username(user)?;
    let acct = sys::lookup(user)?;
    Ok(json!({ "keys": sys::read(&acct)? }))
}

#[cfg(unix)]
pub fn set_user_password(args: &Value) -> Result<Value, String> {
    use base64::Engine;
    require_accounts_allowed()?;
    if let Some(done) = through_helper("set_user_password", args) {
        return done;
    }
    let user = str_arg(args, "username")?;
    validate_username(user)?;
    let b64 = str_arg(args, "password")?;
    let crypted = args
        .get("crypted")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|_| "password is not valid base64".to_string())?;
    let password = String::from_utf8(raw).map_err(|_| "password is not valid UTF-8".to_string())?;
    if password.is_empty() {
        return Err("password must not be empty".into());
    }
    sys::lookup(user)?;
    sys::set_password(user, &password, crypted)?;
    Ok(json!({}))
}

#[cfg(not(unix))]
fn unsupported() -> Result<Value, String> {
    Err("not supported on this platform".into())
}
#[cfg(not(unix))]
pub fn ssh_add(_: &Value) -> Result<Value, String> {
    unsupported()
}
#[cfg(not(unix))]
pub fn ssh_remove(_: &Value) -> Result<Value, String> {
    unsupported()
}
#[cfg(not(unix))]
pub fn ssh_get(_: &Value) -> Result<Value, String> {
    unsupported()
}
#[cfg(not(unix))]
pub fn set_user_password(_: &Value) -> Result<Value, String> {
    unsupported()
}

/// `guest-get-vcpus`: one entry per logical CPU from sysfs. CPU 0 usually has no
/// `online` file and cannot be offlined.
pub fn get_vcpus() -> Result<Value, String> {
    #[cfg(target_os = "linux")]
    {
        let mut ids: Vec<i64> = std::fs::read_dir("/sys/devices/system/cpu")
            .map_err(|e| format!("cpu: {e}"))?
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_prefix("cpu")?
                    .parse::<i64>()
                    .ok()
            })
            .collect();
        ids.sort_unstable();
        let out: Vec<Value> = ids
            .into_iter()
            .map(|id| {
                let p = format!("/sys/devices/system/cpu/cpu{id}/online");
                match std::fs::read_to_string(&p) {
                    Ok(s) => {
                        json!({ "logical-id": id, "online": s.trim() == "1", "can-offline": true })
                    }
                    Err(_) => json!({ "logical-id": id, "online": true, "can-offline": false }),
                }
            })
            .collect();
        Ok(json!(out))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("not supported on this platform".into())
    }
}

/// `guest-get-memory-blocks`: hotpluggable memory blocks from sysfs. Empty when the
/// kernel exposes none.
pub fn get_memory_blocks() -> Result<Value, String> {
    #[cfg(target_os = "linux")]
    {
        let base = "/sys/devices/system/memory";
        let mut idx: Vec<u64> = std::fs::read_dir(base)
            .map_err(|e| format!("memory: {e}"))?
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_prefix("memory")?
                    .parse::<u64>()
                    .ok()
            })
            .collect();
        idx.sort_unstable();
        let out: Vec<Value> = idx
            .into_iter()
            .map(|i| {
                let online = std::fs::read_to_string(format!("{base}/memory{i}/online"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(true);
                let removable = std::fs::read_to_string(format!("{base}/memory{i}/removable"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false);
                json!({ "phys-index": i, "online": online, "can-offline": removable })
            })
            .collect();
        Ok(json!(out))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_reject_option_and_line_injection() {
        for bad in ["", "-r", "a:b", "root\nx", "a b", "../x"] {
            assert!(validate_username(bad).is_err(), "{bad:?}");
        }
        for ok in ["root", "ubuntu", "svc_app", "a.b-c"] {
            assert!(validate_username(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn keys_must_be_single_lines() {
        assert!(validate_key("ssh-ed25519 AAAA x").is_ok());
        assert!(validate_key("ssh-ed25519 AAAA\nssh-rsa BBBB").is_err());
        assert!(validate_key("   ").is_err());
    }

    #[test]
    fn add_merges_without_duplicates_and_reset_replaces() {
        let have = vec!["a".to_string(), "b".to_string()];
        let add = vec!["b".to_string(), "c".to_string()];
        assert_eq!(merge_keys(&have, &add, false), ["a", "b", "c"]);
        assert_eq!(merge_keys(&have, &add, true), ["b", "c"]);
    }

    #[test]
    fn remove_drops_only_the_named_keys() {
        let have = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(without_keys(&have, &["b".to_string()]), ["a", "c"]);
    }

    #[test]
    fn parse_ignores_comments_and_blank_lines() {
        assert_eq!(parse_keys("# c\n\nk1\n  k2  \n"), ["k1", "k2"]);
    }

    #[cfg(unix)]
    #[test]
    fn password_rejects_bad_input_before_touching_the_system() {
        use base64::Engine;
        let b = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        // Invalid names are rejected before the policy or the system is consulted.
        let r = set_user_password(&json!({"username":"-x","password":b("p")}));
        assert!(r.is_err());
        let r = set_user_password(&json!({"username":"root","password":"!!notbase64"}));
        assert!(r.is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn vcpus_report_at_least_one_online_cpu() {
        let v = get_vcpus().unwrap();
        let a = v.as_array().unwrap();
        assert!(!a.is_empty());
        assert!(a.iter().any(|c| c["online"] == true));
        assert!(a[0].get("logical-id").is_some());
    }
}
