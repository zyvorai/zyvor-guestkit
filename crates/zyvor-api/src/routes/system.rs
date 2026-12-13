// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::error::ApiResult;
use crate::jobs::hydrate_job_record;
use crate::models::{ApiResponse, JobRecord};
use crate::routes::kubevirt::{cdi_dv_resource, list_dynamic_all, vm_resource};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct SystemStatus {
    pub agent: String,
    pub cluster: String,
    pub storage: String,
    pub kubevirt: String,
    pub cdi: String,
    pub last_scan: Option<String>,
    pub disk_count: i64,
    pub cluster_vm_count: Option<i64>,
    pub worker: String,
    pub guest_agent_mtls: bool,
    pub packetwolf_correlation: bool,
    pub packetwolf_fleet: bool,
}

pub async fn get_system_status(
    State(state): State<AppState>,
) -> ApiResult<Json<ApiResponse<SystemStatus>>> {
    let storage = state.config.storage_path.display().to_string();
    let cluster = if state.kube.is_some() {
        "ready"
    } else {
        "unknown"
    }
    .to_string();

    let kubevirt = probe_kubevirt(&state).await;
    let cdi = probe_cdi(&state).await;
    let last_scan = last_inspect_timestamp(&state).await;
    let disk_count = disk_count(&state).await.unwrap_or(0);
    let cluster_vm_count = cluster_vm_count(&state).await;
    let worker = worker_status(&state).await;

    Ok(Json(ApiResponse::ok(SystemStatus {
        agent: "online".into(),
        cluster,
        storage,
        kubevirt,
        cdi,
        last_scan,
        disk_count,
        cluster_vm_count,
        worker,
        guest_agent_mtls: state.config.agent_mtls_bind_addr.is_some(),
        packetwolf_correlation: state
            .config
            .packetwolf_correlation_url
            .as_ref()
            .is_some_and(|u| !u.trim().is_empty()),
        packetwolf_fleet: state
            .config
            .packetwolf_fleet_correlate_url
            .as_ref()
            .is_some_and(|u| !u.trim().is_empty())
            || state
                .config
                .packetwolf_correlation_url
                .as_ref()
                .is_some_and(|u| !u.trim().is_empty()),
    })))
}

async fn probe_kubevirt(state: &AppState) -> String {
    let Some(client) = state.kube.as_ref() else {
        return "unknown".into();
    };
    match list_dynamic_all(client, &vm_resource()).await {
        Ok(items) if !items.is_empty() => "healthy".into(),
        Ok(_) => "ready".into(),
        Err(_) => "degraded".into(),
    }
}

async fn probe_cdi(state: &AppState) -> String {
    let Some(client) = state.kube.as_ref() else {
        return "unknown".into();
    };
    match list_dynamic_all(client, &cdi_dv_resource()).await {
        Ok(_) => "ready".into(),
        Err(_) => "unknown".into(),
    }
}

async fn last_inspect_timestamp(state: &AppState) -> Option<String> {
    let rows = sqlx::query_as::<_, JobRecord>(
        "SELECT id, vm_id, operation, status, worker_id, submitted_at, completed_at
         FROM jobs
         WHERE operation IN ('guestkit.inspect', 'guestkit.doctor')
         ORDER BY COALESCE(completed_at, submitted_at) DESC
         LIMIT 20",
    )
    .fetch_all(&state.pool)
    .await
    .ok()?;

    let mut latest: Option<DateTime<Utc>> = None;
    for mut row in rows {
        hydrate_job_record(state, &mut row, true).await;
        if !matches!(row.status.as_str(), "completed" | "failed" | "running") {
            continue;
        }
        let ts = row.completed_at.unwrap_or(row.submitted_at);
        if latest.map(|l| ts > l).unwrap_or(true) {
            latest = Some(ts);
        }
    }

    latest.map(|ts| ts.to_rfc3339())
}

async fn disk_count(state: &AppState) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM vm_images
         WHERE size_bytes > 0
         AND lower(name) NOT LIKE '%(cluster doctor)%'
         AND lower(name) NOT LIKE '%(cluster inspect)%'
         AND lower(name) NOT LIKE '%cluster-shadow%'",
    )
    .fetch_one(&state.pool)
    .await
    .ok()
}

/// KubeVirt VMs plus Kairon machines. `None` (shown as unknown) only when neither can be listed.
async fn cluster_vm_count(state: &AppState) -> Option<i64> {
    let client = state.kube.as_ref()?;
    let kubevirt = list_dynamic_all(client, &vm_resource()).await.ok().map(|v| v.len() as i64);
    let kairon = crate::routes::kubevirt::list_kairon_machines(client).await.len() as i64;
    match kubevirt {
        Some(n) => Some(n + kairon),
        None if kairon > 0 => Some(kairon),
        None => None,
    }
}

/// A worker that polls the job stream shows up as a consumer in the `guestkit-workers` group with a small `idle`
/// time (the polling loop blocks for about 2s at a time). Consumers are never removed, so an old one only means
/// a worker used to run: treat it as online only if it was active recently.
const WORKER_ACTIVE_WITHIN_MS: i64 = 30_000;

fn value_text(v: &redis::Value) -> Option<String> {
    match v {
        redis::Value::BulkString(b) => String::from_utf8(b.clone()).ok(),
        redis::Value::SimpleString(s) => Some(s.clone()),
        _ => None,
    }
}

/// Smallest `idle` (ms) across the consumers in an `XINFO CONSUMERS` reply, or `None` when there are none.
fn min_consumer_idle_ms(reply: &redis::Value) -> Option<i64> {
    let redis::Value::Array(consumers) = reply else {
        return None;
    };
    consumers
        .iter()
        .filter_map(|c| {
            // RESP2 sends a flat [key, value, key, value, ...] array; RESP3 sends a map.
            let pairs: Vec<(&redis::Value, &redis::Value)> = match c {
                redis::Value::Array(items) => items.chunks(2).filter(|p| p.len() == 2).map(|p| (&p[0], &p[1])).collect(),
                redis::Value::Map(m) => m.iter().map(|(k, v)| (k, v)).collect(),
                _ => return None,
            };
            pairs.into_iter().find_map(|(k, v)| match (value_text(k).as_deref(), v) {
                (Some("idle"), redis::Value::Int(n)) => Some(*n),
                _ => None,
            })
        })
        .min()
}

fn worker_state(idle_ms: Option<i64>) -> &'static str {
    match idle_ms {
        Some(ms) if ms <= WORKER_ACTIVE_WITHIN_MS => "online",
        _ => "offline",
    }
}

async fn worker_status(state: &AppState) -> String {
    let mut redis = state.redis.clone();
    let pong: Result<String, _> = redis::cmd("PING").query_async(&mut redis).await;
    if pong.is_err() {
        return "unknown".into();
    }
    // No stream or group yet means no worker has ever connected, which is the same as offline.
    let reply: Result<redis::Value, _> = redis::cmd("XINFO")
        .arg("CONSUMERS")
        .arg(crate::jobs::JOBS_STREAM)
        .arg("guestkit-workers")
        .query_async(&mut redis)
        .await;
    worker_state(reply.ok().as_ref().and_then(min_consumer_idle_ms)).into()
}

#[cfg(test)]
mod worker_tests {
    use super::*;
    use redis::Value::{Array, BulkString, Int};

    fn consumer(name: &str, idle: i64) -> redis::Value {
        let b = |s: &str| BulkString(s.as_bytes().to_vec());
        Array(vec![b("name"), b(name), b("pending"), Int(0), b("idle"), Int(idle)])
    }

    #[test]
    fn recent_consumer_is_online() {
        let reply = Array(vec![consumer("old", 3_600_000), consumer("live", 1_500)]);
        assert_eq!(min_consumer_idle_ms(&reply), Some(1_500));
        assert_eq!(worker_state(min_consumer_idle_ms(&reply)), "online");
    }

    #[test]
    fn stale_or_missing_consumers_are_offline() {
        assert_eq!(worker_state(min_consumer_idle_ms(&Array(vec![consumer("old", 3_600_000)]))), "offline");
        assert_eq!(worker_state(min_consumer_idle_ms(&Array(vec![]))), "offline");
        assert_eq!(worker_state(None), "offline");
    }
}
