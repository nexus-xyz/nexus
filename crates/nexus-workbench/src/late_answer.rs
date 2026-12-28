//! An answer to a question that a stop of the host closed.
//!
//! A cloud machine that sleeps while its agent waits for an answer ends the turn, and the question expires with it. The
//! person still sees the question and answers it, which wakes the machine. The agent no longer waits, so the answer goes
//! to it as the person's own message.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::api::blocking;
use crate::event::{Decision, NoticeKind, QUESTION_TOOL, StoredEvent, WbEvent};
use crate::{Result, Workbench};

/// The rows that say how a question ended.
const KINDS: [&str; 5] = ["approval", "approvalResolved", "notice", "user", "turnStart"];

/// A question that a stop of the host closed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClosedQuestion {
    /// Its row in the log. An agent may use a request id again, so the row names the question.
    seq: i64,
    pub(crate) input: Value,
}

impl Workbench {
    /// Question `request_id`, when it is a question that a stop of the host closed. None when it still waits, and
    /// for a permission or a plan: those are never answered later.
    pub(crate) async fn closed_question(&self, thread_id: &str, request_id: &str) -> Result<Option<ClosedQuestion>> {
        let waits = |live: &crate::Live| live.state().pending.contains_key(request_id);
        if self.live(thread_id).is_some_and(|live| waits(&live)) {
            return Ok(None);
        }
        let (this, thread_id, request_id) = (self.clone(), thread_id.to_owned(), request_id.to_owned());
        blocking(move || {
            let events = this.reader().events_of_kinds(&thread_id, &KINDS, 0, i64::MAX)?;
            Ok(cut_question(&events, &request_id))
        })
        .await
    }

    /// Sends the answer to `question` as the person's message. An answer sent twice goes once.
    pub(crate) async fn send_late_answer(&self, thread_id: &str, question: &ClosedQuestion, text: &str) -> Result<()> {
        self.queue_once(thread_id, text, &format!("late-answer:{}", question.seq))
            .await
    }
}

/// The entries given for each question of `input`, in its order, as a message.
pub(crate) fn words(input: &Value, given: &BTreeMap<String, Vec<String>>) -> String {
    let questions = input.get("questions").and_then(Value::as_array).into_iter().flatten();
    let entries = questions
        .filter_map(nexus_protocol::prompt_events::question_name)
        .filter_map(|name| given.get(name));
    entries
        .map(|entries| entries.join(", "))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Question `request_id`, when a stop of the host closed it. One with a private answer is not:
/// a message would show it. Nor is one that the agent withdrew, or whose turn the person stopped.
fn cut_question(events: &[StoredEvent], request_id: &str) -> Option<ClosedQuestion> {
    let mut asked = None;
    let mut expired = false;
    let mut closed = None;
    for stored in events {
        match &stored.event {
            // An agent may use an id again: its last question counts.
            WbEvent::Approval {
                request_id: id,
                tool,
                input,
                ..
            } if id == request_id => {
                asked = (tool == QUESTION_TOOL && !private(input)).then_some((stored.seq, input));
                (expired, closed) = (false, None);
            }
            WbEvent::ApprovalResolved {
                request_id: id,
                decision,
                ..
            } if id == request_id => expired = *decision == Decision::Expired,
            // The session went on before any stop: something else closed it.
            WbEvent::User { .. } | WbEvent::TurnStart { .. } => expired = false,
            event if expired && matches!(event.notice_kind(), Some(NoticeKind::Cut { .. })) => closed = asked,
            _ => {}
        }
    }
    closed.map(|(seq, input): (i64, &Value)| ClosedQuestion {
        seq,
        input: input.clone(),
    })
}

fn private(input: &Value) -> bool {
    let mut questions = input.get("questions").and_then(Value::as_array).into_iter().flatten();
    questions.any(|question| question.get("isSecret").and_then(Value::as_bool) == Some(true))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::event::TurnStatus;
    use crate::restart_resume::stop_notice;

    fn asked(tool: &str, input: Value) -> WbEvent {
        WbEvent::Approval {
            request_id: "q".into(),
            tool_use_id: None,
            tool: tool.into(),
            input,
            description: None,
            suggestions: vec![],
            parent: None,
            feature: None,
        }
    }

    fn expired() -> WbEvent {
        WbEvent::ApprovalResolved {
            request_id: "q".into(),
            decision: Decision::Expired,
            message: None,
        }
    }

    fn end() -> WbEvent {
        WbEvent::TurnEnd {
            turn_id: "t".into(),
            status: TurnStatus::Interrupted,
            cost_usd: None,
            duration_ms: 0,
            error: None,
            cursor: None,
        }
    }

    fn closed(events: Vec<WbEvent>) -> Option<i64> {
        let stored = |(seq, event)| StoredEvent {
            thread_id: "t".into(),
            seq,
            at: 0,
            event,
        };
        let events: Vec<_> = (1..).zip(events).map(stored).collect();
        cut_question(&events, "q").map(|question| question.seq)
    }

    fn cut(events: Vec<WbEvent>) -> bool {
        closed(events).is_some()
    }

    #[test]
    fn only_a_question_that_a_stop_closed_takes_a_late_answer() {
        let question = || asked(QUESTION_TOOL, json!({"questions": [{"id": "a"}]}));
        assert!(cut(vec![question(), expired(), end(), stop_notice(true)]));
        assert!(!cut(vec![question(), expired(), end()]), "the person stopped the turn");
        assert!(!cut(vec![
            asked("Bash", json!({})),
            expired(),
            end(),
            stop_notice(true)
        ]));
        let private = asked(QUESTION_TOOL, json!({"questions": [{"id": "a", "isSecret": true}]}));
        assert!(!cut(vec![private, expired(), end(), stop_notice(true)]));
        assert!(
            !cut(vec![question(), expired(), end(), stop_notice(true), question()]),
            "asked again"
        );
    }

    /// The answer to the second question is not a repeat of the first one's.
    #[test]
    fn an_id_used_again_names_the_last_question() {
        let round = || {
            let question = asked(QUESTION_TOOL, json!({"questions": [{"id": "a"}]}));
            [question, expired(), end(), stop_notice(true)]
        };
        assert_eq!(closed(round().into()), Some(1));
        assert_eq!(closed([round(), round()].concat()), Some(5));
    }

    #[test]
    fn answers_go_in_the_order_of_the_questions() {
        let input = json!({"questions": [{"id": "b"}, {"question": "Which?"}]});
        let given = BTreeMap::from([
            ("Which?".to_owned(), vec!["two".to_owned(), "three".to_owned()]),
            ("b".to_owned(), vec!["one".to_owned()]),
        ]);
        assert_eq!(words(&input, &given), "one\n\ntwo, three");
    }
}
