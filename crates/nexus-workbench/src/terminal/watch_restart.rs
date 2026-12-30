//! Watched commands that Nexus closed on. Closing stops every command, and a restart restores none, so no exit notice
//! would ever come. Closing marks each watched command (`Info::nexus_closed`); the next start ends it `interrupted`
//! (`Store::terminal_recover`), and its session hears that it ended with Nexus. A subsession's agent is started with
//! the notice, so its parent is not left waiting. Any other session gets it with its next message, and its transcript
//! says so at once. That row is also what a later start goes by, when Nexus restarts again before the message
//! ([`unheard`]).

use super::super::{Execution, Info, Terminals};
use super::notice_name;
use crate::Workbench;
use crate::event::{StoredEvent, WbEvent};
use nexus_task::SpawnBoxed;

/// A watched command Nexus closed on, found at startup.
pub(crate) struct Restarted {
    pub(crate) scope: String,
    pub(crate) thread: String,
    pub(crate) info: Info,
}

/// What the session is told about a watched command Nexus closed on.
pub(crate) fn restart_notice(info: &Info) -> String {
    let command = match notice_name(&info.for_agent().name).as_str() {
        "" => info.id.clone(),
        name => format!("\"{name}\" ({})", info.id),
    };
    let retry = if info.user_handoff {
        "If you still need its result, ask the person to run it again with terminal_request_user."
    } else {
        "Run it again if you still need its result."
    };
    format!("{COMMAND}{command}{ENDED} and its output is gone. {retry}")
}

/// How a restart notice starts, and what each one says: [`unheard`] finds them in the log by it.
const COMMAND: &str = "The watched command ";
const ENDED: &str = " ended when Nexus restarted, so no exit notice came";
/// How many of a session's last rows its first message after a start reads for them.
const TAIL: i64 = 64;

/// The restart notices at the end of `events`, a session's last rows, that its agent has not heard: no message and no
/// turn came after them. Each once, oldest first.
fn unheard(events: &[StoredEvent]) -> Vec<String> {
    let mut texts: Vec<String> = Vec::new();
    let since = events
        .iter()
        .rposition(|stored| matches!(stored.event, WbEvent::TurnStart { .. } | WbEvent::User { .. }))
        .map_or(0, |at| at + 1);
    for stored in &events[since..] {
        if let WbEvent::Notice { text, .. } = &stored.event
            && text.starts_with(COMMAND)
            && text.contains(ENDED)
            && !texts.contains(text)
        {
            texts.push(text.clone());
        }
    }
    texts
}

/// What a subsession is asked after it hears of a restart: its parent waits on its result.
const REPORT_IT: &str = "Then tell your parent session what happened, with report_to_parent or your final answer.";

impl Execution {
    /// Nexus closes while this command may run: a watched one sends no notice now, and is marked for the next start.
    pub(in crate::terminal) fn nexus_closing(&self) {
        let mut state = self.state();
        if state.watch.requested && !state.watch.done && state.info.runs() && !state.keep_running {
            state.watch.cancel();
            state.info.nexus_closed = true;
            self.persist_result(&state, "nexusClosed");
        }
    }
}

impl Terminals {
    /// The watched commands of `scope` that Nexus closed on, taken once. Those of another scope stay for its turn.
    pub(crate) fn take_restarted(&self, scope: &str) -> Vec<Restarted> {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let restarted = std::mem::take(&mut registry.restarted);
        let (taken, kept) = restarted.into_iter().partition(|restarted| restarted.scope == scope);
        registry.restarted = kept;
        taken
    }

    pub(crate) fn owe_notice(&self, thread: &str, text: String) {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        registry.owed_notices.entry(thread.into()).or_default().push(text);
    }

    /// The restart notices this run of Nexus owes session `thread`, taken. True with them the first time: an earlier
    /// run can owe it some too.
    fn take_owed_notices(&self, thread: &str) -> (Vec<String>, bool) {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let owed = registry.owed_notices.remove(thread).unwrap_or_default();
        (owed, registry.owed_read.insert(thread.into()))
    }
}

impl Workbench {
    /// The restart notices session `thread` is owed, taken: said to its agent before its next message, which is not in
    /// the log yet. The log has those of an earlier run, and this run's own.
    pub(crate) fn take_restart_notices(&self, thread: &str) -> Option<String> {
        let (owed, first) = self.inner.terminals.take_owed_notices(thread);
        let logged = match first {
            true => self.reader().last_events(thread, TAIL).map(|rows| unheard(&rows)),
            false => Ok(Vec::new()),
        };
        let texts = match logged {
            Ok(logged) if !logged.is_empty() => logged,
            Ok(_) => owed,
            Err(error) => {
                eprintln!("nexus-workbench: {thread}: could not read its restart notices: {error}");
                owed
            }
        };
        (!texts.is_empty()).then(|| texts.join("\n"))
    }

    /// Tells each session of the current scope whose watched command Nexus closed on, once. It runs with the scope's
    /// cut turns (`Workbench::resume_cut_turns`): at startup, and when a service that started with no sign-in gets one.
    pub(crate) fn tell_restarted_watches(&self) {
        let mut by_thread: Vec<(String, Vec<String>)> = Vec::new();
        for restarted in self.inner.terminals.take_restarted(&self.config().scope) {
            let text = restart_notice(&restarted.info);
            match by_thread.iter_mut().find(|(thread, _)| *thread == restarted.thread) {
                Some((_, texts)) => texts.push(text),
                None => by_thread.push((restarted.thread, vec![text])),
            }
        }
        for (thread, texts) in by_thread {
            let Ok(Some(record)) = self.reader().thread(&thread) else {
                continue;
            };
            if record.summary.dormant() || !self.in_scope(&record.scope) {
                continue;
            }
            let text = texts.join("\n");
            let wakes = record.summary.parent_thread_id.is_some()
                && crate::linked::Halt::of(&record).is_none()
                && !crate::work_owner::waits(self, &thread);
            match tokio::runtime::Handle::try_current() {
                Ok(runtime) if wakes => {
                    let this = self.clone();
                    runtime.spawn_boxed(async move { this.wake_restarted(&thread, text).await });
                }
                _ => self.owe_restart_notice(&thread, text),
            }
        }
    }

    /// Starts the subsession's agent with the notice, as a turn of its own. The transcript shows the notice, never a
    /// message in the person's name. When it cannot start, it is owed.
    async fn wake_restarted(&self, thread: &str, text: String) {
        let said = format!("{text}\n{REPORT_IT}");
        let context = crate::SendContext {
            by_nexus: Some(crate::ByNexus::Notice(Box::new(WbEvent::notice(text.clone())))),
            ..crate::SendContext::default()
        };
        let sent = self.send_with(thread, &said, vec![], None, false, context).await;
        if let Err(error) = sent {
            eprintln!("nexus-workbench: {thread}: the restart notice could not start the agent: {error}");
            self.owe_restart_notice(thread, text);
        }
    }

    /// The transcript says it now; the agent hears it with the session's next message.
    fn owe_restart_notice(&self, thread: &str, text: String) {
        self.note_watch(thread, WbEvent::notice(text.clone()));
        self.inner.terminals.owe_notice(thread, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(events: Vec<WbEvent>) -> Vec<StoredEvent> {
        let row = |(seq, event)| StoredEvent {
            thread_id: "t".into(),
            seq,
            at: seq,
            event,
        };
        (1..).zip(events).map(row).collect()
    }

    #[test]
    fn a_restart_notice_is_unheard_until_a_message_or_a_turn_follows_it() {
        let ended = |name: &str| format!("{COMMAND}\"{name}\"{ENDED} and its output is gone.");
        let notice = |name: &str| WbEvent::notice(ended(name));
        let turn = || WbEvent::TurnStart { turn_id: "turn".into() };
        let message = || WbEvent::User {
            text: "Go on".into(),
            images: vec![],
            from: None,
            inbox_ids: vec![],
        };
        assert_eq!(unheard(&rows(vec![turn(), notice("a")])), [ended("a")]);
        assert_eq!(
            unheard(&rows(vec![notice("a"), notice("b"), notice("a")])),
            [ended("a"), ended("b")]
        );
        assert_eq!(
            unheard(&rows(vec![notice("a"), WbEvent::notice("Other words.")])),
            [ended("a")]
        );
        assert!(unheard(&rows(vec![notice("a"), message()])).is_empty());
        assert!(unheard(&rows(vec![notice("a"), turn()])).is_empty());
    }
}
