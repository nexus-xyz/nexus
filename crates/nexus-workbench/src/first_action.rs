//! The agent's first action on a thread, told to whoever asked ([`Workbench::set_first_action`]): its first message
//! or its first tool call. A cloud machine's host uses it to time how long a start took. It never changes what a
//! person sees.

use std::collections::HashSet;
use std::sync::Arc;

use crate::Workbench;
use crate::event::WbEvent;

/// Called with the thread's id, once per thread. It must not block: the event is stored while it runs.
pub type Hook = Arc<dyn Fn(&str) + Send + Sync>;

/// The hook, and the threads it already heard of.
#[derive(Default)]
pub(crate) struct FirstAction {
    hook: Option<Hook>,
    told: HashSet<String>,
}

impl FirstAction {
    /// The hook to call for `event` on `thread_id`, when it is the agent's first action there.
    fn due(&mut self, thread_id: &str, from_agent: bool, event: &WbEvent) -> Option<Hook> {
        if !from_agent || !matches!(event, WbEvent::Text { .. } | WbEvent::Tool { .. }) {
            return None;
        }
        let hook = self.hook.clone()?;
        self.told.insert(thread_id.to_string()).then_some(hook)
    }
}

impl Workbench {
    /// Tells `hook` when an agent first acts on a thread. Only a host that reports it calls this.
    pub fn set_first_action(&self, hook: Hook) {
        self.inner.first_action.lock().unwrap_or_else(|p| p.into_inner()).hook = Some(hook);
    }

    /// The agent's own event on `thread_id` (`from_agent`: it came from the agent's stream, not from a person or a
    /// replay): its first text or tool call is the thread's first action.
    pub(crate) fn note_action(&self, thread_id: &str, from_agent: bool, event: &WbEvent) {
        let due = self
            .inner
            .first_action
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .due(thread_id, from_agent, event);
        if let Some(hook) = due {
            hook(thread_id);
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
            hook: Some(Arc::new(|_| {})),
            told: HashSet::new(),
        };
        assert!(state.due("t1", true, &tool()).is_some());
        assert!(state.due("t1", true, &text()).is_none());
        assert!(state.due("t2", true, &text()).is_some());
    }

    #[test]
    fn a_person_or_a_turn_marker_is_no_action_and_no_hook_hears_nothing() {
        let mut state = FirstAction {
            hook: Some(Arc::new(|_| {})),
            told: HashSet::new(),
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
}
