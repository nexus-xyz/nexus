//! The agent's first action on a thread, told to whoever asked ([`Workbench::set_first_action`]): its first message
//! or its first tool call, with the time each part of the start took until then ([`StartTimes`]). A cloud machine's
//! host uses it to time how long a start took. It never changes what a person sees.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

use crate::Workbench;
use crate::event::WbEvent;

/// Called with the thread's id, once per thread. The times are None for a thread whose creation this process did not
/// see. It must not block: the event is stored while it runs.
pub type Hook = Arc<dyn Fn(&str, Option<StartTimes>) + Send + Sync>;

/// How long each part of a thread's start took. Each part begins where the one before it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartTimes {
    /// When the thread's creation was asked for.
    pub asked: Instant,
    /// Until the agent's process ran, without `sign_in`.
    pub prepared: Duration,
    /// How long that waited for the person to sign the agent in ([`crate::sign_in_wait`]). None: it did not wait.
    pub sign_in: Option<Duration>,
    /// Until the agent said that it is ready: its tool servers answered, or it gave up on them. None: it never said.
    pub agent_ready: Option<Duration>,
    /// Until its first message or tool call.
    pub first_action: Duration,
}

/// The moments of a start that has no first action yet.
#[derive(Debug, Clone, Copy)]
struct Starting {
    asked: Instant,
    spawned: Instant,
    sign_in: Option<Duration>,
    ready: Option<Instant>,
}

impl Starting {
    fn acted(self, now: Instant) -> StartTimes {
        StartTimes {
            asked: self.asked,
            prepared: (self.spawned - self.asked).saturating_sub(self.sign_in.unwrap_or_default()),
            sign_in: self.sign_in,
            agent_ready: self.ready.map(|ready| ready - self.spawned),
            first_action: now - self.ready.unwrap_or(self.spawned),
        }
    }
}

/// The hook, the threads it already heard of, and the starts under way. Without a hook nothing is kept.
#[derive(Default)]
pub(crate) struct FirstAction {
    hook: Option<Hook>,
    told: HashSet<String>,
    starting: HashMap<String, Starting>,
}

impl FirstAction {
    /// The hook to call for `event` on `thread_id`, when it is the agent's first action there.
    fn due(&mut self, thread_id: &str, from_agent: bool, event: &WbEvent) -> Option<(Hook, Option<StartTimes>)> {
        if !from_agent || !matches!(event, WbEvent::Text { .. } | WbEvent::Tool { .. }) {
            return None;
        }
        let hook = self.hook.clone()?;
        let times = self.starting.remove(thread_id).map(|start| start.acted(Instant::now()));
        self.told.insert(thread_id.to_string()).then_some((hook, times))
    }

    /// The agent's process of the start asked for at `asked` runs. It waited `sign_in` for the person.
    fn spawned(&mut self, thread_id: &str, asked: Instant, sign_in: Option<Duration>) {
        if self.hook.is_some() && !self.told.contains(thread_id) {
            let start = Starting {
                asked,
                spawned: Instant::now(),
                sign_in,
                ready: None,
            };
            self.starting.insert(thread_id.to_string(), start);
        }
    }

    /// The agent said that it is ready. Only its first word counts.
    fn ready(&mut self, thread_id: &str) {
        if let Some(start) = self.starting.get_mut(thread_id) {
            start.ready.get_or_insert_with(Instant::now);
        }
    }
}

impl Workbench {
    /// Tells `hook` when an agent first acts on a thread. Only a host that reports it calls this.
    pub fn set_first_action(&self, hook: Hook) {
        self.first_actions().hook = Some(hook);
    }

    fn first_actions(&self) -> MutexGuard<'_, FirstAction> {
        self.inner.first_action.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The agent's process of the timed start under way in this task runs. Nothing outside a timed start.
    pub(crate) fn note_agent_spawned(&self, thread_id: &str) {
        if let Some(timing) = crate::start_timing::current() {
            self.first_actions()
                .spawned(thread_id, timing.started(), timing.person());
        }
    }

    /// The agent on `thread_id` said that it is ready for work.
    pub(crate) fn note_agent_ready(&self, thread_id: &str) {
        self.first_actions().ready(thread_id);
    }

    /// The agent's own event on `thread_id` (`from_agent`: it came from the agent's stream, not from a person or a
    /// replay): its first text or tool call is the thread's first action.
    pub(crate) fn note_action(&self, thread_id: &str, from_agent: bool, event: &WbEvent) {
        let due = self.first_actions().due(thread_id, from_agent, event);
        if let Some((hook, times)) = due {
            hook(thread_id, times);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text() -> WbEvent {
        WbEvent::Text {
            id: "a".into(),
            text: "hi".into(),
            parent: None,
        }
    }

    fn tool() -> WbEvent {
        WbEvent::Tool {
            id: "b".into(),
            name: "Read".into(),
            input: json!({}),
            parent: None,
        }
    }

    #[test]
    fn the_agents_first_text_or_tool_call_is_told_once_per_thread() {
        let mut state = FirstAction {
            hook: Some(Arc::new(|_, _| {})),
            ..FirstAction::default()
        };
        assert!(state.due("t1", true, &tool()).is_some());
        assert!(state.due("t1", true, &text()).is_none());
        assert!(state.due("t2", true, &text()).is_some());
    }

    #[test]
    fn a_person_or_a_turn_marker_is_no_action_and_no_hook_hears_nothing() {
        let mut state = FirstAction {
            hook: Some(Arc::new(|_, _| {})),
            ..FirstAction::default()
        };
        assert!(state.due("t1", false, &text()).is_none());
        assert!(
            state
                .due("t1", true, &WbEvent::TurnStart { turn_id: "x".into() })
                .is_none()
        );
        assert!(state.due("t1", true, &text()).is_some());
        let mut silent = FirstAction::default();
        assert!(silent.due("t1", true, &text()).is_none());
    }

    #[test]
    fn a_start_is_told_with_the_time_of_each_part() {
        let mut state = FirstAction {
            hook: Some(Arc::new(|_, _| {})),
            ..FirstAction::default()
        };
        let asked = Instant::now();
        state.spawned("t1", asked, None);
        state.ready("t1");
        // A later word of the agent's changes nothing.
        let ready = state.starting["t1"].ready;
        state.ready("t1");
        assert_eq!(state.starting["t1"].ready, ready);
        let (_, times) = state.due("t1", true, &text()).expect("the first action");
        let times = times.expect("a timed start");
        assert_eq!(times.asked, asked);
        assert!(times.agent_ready.is_some());
        assert!(state.starting.is_empty());
        // A thread that this process did not start has no times, and a thread that acted is not timed again.
        assert!(matches!(state.due("t2", true, &text()), Some((_, None))));
        state.spawned("t1", asked, None);
        assert!(state.starting.is_empty());
    }

    #[test]
    fn the_parts_of_a_start_add_up_to_its_whole() {
        let asked = Instant::now();
        let at = |ms: u64| asked + Duration::from_millis(ms);
        let start = Starting {
            asked,
            spawned: at(700),
            sign_in: None,
            ready: Some(at(30_700)),
        };
        let times = start.acted(at(32_000));
        assert_eq!(times.prepared, Duration::from_millis(700));
        assert_eq!(times.agent_ready, Some(Duration::from_secs(30)));
        assert_eq!(times.first_action, Duration::from_millis(1300));
        // An agent that never says it is ready: its first action counts from its process.
        let times = Starting { ready: None, ..start }.acted(at(32_000));
        assert_eq!(
            (times.agent_ready, times.first_action),
            (None, Duration::from_millis(31_300))
        );
        // The person's own time is a part of its own.
        let times = Starting {
            sign_in: Some(Duration::from_millis(600)),
            ..start
        }
        .acted(at(32_000));
        assert_eq!(
            (times.prepared, times.sign_in),
            (Duration::from_millis(100), Some(Duration::from_millis(600)))
        );
    }

    #[test]
    fn nothing_is_kept_when_nobody_asked() {
        let mut state = FirstAction::default();
        state.spawned("t1", Instant::now(), None);
        assert!(state.starting.is_empty());
    }
}
