// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Journal reader for the `journal-native` feature (Linux only).
//!
//! This used to link libsystemd (LGPL) through `libsystemd-sys`. It now runs
//! `journalctl -o json` and parses the documented JSON output, so nothing
//! from libsystemd is linked. Cursors come from the `__CURSOR` field of the
//! last entry and are fed back with `--after-cursor`, the same contract
//! `sd_journal_get_cursor` / `sd_journal_seek_cursor` offered.
//!
//! Tradeoff: one `journalctl` process per call instead of an in-process
//! reader, and `journalctl` must be on `PATH`. In exchange the on-disk
//! format (compression, compact mode, sealing) stays journalctl's problem.
//! If `journalctl` is missing or fails we return `None` and the caller falls
//! back to the generic path in `sd_journal`.

use crate::journal::analyze::analyze_journal;
use crate::journal::journalctl_json::parse_stream;
use crate::journal::sd_journal::{load_cursors, read_boot_id, save_cursors, BootSelector};
use guestkit_agent_protocol::JournalSlice;
use std::process::Command;

pub fn try_collect_journal_slice(
    unit: &str,
    limit: usize,
    boot: BootSelector,
) -> Option<JournalSlice> {
    if std::env::var("ZYVOR_JOURNAL_JOURNALCTL")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return None;
    }
    collect_with("journalctl", unit, limit, boot, true)
}

/// `persist` controls whether the cursor store on disk is read and written
/// (tests turn it off).
fn collect_with(
    program: &str,
    unit: &str,
    limit: usize,
    boot: BootSelector,
    persist: bool,
) -> Option<JournalSlice> {
    let boot_id = boot_id_for(program, boot);
    let cursor_key = format!("{}:{}", unit, boot.as_str());
    let mut store = if persist {
        load_cursors()
    } else {
        Default::default()
    };
    let after_cursor = store.cursors.get(&cursor_key).cloned();

    let mut cmd = Command::new(program);
    cmd.args(["--no-pager", "-o", "json"]);
    if !boot_id.is_empty() {
        cmd.arg(format!("_BOOT_ID={}", boot_id.replace('-', "")));
    }
    if !unit.is_empty() {
        cmd.arg(format!("_SYSTEMD_UNIT={unit}"));
    }
    match &after_cursor {
        // Everything after the cursor, oldest first; truncated below.
        Some(c) => {
            cmd.args(["--after-cursor", c]);
        }
        // No cursor yet: the newest `limit` entries, oldest first.
        None => {
            cmd.args(["-n", &limit.to_string()]);
        }
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (mut entries, mut last_cursor) = parse_stream(&text, unit);
    if entries.len() > limit {
        entries.truncate(limit);
        // Keep the cursor in step with the kept prefix.
        let kept: Vec<&str> = text.lines().take(limit).collect();
        last_cursor = parse_stream(&kept.join("\n"), unit).1;
    }

    if let Some(c) = last_cursor {
        store.cursors.insert(cursor_key.clone(), c);
        if persist {
            save_cursors(&store);
        }
    }

    let slice = JournalSlice {
        unit: unit.to_string(),
        boot_id,
        entries,
        summary: String::new(),
        error_count: 0,
        top_patterns: Vec::new(),
        last_error: None,
        cursor: store.cursors.get(&cursor_key).cloned(),
    };
    let analyzed = analyze_journal(&slice, 5);
    Some(JournalSlice {
        summary: if analyzed.top_patterns.is_empty() {
            format!(
                "{} journal entries collected (journalctl json)",
                analyzed.entries.len()
            )
        } else {
            analyzed.top_patterns.join("; ")
        },
        ..analyzed
    })
}

fn boot_id_for(program: &str, boot: BootSelector) -> String {
    match boot {
        BootSelector::Current => read_boot_id(),
        BootSelector::Previous => previous_boot_id(program).unwrap_or_default(),
        BootSelector::All => String::new(),
    }
}

fn previous_boot_id(program: &str) -> Option<String> {
    let current = read_boot_id();
    let out = Command::new(program)
        .args(["--list-boots", "--no-pager"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 && parts[2] != current {
            return Some(parts[2].to_string());
        }
    }
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fake(dir: &std::path::Path, body: &str) -> String {
        let p = dir.join("journalctl");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn collects_entries_and_cursor_from_fake_journalctl() {
        let d = tempfile::tempdir().unwrap();
        let prog = fake(
            d.path(),
            r#"cat <<'EOF'
{"MESSAGE":"one","PRIORITY":"6","__CURSOR":"c1","__REALTIME_TIMESTAMP":"1"}
{"MESSAGE":"two","PRIORITY":"3","__CURSOR":"c2","__REALTIME_TIMESTAMP":"2"}
EOF"#,
        );
        let s = collect_with(&prog, "u.service", 10, BootSelector::All, false).unwrap();
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.entries[1].message, "two");
        assert_eq!(s.cursor.as_deref(), Some("c2"));
    }

    #[test]
    fn truncates_to_limit_and_keeps_matching_cursor() {
        let d = tempfile::tempdir().unwrap();
        let prog = fake(
            d.path(),
            r#"printf '%s\n' '{"MESSAGE":"a","__CURSOR":"c1"}' '{"MESSAGE":"b","__CURSOR":"c2"}'"#,
        );
        let s = collect_with(&prog, "", 1, BootSelector::All, false).unwrap();
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.cursor.as_deref(), Some("c1"));
    }

    #[test]
    fn failing_or_missing_journalctl_returns_none() {
        let d = tempfile::tempdir().unwrap();
        let prog = fake(d.path(), "exit 1");
        assert!(collect_with(&prog, "", 1, BootSelector::All, false).is_none());
        assert!(collect_with("/nonexistent/journalctl", "", 1, BootSelector::All, false).is_none());
    }
}
