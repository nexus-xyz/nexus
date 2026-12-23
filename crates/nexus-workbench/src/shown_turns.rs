//! A session's turns as `nexus sessions show` and the outside tools give them: each prompt, the agent's last answer and
//! how the turn ended. Desktop reads them for its own sessions and the CLI for cloud sessions, by the same rules.

use std::collections::VecDeque;

use crate::event::{TurnStatus, WbEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownTurn {
    /// Its message's event.
    seq: i64,
    pub prompt: String,
    /// The agent's last top-level text so far.
    pub answer: String,
    /// `running`, also while its message waits behind another turn, `approval` while it waits for the person, then `completed`, `interrupted` or `error`.
    pub status: &'static str,
    pub error: Option<String>,
}

/// The turns in `events` (each with its number), oldest first. Events before the first message in them belong to no turn
/// here. A message sent while a turn runs waits for its own turn, so that turn's answer and end are not the message's.
/// One that the running turn takes in ends with it. One that the person took back is left out.
pub fn collect<'a>(events: impl IntoIterator<Item = (i64, &'a WbEvent)>) -> Vec<ShownTurn> {
    let mut turns = Turns::default();
    for (seq, event) in events {
        turns.take(seq, event);
    }
    turns.all
}

#[derive(Default)]
struct Turns {
    all: Vec<ShownTurn>,
    /// The messages the turn under way answers, by their `seq`. Without one, what the agent says is the last answer's.
    open: Vec<i64>,
    /// That turn's `TurnStart` was read.
    started: bool,
    /// The messages that wait for a turn, in order.
    waiting: VecDeque<i64>,
    /// The waiting message a start took by its place in the order, until the log names the one it was.
    guessed: Option<i64>,
}

impl Turns {
    fn take(&mut self, seq: i64, event: &WbEvent) {
        match event {
            WbEvent::User { text, .. } => {
                self.all.push(ShownTurn {
                    seq,
                    prompt: text.clone(),
                    answer: String::new(),
                    status: "running",
                    error: None,
                });
                // Some agents log a turn's start before its message.
                if self.open.is_empty() && self.waiting.is_empty() {
                    self.open.push(seq);
                } else {
                    self.waiting.push_back(seq);
                }
            }
            WbEvent::TurnStart { .. } => {
                // Two starts with no end between them: the first turn was cut.
                if std::mem::replace(&mut self.started, true) {
                    self.open.clear();
                }
                if self.open.is_empty() {
                    self.guessed = self.waiting.pop_front();
                    self.open.extend(self.guessed);
                }
            }
            WbEvent::QueueDelivered { seq } => {
                // It came while a turn nobody wrote ran, and got that turn's end.
                if !self.waiting.contains(seq)
                    && !self.open.contains(seq)
                    && let Some(turn) = self.all.iter_mut().find(|turn| turn.seq == *seq)
                {
                    (turn.status, turn.error) = ("running", None);
                    turn.answer.clear();
                    self.waiting.push_back(*seq);
                }
                self.join(*seq);
            }
            WbEvent::QueueSteer { seq } | WbEvent::Read { seq } => self.join(*seq),
            WbEvent::QueueEdit { seq, text } => {
                if let Some(turn) = self.all.iter_mut().find(|turn| turn.seq == *seq) {
                    turn.prompt.clone_from(text);
                }
            }
            WbEvent::QueueCancel { seq } => {
                self.waiting.retain(|waiting| waiting != seq);
                self.open.retain(|open| open != seq);
                self.all.retain(|turn| turn.seq != *seq);
            }
            WbEvent::QueueDropped { seq } => {
                self.waiting.retain(|waiting| waiting != seq);
                if let Some(turn) = self.all.iter_mut().find(|turn| turn.seq == *seq) {
                    turn.status = "interrupted";
                }
            }
            WbEvent::Text { text, parent: None, .. } => {
                if let Some(turn) = self.current() {
                    turn.answer.clone_from(text);
                }
            }
            WbEvent::Approval { parent: None, .. } => {
                if let Some(turn) = self.current() {
                    turn.status = "approval";
                }
            }
            WbEvent::ApprovalResolved { .. } => {
                if let Some(turn) = self.current().filter(|turn| turn.status == "approval") {
                    turn.status = "running";
                }
            }
            WbEvent::TurnEnd { status, error, .. } => {
                let status = match status {
                    TurnStatus::Completed => "completed",
                    TurnStatus::Interrupted => "interrupted",
                    TurnStatus::Error => "error",
                };
                if self.open.is_empty() {
                    let last = self.current().map(|turn| turn.seq);
                    self.open.extend(last);
                }
                for turn in self.all.iter_mut().filter(|turn| self.open.contains(&turn.seq)) {
                    turn.status = status;
                    turn.error.clone_from(error);
                }
                self.open.clear();
                (self.started, self.guessed) = (false, None);
            }
            _ => {}
        }
    }

    /// The turn under way has the waiting message `seq`.
    fn join(&mut self, seq: i64) {
        let guessed = self.guessed.take();
        let Some(at) = self.waiting.iter().position(|waiting| *waiting == seq) else {
            return;
        };
        self.waiting.remove(at);
        if let Some(guessed) = guessed {
            self.open.retain(|open| *open != guessed);
            self.waiting.push_front(guessed);
        }
        self.open.push(seq);
    }

    /// The turn the agent works on, or worked on last.
    fn current(&mut self) -> Option<&mut ShownTurn> {
        let (open, waiting) = (self.open.last().copied(), &self.waiting);
        self.all.iter_mut().rev().find(|turn| match open {
            Some(seq) => turn.seq == seq,
            None => !waiting.contains(&turn.seq),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Each turn's prompt, answer and status, for a log of these events, numbered from 1.
    fn shown(events: &[serde_json::Value]) -> Vec<(String, String, &'static str)> {
        let events: Vec<WbEvent> = events
            .iter()
            .map(|event| serde_json::from_value(event.clone()).expect("an event"))
            .collect();
        let turns = collect((1..).zip(&events));
        let turn = |turn: ShownTurn| (turn.prompt, turn.answer, turn.status);
        turns.into_iter().map(turn).collect()
    }

    fn user(text: &str) -> serde_json::Value {
        json!({"kind": "user", "text": text})
    }
    fn start(turn: &str) -> serde_json::Value {
        json!({"kind": "turnStart", "turnId": turn})
    }
    fn says(text: &str) -> serde_json::Value {
        json!({"kind": "text", "id": text, "text": text, "parent": null})
    }
    fn end(turn: &str, status: &str) -> serde_json::Value {
        json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": null, "durationMs": 1, "error": null, "cursor": null})
    }
    fn on(kind: &str, seq: i64) -> serde_json::Value {
        json!({"kind": kind, "seq": seq})
    }
    fn turn(prompt: &str, answer: &str, status: &'static str) -> (String, String, &'static str) {
        (prompt.into(), answer.into(), status)
    }

    /// What Claude Code 2.1 left in the log: a message waits, and the person stops the turn before it.
    #[test]
    fn a_waiting_message_does_not_take_the_end_of_the_turn_before_it() {
        let mut log = vec![user("count"), start("a"), on("read", 1), user("plum?"), says("one two")];
        assert_eq!(
            shown(&log),
            [turn("count", "one two", "running"), turn("plum?", "", "running")]
        );
        log.push(end("a", "interrupted"));
        assert_eq!(shown(&log)[0], turn("count", "one two", "interrupted"));
        assert_eq!(shown(&log)[1], turn("plum?", "", "running"));
        log.extend([
            start("b"),
            on("queueDelivered", 4),
            on("read", 4),
            says("plum"),
            end("b", "completed"),
        ]);
        assert_eq!(
            shown(&log),
            [
                turn("count", "one two", "interrupted"),
                turn("plum?", "plum", "completed")
            ]
        );
    }

    #[test]
    fn waiting_messages_run_in_the_order_the_log_names() {
        let log = [
            user("first"),
            start("a"),
            user("second"),
            user("third"),
            user("fourth"),
            json!({"kind": "queueCancel", "seq": 5}),
            end("a", "completed"),
            start("b"),
            on("queueDelivered", 4),
            says("3"),
            end("b", "completed"),
            start("c"),
            on("queueDelivered", 3),
            says("2"),
            end("c", "error"),
        ];
        assert_eq!(
            shown(&log),
            [
                turn("first", "", "completed"),
                turn("second", "2", "error"),
                turn("third", "3", "completed")
            ]
        );
    }

    #[test]
    fn a_message_the_running_turn_takes_in_ends_with_it() {
        let log = [
            user("go"),
            start("a"),
            user("also this"),
            on("read", 3),
            says("both"),
            end("a", "completed"),
        ];
        assert_eq!(
            shown(&log),
            [turn("go", "", "completed"), turn("also this", "both", "completed")]
        );
    }

    #[test]
    fn a_turn_nobody_wrote_answers_the_last_message() {
        let log = [
            user("go"),
            start("a"),
            says("wait"),
            end("a", "completed"),
            start("b"),
            says("done"),
            end("b", "completed"),
        ];
        assert_eq!(shown(&log), [turn("go", "done", "completed")]);
    }

    #[test]
    fn a_start_can_come_before_its_message() {
        let log = [start("a"), user("go"), says("done"), end("a", "completed")];
        assert_eq!(shown(&log), [turn("go", "done", "completed")]);
        // The same order, but the turn was a wake-up and the message had to wait.
        let log = [
            start("a"),
            user("go"),
            says("woke up"),
            end("a", "completed"),
            start("b"),
            on("queueDelivered", 2),
        ];
        assert_eq!(shown(&log), [turn("go", "", "running")]);
    }

    #[test]
    fn a_dropped_message_never_ran() {
        let log = [
            user("go"),
            start("a"),
            user("later"),
            end("a", "interrupted"),
            on("queueDropped", 3),
        ];
        assert_eq!(
            shown(&log),
            [turn("go", "", "interrupted"), turn("later", "", "interrupted")]
        );
    }
}
