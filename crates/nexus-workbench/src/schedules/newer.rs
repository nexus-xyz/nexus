//! Schedules a newer Nexus wrote. A newer build may add a [`When`] kind or change a field's shape, and this build then
//! cannot read the row. The person must still see it, turn it off and delete it, so the row is listed with what this
//! build can pick out of its JSON and [`Schedule::newer`] set. It is never run, edited or saved whole: turning it off
//! patches its stored JSON ([`crate::store::Store::pause_schedule`]), so the newer build finds every field it wrote.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::{DEFAULT_RUNS_PER_DAY, Overlap, Schedule, When};
use crate::event::{PermissionMode, SessionAgent, Via};

/// The title of a schedule whose JSON names none.
pub const UNTITLED: &str = "Untitled schedule";

/// The stored row `body` of schedule `id` on `project_id` (the row's own columns): read whole, or picked apart.
pub fn read(id: &str, project_id: &str, body: &str) -> Schedule {
    serde_json::from_str(body).unwrap_or_else(|_| picked(id, project_id, body))
}

/// What this build can pick out of a row it cannot read: the fields that still parse. It runs only when started, so
/// nothing here ever starts it ([`Schedule::newer`]).
fn picked(id: &str, project_id: &str, body: &str) -> Schedule {
    let raw = match serde_json::from_str(body) {
        Ok(Value::Object(raw)) => raw,
        _ => Map::new(),
    };
    Schedule {
        id: id.to_string(),
        project_id: project_id.to_string(),
        title: field::<String>(&raw, "title")
            .map(|title| title.trim().to_string())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| UNTITLED.to_string()),
        prompt: field(&raw, "prompt").unwrap_or_default(),
        agent: field(&raw, "agent").unwrap_or(SessionAgent::Claude),
        model: field(&raw, "model"),
        permission_mode: field(&raw, "permissionMode").unwrap_or(PermissionMode::Default),
        effort: field(&raw, "effort"),
        via: field(&raw, "via").unwrap_or(Via::Nexus),
        worktree: field(&raw, "worktree").unwrap_or(true),
        repo: field(&raw, "repo"),
        when: When::Manual,
        enabled: field(&raw, "enabled").unwrap_or(false),
        max_runs_per_day: field(&raw, "maxRunsPerDay").unwrap_or(DEFAULT_RUNS_PER_DAY),
        catch_up: field(&raw, "catchUp").unwrap_or(true),
        created_at: field(&raw, "createdAt").unwrap_or(0),
        created_by: field(&raw, "createdBy"),
        anchor: field(&raw, "anchor").unwrap_or(0),
        next_run_at: None,
        day: 0,
        runs_on_day: 0,
        runs: field(&raw, "runs").unwrap_or_default(),
        webhook: false,
        moved: field(&raw, "moved"),
        turned_on: field(&raw, "turnedOn"),
        kept_by: field(&raw, "keptBy"),
        overlap: field(&raw, "overlap").unwrap_or_else(Overlap::saved_before),
        timeout_minutes: field(&raw, "timeoutMinutes"),
        // Never run here: no held run, no active run to settle, nothing to notify of.
        queued: None,
        active: Vec::new(),
        alerted_at: None,
        newer: true,
        extra: Map::new(),
    }
}

/// Field `key` of `raw`, when it is there and this build reads its shape.
fn field<T: DeserializeOwned>(raw: &Map<String, Value>, key: &str) -> Option<T> {
    raw.get(key)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
}
