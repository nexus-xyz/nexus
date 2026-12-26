//! The open chat's stored events as the lines its transcript shows: the person's messages, the answers, and a note for
//! what this version cannot show.

use gpui_kit::SharedString;
use nexus_protocol::session::StoredEvent;
use nexus_protocol::wire::Seq;
use nexus_session_types::event::{TurnStatus, WbEvent};
use nexus_view_models::session::Row;

use crate::notice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Question,
    Answer,
    /// A step this version cannot show, said in its place.
    Note,
    /// Something broke, in plain words.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub text: SharedString,
    /// What came with the person's message, in a sentence ("Attached: Pasted image.png").
    pub files: Option<SharedString>,
}

impl Line {
    pub fn new(kind: Kind, text: impl Into<SharedString>) -> Line {
        Line {
            kind,
            text: text.into(),
            files: None,
        }
    }

    /// A message of the person's, with its files.
    pub fn question(text: impl Into<SharedString>, files: Option<SharedString>) -> Line {
        Line {
            files,
            ..Line::new(Kind::Question, text)
        }
    }

    /// Its text and its files, for a screen reader.
    pub fn words(&self) -> String {
        let parts = [Some(&self.text).filter(|text| !text.is_empty()), self.files.as_ref()];
        let parts: Vec<&str> = parts.into_iter().flatten().map(SharedString::as_ref).collect();
        parts.join("\n")
    }

    /// Whether the person wrote it.
    pub fn mine(&self) -> bool {
        self.kind == Kind::Question
    }
}

/// The lines of a chat. Each stored event is read once.
#[derive(Debug, Default)]
pub struct Lines {
    read: Seq,
    lines: Vec<(Seq, Line)>,
}

impl Lines {
    /// Reads the events that are new since the last call. A store that started over is read from its start.
    pub fn read(&mut self, events: &[StoredEvent]) {
        let last = events.last().map_or(Seq(0), |event| event.seq);
        if last < self.read {
            *self = Lines::default();
        }
        let new = events.partition_point(|event| event.seq <= self.read);
        for event in &events[new..] {
            self.add(event);
        }
        self.read = last;
    }

    pub fn iter(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().map(|(_, line)| line)
    }

    /// The person's last message: what "Try again" sends.
    pub fn last_question(&self) -> Option<&Line> {
        self.iter().filter(|line| line.mine()).last()
    }

    fn add(&mut self, stored: &StoredEvent) {
        let line = match Row::of(stored) {
            // Never empty: one without words has files, which the next event names.
            Row::Event(WbEvent::User { text, .. }) => {
                let question = Line::new(Kind::Question, text.clone());
                return self.lines.push((stored.seq, question));
            }
            // Gateway says after a message what came with it. A chat has no other notice.
            Row::Event(WbEvent::Notice { text, .. }) => {
                if let Some((_, line)) = self.lines.last_mut().filter(|(_, line)| line.mine()) {
                    line.files = Some(text.clone().into());
                }
                return;
            }
            // A sub-agent's text belongs to its tool call, which a chat does not show.
            Row::Event(WbEvent::Text { text, parent: None, .. }) => Line::new(Kind::Answer, text.clone()),
            Row::Event(WbEvent::Rewind { before, .. }) => {
                let before = u64::try_from(*before).unwrap_or_default();
                return self.lines.retain(|(seq, _)| seq.0 < before);
            }
            // A machine writes these as it met them, so they pass the same filter as any other server text.
            Row::Event(WbEvent::Error { text, .. }) => Line::new(Kind::Error, notice::failed_answer(Some(text))),
            // A turn that ends in an error says why at the transcript's foot. Once is enough.
            Row::Event(WbEvent::TurnEnd {
                status: TurnStatus::Error,
                ..
            }) => {
                self.lines.pop_if(|(_, line)| line.kind == Kind::Error);
                return;
            }
            Row::Event(_) => return,
            Row::Note(note) => Line::new(Kind::Note, note),
        };
        if !line.text.trim().is_empty() {
            self.lines.push((stored.seq, line));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn events(events: &[Value]) -> Vec<StoredEvent> {
        let stored = |(at, event): (usize, &Value)| {
            serde_json::from_value(json!({"seq": at + 1, "at": "2026-12-21T07:00:00Z", "event": event}))
                .expect("a stored event")
        };
        events.iter().enumerate().map(stored).collect()
    }

    fn shown(lines: &Lines) -> Vec<(Kind, String)> {
        lines.iter().map(|line| (line.kind, line.text.to_string())).collect()
    }

    #[test]
    fn a_chat_shows_words_and_says_what_it_cannot_show() {
        let mut lines = Lines::default();
        lines.read(&events(&[
            json!({"kind": "user", "text": "What is new?"}),
            json!({"kind": "turnStart", "turnId": "tu_1"}),
            json!({"kind": "text", "id": "m_1", "text": "Looking.", "parent": null}),
            json!({"kind": "text", "id": "m_2", "text": "A sub-agent's words", "parent": "call_1"}),
            json!({"kind": "text", "id": "m_3", "text": "  ", "parent": null}),
            json!({"kind": "hologram", "beam": 3}),
        ]));
        assert_eq!(
            shown(&lines),
            [
                (Kind::Question, "What is new?".to_owned()),
                (Kind::Answer, "Looking.".to_owned()),
                (Kind::Note, "This version of Nexus cannot show this step.".to_owned()),
            ]
        );
    }

    #[test]
    fn an_error_shows_in_plain_words_and_only_once() {
        let page = "API Error: 502 {\"type\":\"error\",\"message\":\"upstream\"}";
        let mut lines = Lines::default();
        let all = events(&[
            json!({"kind": "error", "text": "Claude Code stopped unexpectedly", "detail": "exit 1"}),
            json!({"kind": "user", "text": "Again"}),
            json!({"kind": "error", "text": page, "detail": null}),
            json!({"kind": "turnEnd", "turnId": "tu_1", "status": "error", "costUsd": null, "durationMs": 1, "error": page}),
        ]);
        let stopped = (Kind::Error, "Claude Code stopped unexpectedly.".to_owned());
        let again = (Kind::Question, "Again".to_owned());
        lines.read(&all[..3]);
        let plain = (Kind::Error, "Nexus couldn't finish this answer.".to_owned());
        assert_eq!(shown(&lines), [stopped.clone(), again.clone(), plain]);
        lines.read(&all);
        assert_eq!(shown(&lines), [stopped, again]);
    }

    #[test]
    fn a_rewind_takes_back_what_came_after_and_a_store_that_starts_over_reads_again() {
        let mut lines = Lines::default();
        let all = events(&[
            json!({"kind": "user", "text": "One"}),
            json!({"kind": "text", "id": "m_1", "text": "First", "parent": null}),
            json!({"kind": "user", "text": "Two"}),
            json!({"kind": "rewind", "before": 3}),
            json!({"kind": "user", "text": "Three"}),
        ]);
        lines.read(&all[..3]);
        assert_eq!(lines.last_question().map(|line| line.text.as_ref()), Some("Two"));
        lines.read(&all);
        let words: Vec<String> = shown(&lines).into_iter().map(|(_, text)| text).collect();
        assert_eq!(words, ["One", "First", "Three"]);
        lines.read(&all[..1]);
        assert_eq!(shown(&lines), [(Kind::Question, "One".to_owned())]);
    }
}
