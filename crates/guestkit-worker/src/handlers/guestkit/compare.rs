// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Guestkit compare handler: diff the boot readiness of two disks.
//!
//! Reading a disk needs NBD/loop access, which only the worker has. Compare used to run inside
//! zyvor-api, which is not privileged in the shipped compose file and Helm chart, so it failed
//! with "Permission denied" for everyone. It is a worker job like the other disk operations.

use async_trait::async_trait;
use guestkit_job_spec::Payload;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::error::{WorkerError, WorkerResult};
use crate::handler::{HandlerContext, HandlerResult, OperationHandler};

#[derive(Debug, Clone, Deserialize, Serialize)]
struct ComparePayload {
    /// The "before" disk.
    image: ImageSpec,
    /// The "after" disk.
    after: ImageSpec,
    #[serde(default)]
    before_id: Option<String>,
    #[serde(default)]
    after_id: Option<String>,
    #[serde(default = "default_target")]
    target: String,
}

fn default_target() -> String {
    "kubevirt".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct ImageSpec {
    path: String,
}

pub struct CompareHandler;

struct Summary {
    score: f64,
    blockers: usize,
    warnings: usize,
}

/// Boot score, blockers and OS of one disk.
fn summarize(path: &PathBuf, target: &str) -> Result<(Summary, serde_json::Value), String> {
    let data = guestkit::assurance::collect_assurance_data(path, guestkit::assurance::boot_target_from_str(target), false)
        .map_err(|e| e.to_string())?;
    let doctor = guestkit::assurance::run_doctor(path, target, false, false).map_err(|e| e.to_string())?;
    let os = serde_json::to_value(&data.0.os).map_err(|e| e.to_string())?;
    Ok((
        Summary {
            score: doctor.bootability.score,
            blockers: doctor.bootability.blockers.len(),
            warnings: doctor.bootability.warnings.len(),
        },
        os,
    ))
}

#[async_trait]
impl OperationHandler for CompareHandler {
    fn name(&self) -> &str {
        "guestkit-compare"
    }

    fn operations(&self) -> Vec<String> {
        vec![guestkit_job_spec::operations::GUESTKIT_COMPARE.to_string()]
    }

    async fn validate(&self, payload: &Payload) -> WorkerResult<()> {
        let p: ComparePayload = serde_json::from_value(payload.data.clone())
            .map_err(|e| WorkerError::ExecutionError(e.to_string()))?;
        if p.image.path.is_empty() || p.after.path.is_empty() {
            return Err(WorkerError::ExecutionError("image.path and after.path are required".into()));
        }
        Ok(())
    }

    async fn execute(&self, context: HandlerContext, payload: Payload) -> WorkerResult<HandlerResult> {
        let p: ComparePayload = serde_json::from_value(payload.data)
            .map_err(|e| WorkerError::ExecutionError(e.to_string()))?;

        context.report_progress("before", Some(10), "Reading the first disk").await?;
        let (before_path, after_path, target) = (PathBuf::from(&p.image.path), PathBuf::from(&p.after.path), p.target.clone());

        let t = target.clone();
        let before = tokio::task::spawn_blocking(move || summarize(&before_path, &t))
            .await
            .map_err(|e| WorkerError::ExecutionError(format!("Task join error: {e}")))?
            .map_err(WorkerError::ExecutionError)?;

        context.report_progress("after", Some(55), "Reading the second disk").await?;
        let after = tokio::task::spawn_blocking(move || summarize(&after_path, &target))
            .await
            .map_err(|e| WorkerError::ExecutionError(format!("Task join error: {e}")))?
            .map_err(WorkerError::ExecutionError)?;

        context.report_progress("complete", Some(100), "Done").await?;

        let diff = serde_json::json!({
            "boot_score_delta": after.0.score - before.0.score,
            "before_boot_score": before.0.score,
            "after_boot_score": after.0.score,
            "before_os": before.1,
            "after_os": after.1,
            "before_blockers": before.0.blockers,
            "after_blockers": after.0.blockers,
            "new_warnings": after.0.warnings.saturating_sub(before.0.warnings),
        });
        Ok(HandlerResult::new().with_data(serde_json::json!({
            "before": p.before_id,
            "after": p.after_id,
            "diff": diff,
        })))
    }
}
