// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Parser for `journalctl -o json` output (one JSON object per line).
//!
//! Written from the public `systemd.journal-fields(7)` and `journalctl(1)`
//! documentation. In JSON output every field value is one of:
//! a string; an array of byte values (a field that is not valid UTF-8);
//! `null` (a field larger than the size limit); or an array of the above
//! (a field that occurs more than once in the entry).

use guestkit_agent_protocol::JournalEntrySummary;
use serde_json::Value;

/// Render one JSON field value as text. For repeated fields the first value wins.
pub(crate) fn field_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(items) => {
            if !items.is_empty() && items.iter().all(|i| i.as_u64().is_some_and(|b| b <= 255)) {
                let bytes: Vec<u8> = items
                    .iter()
                    .filter_map(|i| i.as_u64())
                    .map(|b| b as u8)
                    .collect();
                Some(String::from_utf8_lossy(&bytes).into_owned())
            } else {
                items.iter().find_map(field_string)
            }
        }
        _ => None,
    }
}

fn field(json: &Value, name: &str) -> Option<String> {
    json.get(name).and_then(field_string)
}

/// Build a summary from one decoded entry. `PRIORITY` and the timestamps are
/// emitted by journalctl as strings; numbers are accepted too.
pub(crate) fn parse_entry(json: &Value, default_unit: &str) -> JournalEntrySummary {
    JournalEntrySummary {
        timestamp: field(json, "__REALTIME_TIMESTAMP").unwrap_or_default(),
        priority: field(json, "PRIORITY")
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or(6),
        unit: field(json, "_SYSTEMD_UNIT").unwrap_or_else(|| default_unit.to_string()),
        message: field(json, "MESSAGE").unwrap_or_default(),
    }
}

/// Parse a whole stdout capture. Returns the entries and the cursor of the
/// last entry that carried one. Lines that are not JSON objects are skipped.
pub(crate) fn parse_stream(
    text: &str,
    default_unit: &str,
) -> (Vec<JournalEntrySummary>, Option<String>) {
    let mut entries = Vec::new();
    let mut cursor = None;
    for line in text.lines() {
        let Ok(json) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if !json.is_object() {
            continue;
        }
        if let Some(c) = field(&json, "__CURSOR") {
            cursor = Some(c);
        }
        entries.push(parse_entry(&json, default_unit));
    }
    (entries, cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_fields_and_defaults() {
        let (e, c) = parse_stream(
            r#"{"MESSAGE":"hi","PRIORITY":"3","_SYSTEMD_UNIT":"a.service","__REALTIME_TIMESTAMP":"1700000000000000","__CURSOR":"s=1;i=2"}
{"MESSAGE":"bare"}"#,
            "dflt.service",
        );
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].priority, 3);
        assert_eq!(e[0].unit, "a.service");
        assert_eq!(e[0].timestamp, "1700000000000000");
        assert_eq!(e[1].priority, 6);
        assert_eq!(e[1].unit, "dflt.service");
        assert_eq!(c.as_deref(), Some("s=1;i=2"));
    }

    #[test]
    fn binary_null_and_repeated_fields() {
        let (e, _) = parse_stream(
            r#"{"MESSAGE":[104,105,255],"PRIORITY":5}
{"MESSAGE":null}
{"MESSAGE":["first","second"]}
{"MESSAGE":[[111,107],"x"]}"#,
            "",
        );
        assert_eq!(e[0].message, "hi\u{fffd}");
        assert_eq!(e[0].priority, 5);
        assert_eq!(e[1].message, "");
        assert_eq!(e[2].message, "first");
        assert_eq!(e[3].message, "ok");
    }

    #[test]
    fn skips_garbage_lines() {
        let (e, c) = parse_stream("-- cursor: x\nnot json\n42\n{\"MESSAGE\":\"m\"}\n", "");
        assert_eq!(e.len(), 1);
        assert!(c.is_none());
    }
}
