// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Host-side raw QEMU guest-agent client.
//!
//! Talks the QGA wire format (one JSON object per line) over a unix socket.
//! This is the GuestKit replacement for `virsh qemu-agent-command`.

use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Well-known QGA channel socket locations used by libvirt and KubeVirt
/// virt-launcher. First existing socket wins.
pub const QGA_SOCKET_CANDIDATES: &[&str] = &[
    "/var/run/kubevirt-private/libvirt/qemu/channel/target/org.qemu.guest_agent.0",
    "/var/run/libvirt/qemu/channel/target/org.qemu.guest_agent.0",
    "/var/lib/libvirt/qemu/channel/target/org.qemu.guest_agent.0",
    "/var/run/kubevirt/guest-agent.sock",
];

/// Discover a QGA unix socket on this host (or inside virt-launcher).
pub fn discover_qga_socket(extra: &[PathBuf]) -> Option<PathBuf> {
    for p in extra {
        if is_socket(p) {
            return Some(p.clone());
        }
    }
    for raw in QGA_SOCKET_CANDIDATES {
        let p = PathBuf::from(raw);
        if is_socket(&p) {
            return Some(p);
        }
    }
    search_tree(Path::new("/var/run/kubevirt-private"))
        .or_else(|| search_tree(Path::new("/var/run/libvirt")))
        .or_else(|| search_tree(Path::new("/var/lib/libvirt/qemu/channel")))
}

fn is_socket(path: &Path) -> bool {
    path.exists()
        && std::fs::metadata(path)
            .map(|m| m.file_type().is_socket())
            .unwrap_or(false)
}

fn search_tree(root: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = search_tree(&path) {
                return Some(found);
            }
        } else {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if (name.contains("guest_agent") || name.contains("org.qemu.guest_agent"))
                && is_socket(&path)
            {
                return Some(path);
            }
        }
    }
    None
}

/// Build a QGA request body.
pub fn qga_request(execute: &str, arguments: Option<Value>) -> Value {
    match arguments {
        Some(args) if !args.is_null() => json!({
            "execute": execute,
            "arguments": args
        }),
        _ => json!({ "execute": execute }),
    }
}

/// Send one QGA command to `socket_path` and parse the JSON reply.
pub fn call_qga_socket(
    socket_path: &str,
    execute: &str,
    arguments: Option<Value>,
    timeout: Duration,
) -> Result<Value> {
    let body = qga_request(execute, arguments);
    call_qga_socket_raw(socket_path, &serde_json::to_string(&body)?, timeout)
}

/// Send a raw JSON line to the QGA socket and parse the JSON reply.
///
/// The channel can still hold replies to requests that an earlier caller gave
/// up on, so the connection is synchronised with `guest-sync-delimited` first
/// and everything before the matching reply is discarded. The request is not
/// sent if the agent does not answer the sync. `timeout` covers both steps.
pub fn call_qga_socket_raw(socket_path: &str, json_line: &str, timeout: Duration) -> Result<Value> {
    let deadline = Instant::now() + timeout;
    let stream = UnixStream::connect(socket_path)
        .with_context(|| format!("connect to QGA socket {socket_path}"))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut reader = BufReader::new(stream);

    sync_channel(&mut reader, deadline)
        .with_context(|| format!("sync with guest agent on {socket_path}"))?;

    let mut payload = json_line.as_bytes().to_vec();
    if !payload.ends_with(b"\n") {
        payload.push(b'\n');
    }
    write_all(&mut reader, &payload).context("write QGA request")?;

    let line = read_reply_line(&mut reader, deadline).context("read QGA response")?;
    let trimmed = std::str::from_utf8(&line)
        .context("QGA response is not UTF-8")?
        .trim();
    if trimmed.is_empty() {
        anyhow::bail!("empty response from QGA socket {socket_path}");
    }
    serde_json::from_str(trimmed).with_context(|| format!("parse QGA response {trimmed}"))
}

fn write_all(reader: &mut BufReader<UnixStream>, bytes: &[u8]) -> std::io::Result<()> {
    let stream = reader.get_mut();
    stream.write_all(bytes)?;
    stream.flush()
}

/// Read one line, waiting no later than `deadline`.
fn read_reply_line(reader: &mut BufReader<UnixStream>, deadline: Instant) -> Result<Vec<u8>> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        anyhow::bail!("timed out waiting for the guest agent");
    }
    reader.get_ref().set_read_timeout(Some(remaining))?;
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 {
        anyhow::bail!("guest agent channel closed");
    }
    Ok(line)
}

/// A value no earlier connection is likely to have used.
fn sync_id() -> i64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mixed =
        nanos ^ (u64::from(std::process::id()) << 40) ^ COUNTER.fetch_add(1, Ordering::Relaxed);
    (mixed & i64::MAX as u64) as i64
}

fn sync_channel(reader: &mut BufReader<UnixStream>, deadline: Instant) -> Result<()> {
    let id = sync_id();
    let request = qga_request("guest-sync-delimited", Some(json!({ "id": id })));
    // 0xFF makes the agent drop any partial request left in its parser.
    let mut payload = vec![0xFF];
    payload.extend(serde_json::to_vec(&request)?);
    payload.push(b'\n');
    write_all(reader, &payload).context("write guest-sync-delimited")?;

    loop {
        let line = read_reply_line(reader, deadline)?;
        // The agent puts 0xFF in front of the sync reply; anything up to it,
        // including half of an older reply, is not ours.
        let start = line.iter().rposition(|&b| b == 0xFF).map_or(0, |i| i + 1);
        let reply = serde_json::from_slice::<Value>(&line[start..]).ok();
        if reply.and_then(|v| v["return"].as_i64()) == Some(id) {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::os::unix::net::UnixListener;
    use std::thread::JoinHandle;

    /// An agent that already has `stale` bytes queued and answers one command.
    fn fake_agent(path: &Path, stale: &'static [u8]) -> JoinHandle<()> {
        let listener = UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            reader.get_mut().write_all(stale).unwrap();

            let mut sync = Vec::new();
            reader.read_until(b'\n', &mut sync).unwrap();
            assert_eq!(sync[0], 0xFF);
            let sync: Value = serde_json::from_slice(&sync[1..]).unwrap();
            assert_eq!(sync["execute"], "guest-sync-delimited");
            let mut reply = vec![0xFF];
            reply.extend(format!("{{\"return\": {}}}\n", sync["arguments"]["id"]).into_bytes());
            reader.get_mut().write_all(&reply).unwrap();

            let mut command = String::new();
            reader.read_line(&mut command).unwrap();
            assert!(command.contains("guest-exec"));
            reader
                .get_mut()
                .write_all(b"{\"return\": {\"pid\": 42}}\n")
                .unwrap();
        })
    }

    fn call_with_stale(stale: &'static [u8]) -> Value {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qga.sock");
        let agent = fake_agent(&path, stale);
        let reply = call_qga_socket(
            path.to_str().unwrap(),
            "guest-exec",
            Some(json!({"path": "/bin/true"})),
            Duration::from_secs(5),
        )
        .unwrap();
        agent.join().unwrap();
        reply
    }

    #[test]
    fn replies_to_earlier_requests_are_discarded() {
        let reply = call_with_stale(b"{\"return\": {}}\n{\"return\": 7}\n");
        assert_eq!(reply["return"]["pid"], 42);
    }

    #[test]
    fn half_an_earlier_reply_is_discarded() {
        let reply = call_with_stale(b"{\"return\": {\"exit");
        assert_eq!(reply["return"]["pid"], 42);
    }

    #[test]
    fn command_is_not_sent_when_the_agent_does_not_sync() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qga.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let agent = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(b"{\"return\": {}}\n").unwrap();
            let mut received = Vec::new();
            std::io::Read::read_to_end(&mut stream, &mut received).unwrap();
            String::from_utf8_lossy(&received).into_owned()
        });
        let error = call_qga_socket(
            path.to_str().unwrap(),
            "guest-exec",
            None,
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("sync with guest agent"));
        let received = agent.join().unwrap();
        assert!(!received.contains("guest-exec"));
    }

    #[test]
    fn request_without_arguments() {
        let v = qga_request("guest-ping", None);
        assert_eq!(v["execute"], "guest-ping");
        assert!(v.get("arguments").is_none());
    }

    #[test]
    fn request_with_arguments() {
        let v = qga_request("guest-exec", Some(json!({"path": "/bin/true"})));
        assert_eq!(v["execute"], "guest-exec");
        assert_eq!(v["arguments"]["path"], "/bin/true");
    }

    #[test]
    fn request_ignores_null_arguments() {
        let v = qga_request("guest-ping", Some(Value::Null));
        assert!(v.get("arguments").is_none());
    }
}
