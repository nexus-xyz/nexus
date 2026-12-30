//! Undo for the changes agents make through app actions. Each change that has an undo leaves its steps here under a
//! token: the agent gets the token in its answer, and the person gets an Undo notice that names the agent's session
//! ([`Notice`]). Either may undo it once. Kept in memory only, for [`KEEP`]: a restart forgets them.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use nexus_protocol::requests::SessionAction;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Action, Owned, Runs, Step, action, args_object, run_store};
use crate::Workbench;
use crate::event::{AppActionNotice, AppActionTarget, NoticeKind, WbEvent};
use crate::linked::{OrchCode, OrchError};
use crate::turn_results::wire_time;

/// How long an undo stays: longer than the notice shows, so an agent can still undo after it.
pub const KEEP: Duration = Duration::from_secs(30 * 60);
/// The most undos kept: the oldest goes first.
pub(super) const MAX_KEPT: usize = 100;

/// What a window shows when an agent changed the app (`wb:app_action`): one line that names the session, and the
/// token its Undo sends back (`wb_app_action_undo`), when the change has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// The session whose agent acted.
    pub thread_id: String,
    /// The action's id, such as `session.archive`.
    pub action: String,
    /// "“Clean up” archived 2 sessions."
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
}

/// Proof that the undo executor runs a call, for a step it kept and has just taken out ([`super::Targets::undo_grant`]).
/// Its field is private and only this module makes one, so no other code, in this crate or another, can grant itself
/// an undo's rights.
pub struct UndoGrant(());

/// A grant for a test that runs an undo step as the executor does.
#[cfg(test)]
pub(super) fn test_grant() -> UndoGrant {
    UndoGrant(())
}

struct Kept {
    caller: String,
    /// The id of the action that made the change, and what it did.
    action: String,
    text: String,
    /// When, in epoch milliseconds. `at` counts the time that is left.
    made_at: i64,
    scope: String,
    steps: Vec<Step>,
    at: Instant,
}

/// The undos kept, by token.
#[derive(Default)]
pub(crate) struct Undos {
    kept: HashMap<String, Kept>,
}

impl Undos {
    fn keep(&mut self, token: String, kept: Kept) {
        let now = kept.at;
        self.kept.retain(|_, old| now.duration_since(old.at) < KEEP);
        while self.kept.len() >= MAX_KEPT {
            let Some(oldest) = self
                .kept
                .iter()
                .min_by_key(|(_, old)| old.at)
                .map(|(token, _)| token.clone())
            else {
                break;
            };
            self.kept.remove(&oldest);
        }
        self.kept.insert(token, kept);
    }
}

/// What an action did, as the person reads it after the session's name: "archived 2 sessions".
pub fn done_text(id: &str, result: &Value) -> String {
    let count = |key: &str| result[key].as_array().map_or(0, Vec::len);
    let some = |count: usize, what: &str| match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    };
    let on = |key: &str| result[key].as_bool().unwrap_or(true);
    match id {
        super::acp_setup::REVOKE_PROFILE => {
            format!(
                "revoked the custom ACP profile “{}”",
                result["name"].as_str().unwrap_or_default()
            )
        }
        "session.archive" => format!("archived {}", some(count("archived"), "session")),
        "session.restore" => format!("restored {}", some(count("restored"), "session")),
        "session.pin" if on("pinned") => format!("pinned {}", some(count("changed"), "session")),
        "session.pin" => format!("unpinned {}", some(count("changed"), "session")),
        "session.rename" => format!(
            "renamed a session to “{}”",
            result["title"].as_str().unwrap_or_default()
        ),
        "session.snooze" if result["until_ms"].as_i64().unwrap_or(0) == 0 => {
            format!("woke {}", some(count("changed"), "session"))
        }
        "session.snooze" => format!("snoozed {}", some(count("changed"), "session")),
        "project.pin" if on("pinned") => format!("pinned {}", some(count("changed"), "project")),
        "project.pin" => format!("unpinned {}", some(count("changed"), "project")),
        "project.archive" => format!("archived {}", some(count("archived"), "project")),
        "project.restore" => format!("restored {}", some(count("restored"), "project")),
        "project.fold" if on("folded") => format!("folded {}", some(count("changed"), "project")),
        "project.fold" => format!("unfolded {}", some(count("changed"), "project")),
        "project.create" => format!("created the project “{}”", result["name"].as_str().unwrap_or_default()),
        "project.link_folder" => "put a folder in a Gateway project".to_string(),
        "project.unlink_folder" => "took a folder out of its Gateway project".to_string(),
        "side_pane.toggle" if result["open"].as_bool().unwrap_or(false) => "showed the side pane".to_string(),
        "side_pane.toggle" => "hid the side pane".to_string(),
        "session.open" => "opened a session".to_string(),
        "settings.open" => "opened Settings".to_string(),
        "session.delete" => format!("deleted “{}”", result["title"].as_str().unwrap_or_default()),
        "schedule.open" => "opened Settings › Schedules".to_string(),
        "schedule.pause" => format!("turned off {}", some(count("changed"), "schedule")),
        "schedule.delete" | "schedule.delete_person" => format!(
            "deleted the schedule “{}”",
            result["title"].as_str().unwrap_or_default()
        ),
        "schedule.restore" => format!(
            "brought back the schedule “{}”, turned off",
            result["title"].as_str().unwrap_or_default()
        ),
        "setting.set" => {
            let value = match &result["value"] {
                Value::String(value) => value.clone(),
                value => value.to_string(),
            };
            format!("set {} to {value}", result["key"].as_str().unwrap_or("a setting"))
        }
        "interface.propose" if result["shown"] == true => "proposed an interface change".to_string(),
        "interface.propose" => "proposed an interface change the window did not show".to_string(),
        UNDO => "undid an earlier change".to_string(),
        id => format!("ran {id}"),
    }
}

/// The ids of what an action's `result` says it touched, in its order.
fn touched(result: &Value) -> Vec<&str> {
    ["archived", "restored", "changed"]
        .iter()
        .filter_map(|key| result[*key].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .chain(result["deleted"].as_str())
        .collect()
}

/// The text of the row an app action leaves in the transcript of the session that ran it: "App action
/// session.archive: archived 2 sessions (a, b)." The agent reads it, so the ids name what it touched, since titles
/// change. The person's row is drawn from the row's kind instead ([`Workbench::action_row`]).
pub fn audit_text(id: &str, result: &Value) -> String {
    let touched = touched(result);
    let what = done_text(id, result);
    match touched.is_empty() {
        true => format!("App action {id}: {what}."),
        false => format!("App action {id}: {what} ({}).", touched.join(", ")),
    }
}

/// The undo action's id.
pub const UNDO: &str = "app.undo";

fn gone() -> OrchError {
    OrchError::new(
        OrchCode::BadInput,
        "That undo is gone: it was used, it expired, or Nexus restarted.",
    )
}

impl Workbench {
    fn app_undos(&self) -> std::sync::MutexGuard<'_, Undos> {
        self.inner.app_undos.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Shows the person what session `caller` (titled `title`) did with `action`, with Undo when `undo` is given, and
    /// records it in that session's transcript: the notice goes, the record stays. `undoes` is the token of the change
    /// an `app.undo` took back.
    pub(crate) fn tell_app_action(
        &self,
        caller: &str,
        title: &str,
        action: &Action,
        result: &Value,
        undo: Option<String>,
        undoes: Option<&str>,
    ) {
        let row = self.action_row(action.id, result, undo.clone(), undoes);
        if let Err(error) = self.append(caller, row) {
            eprintln!("nexus-workbench: {caller}: {error}");
        }
        self.inner.host.emit(crate::Emit::AppAction(Notice {
            thread_id: caller.into(),
            action: action.id.into(),
            text: format!("“{title}” {}.", done_text(action.id, result)),
            undo,
        }));
    }

    /// The transcript row of what `action` did: its text for the agent ([`audit_text`]), its kind for the person's row,
    /// with the titles of the sessions it touched as they are now.
    fn action_row(&self, action: &str, result: &Value, undo: Option<String>, undoes: Option<&str>) -> WbEvent {
        let ids = touched(result);
        let named = (ids.len() == 1).then(|| result["title"].as_str()).flatten();
        let targets = ids
            .iter()
            .map(|id| AppActionTarget {
                id: (*id).to_string(),
                title: match named {
                    Some(title) => title.to_string(),
                    None if action.starts_with("session.") => {
                        self.record(id).map(|record| record.summary.title).unwrap_or_default()
                    }
                    None => String::new(),
                },
            })
            .collect();
        NoticeKind::AppAction(AppActionNotice {
            action: action.to_string(),
            done: done_text(action, result),
            targets,
            undo,
            undoes: undoes.map(str::to_string),
            at_ms: crate::now_ms(),
        })
        .notice(audit_text(action, result))
    }

    /// Keeps `steps`, which undo what session `caller` did with `action` and its `result`, and answers their token.
    pub(crate) fn keep_app_undo(&self, caller: &str, action: &str, result: &Value, steps: Vec<Step>) -> String {
        let token = format!("u_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        self.app_undos().keep(
            token.clone(),
            Kept {
                caller: caller.into(),
                action: action.into(),
                text: done_text(action, result),
                made_at: crate::now_ms(),
                scope: self.config().scope,
                steps,
                at: Instant::now(),
            },
        );
        token
    }

    /// What session `caller`'s agent changed that can still be undone, the oldest first.
    pub(crate) fn undoable_actions(&self, caller: &str) -> Vec<SessionAction> {
        let undos = self.app_undos();
        let kept = undos
            .kept
            .iter()
            .filter(|(_, kept)| kept.caller == caller && kept.at.elapsed() < KEEP && self.in_org(&kept.scope));
        let mut kept: Vec<_> = kept.collect();
        kept.sort_by_key(|(_, kept)| kept.at);
        let keep = i64::try_from(KEEP.as_millis()).unwrap_or(i64::MAX);
        kept.into_iter()
            .map(|(token, kept)| SessionAction {
                run: token.clone(),
                action: kept.action.clone(),
                text: kept.text.clone(),
                at: wire_time(kept.made_at),
                until: wire_time(kept.made_at.saturating_add(keep)),
            })
            .collect()
    }

    /// The person's undo of the change `token` names, which the agent of session `caller` made.
    pub fn undo_session_action(&self, caller: &str, token: &str) -> Result<Value, OrchError> {
        if !self
            .app_undos()
            .kept
            .get(token)
            .is_some_and(|kept| kept.caller == caller)
        {
            return Err(gone());
        }
        self.undo_app_action(token, None)
    }

    /// Undoes the change `token` names, once: for the session that made it (`caller`), or for the person (None). Each
    /// step runs as an action of its own, so a session the person no longer owns is refused. An undo that found no
    /// window can be tried again.
    pub fn undo_app_action(&self, token: &str, caller: Option<&str>) -> Result<Value, OrchError> {
        let targets = Owned::for_undo(self, UndoGrant(()));
        let kept = {
            let mut undos = self.app_undos();
            let kept = undos
                .kept
                .get(token)
                .filter(|kept| {
                    kept.at.elapsed() < KEEP
                        && self.in_org(&kept.scope)
                        && caller.is_none_or(|caller| caller == kept.caller)
                })
                .ok_or_else(gone)?;
            if let Some(caller) = caller {
                let record = self.record(caller)?;
                for step in &kept.steps {
                    targets.check_sandbox(&record, step.id, &step.args)?;
                }
            }
            undos.kept.remove(token).ok_or_else(gone)?
        };
        self.emit_summary(&kept.caller);
        let mut undone = Vec::with_capacity(kept.steps.len());
        for step in &kept.steps {
            let action = action(step.id).ok_or_else(gone)?;
            // A window step goes back to the window that shows the session that made the change.
            let ran = match action.runs {
                Runs::Window(run) => args_object(&step.args)
                    .and_then(|args| super::window::run_window(self, &targets, &kept.caller, run, &args)),
                _ => run_store(self, &targets, action, &step.args),
            };
            let outcome = match ran {
                Ok(outcome) => outcome,
                Err(error) => {
                    // No window took the first step, so nothing was undone: the undo stays, for the time it has left.
                    if undone.is_empty() && error.code == OrchCode::UiUnavailable {
                        let caller = kept.caller.clone();
                        self.app_undos().kept.insert(token.to_string(), kept);
                        self.emit_summary(&caller);
                    }
                    return Err(error);
                }
            };
            undone.push(json!({"id": step.id, "result": outcome.result}));
        }
        Ok(json!({ "undone": undone }))
    }
}
