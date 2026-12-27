// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! org.freedesktop.login1 D-Bus collector.

use anyhow::{Context, Result};
use guestkit_agent_protocol::{LoggedInUser, LoginState, ShutdownInhibitor};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

/// `ListSessions` row, `a(susso)`: id, uid, user, seat, path.
type SessionRow = (String, u32, String, String, OwnedObjectPath);

/// `ListInhibitors` row, `a(ssssuu)`: what, who, why, mode, uid, pid.
type InhibitorRow = (String, String, String, String, u32, u32);

pub fn collect_login_state() -> Result<LoginState> {
    let conn = Connection::system().context("connect to system dbus")?;
    let manager = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;

    let idle_hint: bool = manager.get_property("IdleHint").unwrap_or(false);

    let sessions: Vec<SessionRow> = manager.call("ListSessions", &()).unwrap_or_default();
    let logged_in_users = sessions
        .into_iter()
        .map(|(_, _, name, seat, _)| LoggedInUser {
            name,
            seat,
            session_type: "unknown".into(),
            active: true,
        })
        .collect();

    let held: Vec<InhibitorRow> = manager.call("ListInhibitors", &()).unwrap_or_default();
    let inhibitors = held
        .into_iter()
        .map(|(what, who, why, mode, ..)| ShutdownInhibitor {
            what,
            who,
            why,
            mode,
        })
        .collect();

    Ok(LoginState {
        logged_in_users,
        inhibitors,
        idle_hint,
    })
}
