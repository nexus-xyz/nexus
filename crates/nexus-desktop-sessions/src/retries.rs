//! Live Codex waits for child sessions, including those without an open transcript.

use nexus_workbench::event::{Delta, NoticeKind, StoredEvent, WbEvent};
use std::{collections::HashMap, sync::Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub overloaded: bool,
    pub deadline_ms: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Retries(Mutex<HashMap<String, HashMap<String, Retry>>>);

impl Retries {
    pub(crate) fn get(&self, host: &str, thread: &str) -> Option<Retry> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(host)?
            .get(thread)
            .copied()
    }

    pub(crate) fn disconnected(&self, host: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(host);
    }

    fn clear(&self, host: &str, thread: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(host)
            .and_then(|m| m.remove(thread))
            .is_some()
    }

    pub(crate) fn delta(&self, host: &str, delta: &Delta) -> bool {
        delta.parent.is_none() && !delta.text.is_empty() && self.clear(host, &delta.thread_id)
    }

    pub(crate) fn event(&self, host: &str, stored: &StoredEvent) -> bool {
        match &stored.event {
            WbEvent::Notice {
                kind: Some(NoticeKind::CodexRetry { overloaded, delay_ms }),
                ..
            } => {
                let wait = Retry {
                    overloaded: *overloaded,
                    deadline_ms: delay_ms.map(|ms| stored.at.saturating_add(ms)),
                };
                self.0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(host.to_owned())
                    .or_default()
                    .insert(stored.thread_id.clone(), wait);
                true
            }
            WbEvent::TurnStart { .. }
            | WbEvent::TurnEnd { .. }
            | WbEvent::Revert { .. }
            | WbEvent::Rewind { .. }
            | WbEvent::Text { parent: None, .. }
            | WbEvent::Thinking { parent: None, .. }
            | WbEvent::Tool { parent: None, .. } => self.clear(host, &stored.thread_id),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait() -> StoredEvent {
        StoredEvent {
            thread_id: "child".into(),
            seq: 1,
            at: 1000,
            event: NoticeKind::CodexRetry {
                overloaded: true,
                delay_ms: Some(5000),
            }
            .notice("retry"),
        }
    }

    #[test]
    fn only_the_matching_lead_stream_clears_a_wait() {
        let retries = Retries::default();
        retries.event("a", &wait());
        let mut delta = Delta {
            thread_id: "child".into(),
            id: "reply".into(),
            parent: Some("sub".into()),
            text: "ok".into(),
            offset: None,
        };
        assert!(!retries.delta("a", &delta));
        delta.parent = None;
        assert!(!retries.delta("b", &delta));
        assert_eq!(
            retries.get("a", "child"),
            Some(Retry {
                overloaded: true,
                deadline_ms: Some(6000)
            })
        );
        assert!(retries.delta("a", &delta));
        assert_eq!(retries.get("a", "child"), None);
    }

    #[test]
    fn a_new_wait_replaces_the_old_deadline_and_does_not_survive_a_restart() {
        let retries = Retries::default();
        retries.event("", &wait());
        retries.event("", &StoredEvent { at: 2000, ..wait() });
        assert_eq!(retries.get("", "child").unwrap().deadline_ms, Some(7000));
        assert!(retries.event(
            "",
            &StoredEvent {
                event: WbEvent::TurnStart { turn_id: "next".into() },
                ..wait()
            }
        ));
        assert_eq!(retries.get("", "child"), None);
        retries.event("", &wait());
        retries.disconnected("");
        assert_eq!(retries.get("", "child"), None);
    }

    #[test]
    fn output_or_turn_end_clears_the_wait_without_a_delta() {
        let retries = Retries::default();
        for event in [
            WbEvent::Text {
                id: "reply".into(),
                parent: None,
                text: "ok".into(),
            },
            WbEvent::TurnEnd {
                turn_id: "turn".into(),
                status: nexus_workbench::event::TurnStatus::Interrupted,
                cost_usd: None,
                duration_ms: 100,
                error: None,
                cursor: None,
            },
        ] {
            retries.event("", &wait());
            assert!(retries.event(
                "",
                &StoredEvent {
                    event,
                    seq: 2,
                    ..wait()
                }
            ));
            assert_eq!(retries.get("", "child"), None);
        }
    }
}
