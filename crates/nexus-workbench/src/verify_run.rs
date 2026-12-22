//! Runs the checks that [`crate::verify`] decides on. Part 2 of #2010: only the `verify_sessions` tool calls it.
//!
//! The person picks the check from the project's commands ([`crate::scripts`]), never from the repository. The check
//! runs in the shared terminal, in the attempt's worktree, one at a time per project. A check closes its terminal when
//! it ends. `NEXUS_VERIFY_FAN_OUT` ([`enabled_by_env`]), off by default, gates [`Workbench::check_attempt`] only.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::json;

use crate::event::ThreadSummary;
use crate::verify::{Attempt, CHECK_LIMIT, CheckId, Effect, Event, Machine, Outcome, Reason};
use crate::{Result, Workbench, now_ms};

pub(crate) const REFUSED: &str = "Verified fan-out is off. Set NEXUS_VERIFY_FAN_OUT=1.";

/// Whether the person turned verified fan-out on: `NEXUS_VERIFY_FAN_OUT` is `on`, `1` or `true`.
pub fn enabled_by_env() -> bool {
    std::env::var("NEXUS_VERIFY_FAN_OUT")
        .is_ok_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true"))
}

/// The fan-out an attempt belongs to. The compare card groups a fan-out by the turn that started it, and a parent can
/// start more than one. None: the session is not a subsession.
pub(crate) fn fan_out_group(summary: &ThreadSummary) -> Option<String> {
    let parent = summary.parent_thread_id.clone()?;
    Some(summary.group_id.clone().unwrap_or(parent))
}

/// One project's machine, and what the runner needs to carry out its effects.
struct Project {
    machine: Machine,
    /// The command each attempt's check runs, as the person chose it.
    commands: HashMap<String, String>,
    /// The attempt and terminal of each running check.
    terminals: HashMap<CheckId, (String, String)>,
}

/// An attempt as [`Workbench::check_view`] reads it.
pub(crate) struct CheckView {
    pub attempt: Option<Attempt>,
    /// A check of the attempt waits or runs.
    pub pending: bool,
    /// The attempt's check runs now. `pending` without `running`: it waits for its turn.
    pub running: bool,
    /// Why "Keep this one" asks first. None: the attempt has a fresh pass. An attempt no check has seen asks too.
    pub reason: Option<Reason>,
    pub head: Option<String>,
}

#[derive(Default)]
pub(crate) struct Checks {
    projects: HashMap<String, Project>,
    limit: Option<Duration>,
}

impl Workbench {
    /// Queues a check of the attempt `thread`, running the project's command `script_id`. Refused when the flag is off.
    pub async fn check_attempt(&self, thread: &str, script_id: &str) -> Result<()> {
        if !enabled_by_env() {
            return Err(REFUSED.into());
        }
        self.run_check(thread, script_id).await
    }

    /// [`Workbench::check_attempt`] without the flag, for hosts that decide for themselves. Only `check_attempt` reads
    /// the flag: this method, `stop_check`, `check_state` and `set_check_limit` do not. A test outside the crate calls
    /// this one, so it is `pub`.
    pub async fn run_check(&self, thread: &str, script_id: &str) -> Result<()> {
        let summary = self.record(thread)?.summary;
        let group = fan_out_group(&summary).ok_or("Only an attempt of a fan-out has checks.")?;
        let command = self
            .project_scripts(&summary.project_id)?
            .into_iter()
            .find(|script| script.id == script_id)
            .ok_or("That project has no command with that id.")?
            .command;
        let head = self.attempt_head(thread)?;
        let project = summary.project_id;
        let attempt = thread.to_string();
        // One step under the lock: no check can start before its command is kept.
        let effects = self.with_project(&project, |p| {
            if p.machine.keep_reason(thread) == Some(Reason::Checking) {
                return Err("That attempt already has a check waiting or running.".to_string());
            }
            p.commands.insert(attempt.clone(), command);
            let (now, head) = (now_ms(), head.clone());
            let events = [
                Event::Track {
                    attempt: attempt.clone(),
                    group,
                    head: head.clone(),
                },
                Event::HeadMoved {
                    attempt: attempt.clone(),
                    head,
                },
                Event::Request {
                    attempt: attempt.clone(),
                },
            ];
            Ok(events
                .into_iter()
                .flat_map(|event| p.machine.apply(now, event))
                .collect::<Vec<_>>())
        })?;
        self.carry_out(&project, effects).await;
        Ok(())
    }

    /// Stops the check of attempt `thread`, whether it waits or runs.
    pub async fn stop_check(&self, thread: &str) -> Result<()> {
        let project = self.record(thread)?.summary.project_id;
        let attempt = thread.to_string();
        self.drive(&project, Event::StopCheck { attempt }).await;
        Ok(())
    }

    /// The attempt as the machine has it, with its head read from git now, so a verdict on an older commit is stale.
    pub async fn check_state(&self, thread: &str) -> Result<Option<Attempt>> {
        let project = self.record(thread)?.summary.project_id;
        let head = self.attempt_head(thread)?;
        let attempt = thread.to_string();
        self.drive(&project, Event::HeadMoved { attempt, head }).await;
        Ok(self.with_project(&project, |p| p.machine.attempt(thread).cloned()))
    }

    /// What the machine knows of attempt `thread`, read in one step under the lock: the attempt (None until a check was
    /// asked for), whether a check waits or runs, and the head read from git now. An attempt with no commit yet has no
    /// head, and that is not an error. Git runs off the async threads.
    pub(crate) async fn check_view(&self, thread: &str) -> Result<CheckView> {
        let project = self.record(thread)?.summary.project_id;
        let (workbench, id) = (self.clone(), thread.to_string());
        let head = nexus_task::spawn_blocking(move || workbench.attempt_head(&id).ok())
            .await
            .map_err(|error| error.to_string())?;
        if let Some(head) = head.clone() {
            self.drive(
                &project,
                Event::HeadMoved {
                    attempt: thread.to_string(),
                    head,
                },
            )
            .await;
        }
        Ok(self.with_project(&project, |p| CheckView {
            attempt: p.machine.attempt(thread).cloned(),
            pending: p.machine.keep_reason(thread) == Some(Reason::Checking),
            running: p.machine.running().is_some_and(|run| run.attempt == thread),
            reason: p.machine.keep_reason(thread).or_else(|| {
                // The machine tracks an attempt from its first check: before that, nobody has checked it.
                p.machine.attempt(thread).is_none().then_some(Reason::NeverChecked)
            }),
            head,
        }))
    }

    /// "Keep this one" on `thread` starts its merge: the machine ends the attempt's own check, and holds the group
    /// until [`Workbench::keep_ended`]. It does nothing in a project where no check ever ran.
    pub(crate) async fn keep_started(&self, thread: &str) {
        let Ok(record) = self.record(thread) else {
            return;
        };
        let summary = record.summary;
        let project = summary.project_id.clone();
        let Some(group) = fan_out_group(&summary) else {
            return;
        };
        if !self.has_checks(&project) {
            return;
        }
        // Git runs off the async threads, as in `check_view`.
        let (workbench, id) = (self.clone(), thread.to_string());
        let Ok(Ok(head)) = nexus_task::spawn_blocking(move || workbench.attempt_head(&id)).await else {
            return;
        };
        let attempt = thread.to_string();
        // Track first: an attempt no one checked is not in the machine, and its siblings' checks must still end.
        let effects = self.with_project(&project, |p| {
            let now = now_ms();
            let events = [
                Event::Track {
                    attempt: attempt.clone(),
                    group,
                    head: head.clone(),
                },
                Event::HeadMoved {
                    attempt: attempt.clone(),
                    head,
                },
                // The person was asked already: the card shows the reason first.
                Event::Keep {
                    attempt,
                    confirmed: true,
                },
            ];
            events
                .into_iter()
                .flat_map(|event| p.machine.apply(now, event))
                .collect::<Vec<_>>()
        });
        self.carry_out(&project, effects).await;
    }

    /// The merge of the attempt `thread` ended. `merged`: it succeeded, so the checks of its siblings end with them.
    /// Else, a conflict for example, the siblings keep their checks and the attempt may be kept again.
    pub(crate) async fn keep_ended(&self, thread: &str, merged: bool) {
        let Ok(record) = self.record(thread) else {
            return;
        };
        let project = record.summary.project_id;
        if !self.has_checks(&project) {
            return;
        }
        let attempt = thread.to_string();
        let event = if merged {
            Event::Merged { attempt }
        } else {
            Event::MergeFailed { attempt }
        };
        self.drive(&project, event).await;
    }

    fn has_checks(&self, project: &str) -> bool {
        let checks = self.inner.checks.lock().unwrap_or_else(|p| p.into_inner());
        checks.projects.contains_key(project)
    }

    /// Sets the time limit of the checks that start from now on ([`CHECK_LIMIT`] until then).
    pub fn set_check_limit(&self, limit: Duration) {
        self.inner.checks.lock().unwrap_or_else(|p| p.into_inner()).limit = Some(limit);
    }

    pub(crate) fn attempt_head(&self, thread: &str) -> Result<String> {
        crate::git::head_commit(&self.folder(thread)?).ok_or_else(|| "The attempt has no commit yet.".to_string())
    }

    fn with_project<T>(&self, project: &str, f: impl FnOnce(&mut Project) -> T) -> T {
        let mut checks = self.inner.checks.lock().unwrap_or_else(|p| p.into_inner());
        let limit = checks.limit.unwrap_or(CHECK_LIMIT);
        let entry = checks.projects.entry(project.to_string()).or_insert_with(|| Project {
            machine: Machine::new(limit),
            commands: HashMap::new(),
            terminals: HashMap::new(),
        });
        f(entry)
    }

    /// Gives the machine one event and carries out what it says.
    async fn drive(&self, project: &str, event: Event) {
        let effects = self.with_project(project, |p| p.machine.apply(now_ms(), event));
        self.carry_out(project, effects).await;
    }

    async fn carry_out(&self, project: &str, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Run { check, attempt, .. } => self.start_check(project, check, attempt),
                Effect::Stop { check } => self.release_check(project, check).await,
                Effect::Ask { .. } | Effect::Merge { .. } => {}
            }
        }
    }

    fn start_check(&self, project: &str, check: CheckId, attempt: String) {
        let (workbench, project) = (self.clone(), project.to_string());
        nexus_task::spawn(async move { workbench.watch_check(&project, check, &attempt).await });
    }

    /// Closes the terminal: it stops its process, and the shared terminal's list no longer shows it.
    async fn close_terminal(&self, thread: &str, terminal: &str) {
        let _ = self.terminal(thread, "close", json!({ "id": terminal }), true).await;
    }

    /// Forgets check `check` and closes its terminal. Whoever takes the entry closes, so a terminal closes once.
    async fn release_check(&self, project: &str, check: CheckId) {
        if let Some((thread, terminal)) = self.with_project(project, |p| p.terminals.remove(&check)) {
            self.close_terminal(&thread, &terminal).await;
        }
    }

    /// Starts the command in the attempt's terminal and reports how it ends. The person's click starts it, so it runs
    /// without a question.
    async fn watch_check(&self, project: &str, check: CheckId, attempt: &str) {
        let command = self.with_project(project, |p| p.commands.get(attempt).cloned());
        let args = json!({ "command": command, "request_id": format!("check-{check}") });
        let started = self.terminal(attempt, "run", args, true).await;
        // A person's run answers with the terminal and its output, an agent's with the terminal itself.
        let id = |view: &serde_json::Value| {
            view["terminal"]["id"]
                .as_str()
                .or(view["id"].as_str())
                .map(String::from)
        };
        let Some(terminal) = started.ok().as_ref().and_then(id) else {
            self.drive(
                project,
                Event::Finished {
                    check,
                    outcome: Outcome::CouldNotRun,
                },
            )
            .await;
            return;
        };
        let running = self.with_project(project, |p| {
            let running = p.machine.running().is_some_and(|run| run.check == check);
            if running {
                p.terminals.insert(check, (attempt.to_string(), terminal.clone()));
            }
            running
        });
        if !running {
            // Stopped before its terminal existed: nothing else will end it.
            self.close_terminal(attempt, &terminal).await;
            return;
        }
        // A person's read returns on the first unread byte. Without a cursor, every read after the first byte would
        // return at once, and this loop would spin until the check ends.
        let mut after = 0;
        loop {
            let args = json!({ "id": terminal, "after": after, "wait_ms": 1000 });
            let read = self.terminal(attempt, "read", args, true).await.ok();
            if let Some(next) = read.as_ref().and_then(|view| view["next"].as_u64()) {
                after = next;
            }
            if let Some(code) = read.and_then(|view| view["terminal"]["exitCode"].as_i64()) {
                let outcome = if code == 0 { Outcome::Passed } else { Outcome::Failed };
                self.drive(project, Event::Finished { check, outcome }).await;
                self.release_check(project, check).await;
                return;
            }
            self.drive(project, Event::Tick).await;
            if !self.with_project(project, |p| p.machine.running().is_some_and(|run| run.check == check)) {
                return;
            }
        }
    }
}
