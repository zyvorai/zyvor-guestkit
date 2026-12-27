// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! org.freedesktop.systemd1 D-Bus collector.

use crate::evidence::snapshot::{
    SystemdBootTimestamps, SystemdJob, SystemdManagerInfo, SystemdRuntimeInfo, SystemdRuntimeUnit,
};
use anyhow::{Context, Result};
use std::collections::HashMap;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// `ListUnits` row, `a(ssssssouso)`: name, description, load, active and sub state,
/// following, unit path, job id, job type, job path.
type UnitRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

/// `ListJobs` row, `a(usssoo)`: id, unit, type, state, job path, unit path.
type JobRow = (
    u32,
    String,
    String,
    String,
    OwnedObjectPath,
    OwnedObjectPath,
);

pub fn collect_systemd_runtime() -> Option<SystemdRuntimeInfo> {
    collect_systemd_runtime_inner().ok()
}

fn collect_systemd_runtime_inner() -> Result<SystemdRuntimeInfo> {
    let conn = Connection::system().context("connect to system dbus")?;
    let proxy = manager_proxy(&conn)?;

    let manager = collect_manager_info(&proxy)?;
    let units = collect_list_units(&conn)?;

    let jobs_raw: Vec<JobRow> = proxy.call("ListJobs", &()).unwrap_or_default();
    let jobs = parse_jobs(jobs_raw);

    let failed_count = units
        .iter()
        .filter(|u| u.active_state == "failed" || u.sub_state == "failed")
        .count();

    let manager_state = if manager.system_state.is_empty() {
        if failed_count > 0 {
            "degraded".to_string()
        } else {
            "running".to_string()
        }
    } else {
        manager.system_state.clone()
    };

    Ok(SystemdRuntimeInfo {
        manager_state,
        failed_unit_count: failed_count,
        manager: Some(manager),
        units,
        jobs,
    })
}

pub fn get_unit_detail(name: &str) -> Option<SystemdRuntimeUnit> {
    let conn = Connection::system().ok()?;
    let mut unit = SystemdRuntimeUnit {
        name: name.to_string(),
        ..Default::default()
    };
    let path: OwnedObjectPath = manager_proxy(&conn).ok()?.call("GetUnit", &(name,)).ok()?;
    enrich_unit(&conn, path.as_str(), &mut unit);
    Some(unit)
}

pub fn get_unit_by_pid(pid: u32) -> Option<String> {
    let conn = Connection::system().ok()?;
    let proxy = manager_proxy(&conn).ok()?;
    proxy
        .call("GetUnitByPID", &(pid,))
        .ok()
        .and_then(|path: OwnedObjectPath| unit_name_from_path(&conn, path.as_str()))
}

fn collect_manager_info(proxy: &zbus::blocking::Proxy<'_>) -> Result<SystemdManagerInfo> {
    let system_state = get_prop_string(proxy, "SystemState");
    let n_failed_units = get_prop_u32(proxy, "NFailedUnits");
    let n_jobs = get_prop_u32(proxy, "NJobs");
    let architecture = get_prop_string(proxy, "Architecture");
    let virtualization = get_prop_string(proxy, "Virtualization");

    let boot_timestamps = SystemdBootTimestamps {
        firmware_us: get_timestamp_us(proxy, "FirmwareTimestamp"),
        loader_us: get_timestamp_us(proxy, "LoaderTimestamp"),
        kernel_us: get_timestamp_us(proxy, "KernelTimestamp"),
        initrd_us: get_timestamp_us(proxy, "InitRDTimestamp"),
        userspace_us: get_timestamp_us(proxy, "UserspaceTimestamp"),
        finish_us: get_timestamp_us(proxy, "FinishTimestamp"),
        security_start_us: get_timestamp_us(proxy, "SecurityStartTimestamp"),
        security_finish_us: get_timestamp_us(proxy, "SecurityFinishTimestamp"),
        units_load_start_us: get_timestamp_us(proxy, "UnitsLoadStartTimestamp"),
        units_load_finish_us: get_timestamp_us(proxy, "UnitsLoadFinishTimestamp"),
    };

    Ok(SystemdManagerInfo {
        system_state,
        n_failed_units,
        n_jobs,
        architecture,
        virtualization,
        boot_timestamps,
    })
}

fn collect_list_units(conn: &Connection) -> Result<Vec<SystemdRuntimeUnit>> {
    let proxy = manager_proxy(conn)?;
    let rows: Vec<UnitRow> = proxy.call("ListUnits", &())?;
    Ok(parse_unit_list(conn, rows))
}

#[allow(dead_code)]
fn list_units_by_patterns(conn: &Connection, patterns: &[&str]) -> Result<Vec<SystemdRuntimeUnit>> {
    let proxy = manager_proxy(conn)?;
    let patterns: Vec<&str> = patterns.to_vec();
    let rows: Vec<UnitRow> = proxy.call("ListUnitsByPatterns", &(Vec::<&str>::new(), patterns))?;
    Ok(parse_unit_list(conn, rows))
}

fn parse_unit_list(conn: &Connection, rows: Vec<UnitRow>) -> Vec<SystemdRuntimeUnit> {
    rows.into_iter()
        .map(
            |(name, description, load_state, active_state, sub_state, _, path, ..)| {
                let mut unit = SystemdRuntimeUnit {
                    name: name.clone(),
                    description,
                    load_state,
                    active_state,
                    sub_state,
                    ..Default::default()
                };
                if wants_detail(&unit) {
                    enrich_unit(conn, path.as_str(), &mut unit);
                }
                unit
            },
        )
        .collect()
}

/// Devices, mounts, slices and the like are most of a host's units and carry
/// nothing further we report, so they are only looked into when they failed.
fn wants_detail(unit: &SystemdRuntimeUnit) -> bool {
    let kind = unit.name.rsplit('.').next().unwrap_or("");
    matches!(kind, "service" | "socket" | "timer" | "path") || unit.active_state == "failed"
}

fn enrich_unit(conn: &Connection, unit_path: &str, unit: &mut SystemdRuntimeUnit) {
    {
        let Some(props) = all_properties(conn, unit_path, "org.freedesktop.systemd1.Unit") else {
            return;
        };

        if unit.active_state.is_empty() {
            unit.description = prop::<String>(&props, "Description").unwrap_or_default();
            unit.load_state = prop::<String>(&props, "LoadState").unwrap_or_default();
            unit.active_state = prop::<String>(&props, "ActiveState").unwrap_or_default();
            unit.sub_state = prop::<String>(&props, "SubState").unwrap_or_default();
        }

        unit.main_pid = prop::<u32>(&props, "MainPID").unwrap_or(0);
        unit.n_restarts = prop::<u32>(&props, "NRestarts").unwrap_or(0);
        unit.fragment_path = prop::<String>(&props, "FragmentPath").unwrap_or_default();
        unit.unit_file_state = prop::<String>(&props, "UnitFileState").unwrap_or_default();
        unit.exec_main_status = prop(&props, "ExecMainStatus");
        unit.cgroup_path = prop(&props, "ControlGroup");
        unit.following = prop(&props, "Following");
        unit.source_path = prop(&props, "SourcePath");
        unit.drop_in_paths = prop::<Vec<String>>(&props, "DropInPaths").unwrap_or_default();
        unit.need_daemon_reload = prop(&props, "NeedDaemonReload").unwrap_or(false);
        unit.can_start = prop(&props, "CanStart").unwrap_or(false);
        unit.can_stop = prop(&props, "CanStop").unwrap_or(false);
        unit.can_reload = prop(&props, "CanReload").unwrap_or(false);

        if let Some(ts) = prop::<u64>(&props, "ExecMainStartTimestamp") {
            if ts > 0 {
                unit.exec_main_start_timestamp = Some(format!("{ts}"));
            }
        }
        if let Some(ts) = prop::<u64>(&props, "ExecMainExitTimestamp") {
            if ts > 0 {
                unit.exec_main_exit_timestamp = Some(format!("{ts}"));
            }
        }
    }

    if unit.name.ends_with(".service") {
        enrich_service_unit(conn, unit_path, unit);
    }
}

fn enrich_service_unit(conn: &Connection, unit_path: &str, unit: &mut SystemdRuntimeUnit) {
    if let Some(props) = all_properties(conn, unit_path, "org.freedesktop.systemd1.Service") {
        unit.control_pid = Some(prop::<u32>(&props, "ControlPID").unwrap_or(0));
        unit.exec_main_code = prop(&props, "ExecMainCode");
        unit.restart = prop(&props, "Restart");
        unit.restart_usec = prop(&props, "RestartUSec");
        unit.timeout_start_usec = prop(&props, "TimeoutStartUSec");
        unit.timeout_stop_usec = prop(&props, "TimeoutStopUSec");
        unit.watchdog_usec = prop(&props, "WatchdogUSec");
        unit.oom_policy = prop(&props, "OOMPolicy");
        unit.result = prop(&props, "Result");
        unit.reload_result = prop(&props, "ReloadResult");
        unit.clean_result = prop(&props, "CleanResult");
    }
}

/// A proxy without a property cache: caching fetches every property and adds a
/// signal match per object, which over hundreds of units takes many seconds.
fn systemd_proxy<'a>(
    conn: &Connection,
    path: &'a str,
    interface: &'a str,
) -> Result<zbus::blocking::Proxy<'a>> {
    Ok(zbus::blocking::proxy::Builder::new(conn)
        .destination("org.freedesktop.systemd1")?
        .path(path)?
        .interface(interface)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()?)
}

fn manager_proxy(conn: &Connection) -> Result<zbus::blocking::Proxy<'_>> {
    systemd_proxy(
        conn,
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
}

/// All properties of one interface in a single call. Asking one at a time costs
/// thousands of round trips on a normal host.
fn all_properties(
    conn: &Connection,
    path: &str,
    interface: &str,
) -> Option<HashMap<String, OwnedValue>> {
    systemd_proxy(conn, path, "org.freedesktop.DBus.Properties")
        .ok()?
        .call("GetAll", &(interface,))
        .ok()
}

fn prop<T: TryFrom<OwnedValue>>(props: &HashMap<String, OwnedValue>, name: &str) -> Option<T> {
    T::try_from(props.get(name)?.try_clone().ok()?).ok()
}

fn get_prop_string(proxy: &zbus::blocking::Proxy<'_>, name: &str) -> String {
    proxy.get_property::<String>(name).unwrap_or_default()
}

fn get_prop_u32(proxy: &zbus::blocking::Proxy<'_>, name: &str) -> u32 {
    proxy.get_property::<u32>(name).unwrap_or(0)
}

fn get_timestamp_us(proxy: &zbus::blocking::Proxy<'_>, name: &str) -> Option<u64> {
    let raw: OwnedValue = proxy.get_property(name).ok()?;
    if let Ok(ts) = raw.downcast_ref::<u64>() {
        return Some(ts);
    }
    if let Ok(row) = raw.downcast_ref::<zbus::zvariant::Structure>() {
        let fields = row.fields();
        if fields.len() >= 2 {
            let secs = fields[0].downcast_ref::<u64>().unwrap_or(0);
            let usecs = fields[1].downcast_ref::<u64>().unwrap_or(0);
            return Some(secs * 1_000_000 + usecs);
        }
    }
    None
}

fn unit_name_from_path(conn: &Connection, path: &str) -> Option<String> {
    let unit_proxy = zbus::blocking::Proxy::new(
        conn,
        "org.freedesktop.systemd1",
        path,
        "org.freedesktop.systemd1.Unit",
    )
    .ok()?;
    let id = get_prop_string(&unit_proxy, "Id");
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

fn parse_jobs(rows: Vec<JobRow>) -> Vec<SystemdJob> {
    rows.into_iter()
        .map(|(id, unit, job_type, state, ..)| SystemdJob {
            id,
            unit,
            job_type,
            state,
        })
        .collect()
}

/// List units matching failed state.
pub fn list_failed_units(runtime: &SystemdRuntimeInfo) -> Vec<SystemdRuntimeUnit> {
    runtime
        .units
        .iter()
        .filter(|u| u.active_state == "failed" || u.sub_state == "failed")
        .cloned()
        .collect()
}

/// Restart a unit via D-Bus (privileged).
pub fn restart_unit(name: &str) -> Result<String> {
    let conn = Connection::system().context("connect to system dbus")?;
    let proxy = manager_proxy(&conn)?;
    let _job: u32 = proxy
        .call("RestartUnit", &(name, "replace"))
        .context("RestartUnit D-Bus call")?;
    Ok(format!("restarted {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a running systemd; does nothing elsewhere (containers, CI images).
    #[test]
    fn lists_units_and_reads_their_state_on_a_systemd_host() {
        if !std::path::Path::new("/run/systemd/system").exists() {
            return;
        }
        let Ok(conn) = Connection::system() else {
            return;
        };
        let units = collect_list_units(&conn).expect("ListUnits");
        assert!(units
            .iter()
            .any(|u| u.name.ends_with(".service") && u.active_state == "active"));

        let journald = get_unit_detail("systemd-journald.service").expect("unit detail");
        assert_eq!(journald.active_state, "active");
        assert_eq!(journald.sub_state, "running");
    }
}
