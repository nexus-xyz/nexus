//! Background work that a dead host lost: the sub-agents and commands an agent left running after its turn. They live
//! in the agent's process, and the run's end says that they stopped with it. A host that is killed, or a computer that
//! loses power, writes no such end, and the session was idle, so nothing else says it was cut. Without that row every
//! reader of the log shows the work as running for good.

use std::collections::HashSet;

use crate::event::{NoticeKind, TaskStatus, TurnStatus, WbEvent};
use crate::store::sql;
use crate::{BACKGROUND_ENDED, Result, Workbench, now_ms};

/// How many of a session's last rows a start looks at.
const TAIL: i64 = 1000;
/// Only a session changed since then is looked at.
const NEWS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The rows of those that say what runs, and what ended it. The text of the kind comes first in each body.
const ROWS: &str = "select body from events where thread_id = ?1
    and seq > (select coalesce(max(seq), 0) from events where thread_id = ?1) - ?2 and at >= ?3
    and (body like '{\"kind\":\"task\"%' or body like '{\"kind\":\"backgroundTasks\"%'
        or body like '{\"kind\":\"session\"%' or body like '{\"kind\":\"error\"%'
        or body like '{\"kind\":\"notice\"%' or body like '{\"kind\":\"turnEnd\"%')
    order by seq";

/// Whether something of the agent still ran in the background after `events`, as the log has it.
fn runs(events: &[WbEvent]) -> bool {
    let mut running: HashSet<&str> = HashSet::new();
    let mut listed: HashSet<&str> = HashSet::new();
    for event in events {
        match event {
            WbEvent::Task {
                task_id,
                status: TaskStatus::Running,
                ..
            } => {
                running.insert(task_id);
            }
            WbEvent::Task { task_id, .. } => {
                running.remove(task_id.as_str());
            }
            // The agent's full list: a task that is not on it has ended.
            WbEvent::BackgroundTasks { tasks } => {
                listed = tasks.iter().map(|task| task.task_id.as_str()).collect();
                running.clone_from(&listed);
            }
            // A turn cut short ends what it ran in the foreground, which no row says.
            WbEvent::TurnEnd { status, .. } if *status != TurnStatus::Completed => {
                running.retain(|task| listed.contains(task));
            }
            // The process ended, or a new one started: what ran in the old one is gone.
            WbEvent::Session { .. } | WbEvent::Error { .. } => running.clear(),
            WbEvent::Notice { .. } if event.notice_kind().is_some_and(|kind| kind.process_ended()) => running.clear(),
            _ => {}
        }
    }
    !running.is_empty()
}

/// Says in each session's log that what its agent left running stopped, when the host died under it. For a start of
/// Nexus, before any agent runs. It says so once: the row it writes is such an end.
pub(crate) fn report(wb: &Workbench) -> Result<()> {
    let since = now_ms() - NEWS;
    let left = wb.reader().with_db(|db| {
        let mut sessions = db
            .prepare("select id, created_at from known_threads where updated_at >= ?1")
            .map_err(sql)?;
        let sessions = sessions
            .query_map([since], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql)?;
        let mut rows = db.prepare(ROWS).map_err(sql)?;
        let mut left = Vec::new();
        for (id, created_at) in sessions {
            // A fork's log starts with its source's rows, which are older than the fork: that work is not the fork's.
            let bodies = rows
                .query_map(rusqlite::params![id, TAIL, created_at], |row| row.get::<_, String>(0))
                .map_err(sql)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(sql)?;
            let events: Vec<WbEvent> = bodies
                .iter()
                .filter_map(|body| serde_json::from_str(body).ok())
                .collect();
            if runs(&events) {
                left.push(id);
            }
        }
        Ok(left)
    })?;
    for id in left {
        wb.append(&id, NoticeKind::BackgroundEnded.notice(BACKGROUND_ENDED))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn left(events: &[Value]) -> bool {
        let read = |event: &Value| serde_json::from_value(event.clone()).expect("an event");
        runs(&events.iter().map(read).collect::<Vec<WbEvent>>())
    }

    fn task(id: &str, status: &str) -> Value {
        json!({"kind": "task", "taskId": id, "toolUseId": null, "taskType": "local_agent", "agentType": null,
               "status": status, "description": "", "toolCount": null, "totalTokens": null, "durationMs": null})
    }

    fn list(ids: &[&str]) -> Value {
        let task = |id: &&str| json!({"taskId": id, "taskType": "local_agent", "description": ""});
        json!({"kind": "backgroundTasks", "tasks": ids.iter().map(task).collect::<Vec<_>>()})
    }

    fn end(status: &str) -> Value {
        json!({"kind": "turnEnd", "turnId": "turn", "status": status, "costUsd": null, "durationMs": 1, "error": null})
    }

    fn notice(kind: Option<NoticeKind>) -> Value {
        let event = match kind {
            Some(kind) => kind.notice("words"),
            None => WbEvent::notice("words"),
        };
        serde_json::to_value(event).expect("a row")
    }

    #[test]
    fn a_task_runs_until_a_row_ends_it() {
        assert!(!left(&[end("completed")]));
        assert!(left(&[task("a", "running"), end("completed")]));
        assert!(left(&[task("a", "running"), end("completed"), notice(None)]));
        for status in ["completed", "failed", "stopped"] {
            assert!(!left(&[task("a", "running"), task("a", status)]), "{status}");
        }
        assert!(left(&[
            task("a", "running"),
            task("b", "running"),
            task("a", "stopped")
        ]));
        assert!(
            !left(&[task("a", "running"), list(&["a"]), list(&[])]),
            "off the agent's list"
        );
    }

    #[test]
    fn a_process_that_ended_took_its_tasks_with_it() {
        let error = json!({"kind": "error", "text": "It stopped.", "detail": null});
        for ended in [error, notice(Some(NoticeKind::BackgroundEnded))] {
            assert!(!left(&[task("a", "running"), ended.clone()]), "{ended}");
        }
    }

    #[test]
    fn a_cut_turn_ends_only_what_ran_in_the_foreground() {
        assert!(!left(&[task("a", "running"), end("interrupted")]));
        assert!(left(&[task("a", "running"), list(&["a"]), end("interrupted")]));
    }
}
