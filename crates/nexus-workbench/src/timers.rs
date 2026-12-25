//! Repeating timers an agent sets for itself: Claude Code's `CronCreate`. They live in the agent's process, and come only
//! while it runs. When a run ends, Claude Code keeps them with the conversation, and the next run has them again. Until
//! then they rest, and nothing says so by itself. So the run that set them ends with a line in the session's log.
//!
//! They hold nothing: the idle reaper, an update and the computer's sleep stop an agent that has them.

use std::collections::BTreeSet;
use std::sync::MutexGuard;

use crate::event::WbEvent;
use crate::{Live, StopReason, Workbench};

const SET: &str = "CronCreate";
const DELETE: &str = "CronDelete";
/// How Claude Code answers for a timer that repeats, before the timer's id. A timer that comes once has another answer.
const REPEATS: &str = "Scheduled recurring job ";

/// The repeating timers that this run set and did not delete.
#[derive(Debug, Default)]
pub(crate) struct Timers {
    /// The calls that wait for their answer.
    calls: BTreeSet<String>,
    /// By the id Claude Code gave each.
    set: BTreeSet<String>,
}

impl Timers {
    /// Follows the timer calls in the agent's events. A sub-agent cannot set one.
    fn observe(&mut self, event: &WbEvent) {
        match event {
            WbEvent::Tool {
                id, name, parent: None, ..
            } if name == SET => {
                self.calls.insert(id.clone());
            }
            WbEvent::Tool {
                name,
                input,
                parent: None,
                ..
            } if name == DELETE => {
                if let Some(id) = input.get("id").and_then(serde_json::Value::as_str) {
                    self.set.remove(id);
                }
            }
            WbEvent::ToolResult {
                id, output, is_error, ..
            } => {
                let said = self.calls.remove(id) && !is_error;
                let timer = output.strip_prefix(REPEATS).filter(|_| said);
                if let Some(timer) = timer.and_then(|rest| rest.split_whitespace().next()) {
                    self.set.insert(timer.to_owned());
                }
            }
            _ => {}
        }
    }

    /// The line for the person once the run that has these timers ended.
    fn rest(&self) -> Option<String> {
        match self.set.len() {
            0 => None,
            1 => Some(
                "The agent has a repeating timer. It rests while the agent does not run. Send a message to continue."
                    .into(),
            ),
            many => Some(format!(
                "The agent has {many} repeating timers. They rest while the agent does not run. Send a message to continue."
            )),
        }
    }
}

fn live_timers(live: &Live) -> MutexGuard<'_, Timers> {
    live.timers.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn observe(live: &Live, event: &WbEvent) {
    live_timers(live).observe(event);
}

/// Run `live` ended for `stop`. `goes_on`: Nexus starts the next one by itself, so nothing rests.
pub(crate) fn run_ended(wb: &Workbench, thread_id: &str, live: &Live, stop: Option<StopReason>, goes_on: bool) {
    let Some(text) = live_timers(live)
        .rest()
        .filter(|_| !goes_on && stop != Some(StopReason::Move))
    else {
        return;
    };
    if let Err(error) = wb.append_from(thread_id, live, WbEvent::notice(text)) {
        eprintln!("nexus-workbench: {thread_id}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn call(id: &str, name: &str, input: Value) -> WbEvent {
        let call = json!({"kind": "tool", "id": id, "name": name, "input": input});
        serde_json::from_value(call).expect("a call")
    }

    /// Claude Code 2.1.354's answer, word for word but for the id.
    fn answer(id: &str, start: &str, is_error: bool) -> WbEvent {
        let output = format!(
            "{start} (Every minute). Next run: Dec 25 3:14pm. Session-only (not written to disk, dies when Claude exits). Auto-expires after 30 days. Use CronDelete to cancel sooner."
        );
        let answer =
            json!({"kind": "toolResult", "id": id, "output": output, "is_error": is_error, "truncated": false});
        serde_json::from_value(answer).expect("an answer")
    }

    #[test]
    fn only_a_repeating_timer_that_was_set_and_not_deleted_rests() {
        let repeats = "Scheduled recurring job 86268602";
        let mut timers = Timers::default();
        for (id, name, start, is_error) in [
            ("refused", SET, repeats, true),
            ("once", SET, "Scheduled one-shot task 1", false),
            ("other", "Bash", repeats, false),
        ] {
            timers.observe(&call(id, name, json!({"cron": "* * * * *"})));
            timers.observe(&answer(id, start, is_error));
            assert_eq!(timers.rest(), None, "{id}");
        }
        for (id, start) in [("first", repeats), ("second", "Scheduled recurring job 7")] {
            timers.observe(&call(id, SET, json!({"cron": "* * * * *"})));
            timers.observe(&answer(id, start, false));
        }
        assert!(
            timers
                .rest()
                .is_some_and(|text| text.contains("has 2 repeating timers."))
        );
        timers.observe(&call("delete", DELETE, json!({"id": "7"})));
        assert!(
            timers
                .rest()
                .is_some_and(|text| text.contains("has a repeating timer."))
        );
        timers.observe(&call("delete", DELETE, json!({"id": "86268602"})));
        assert_eq!(timers.rest(), None);
    }
}
