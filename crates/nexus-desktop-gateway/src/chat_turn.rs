//! One turn of a chat, as the core protocol tells it, in the parts a chat shows: the question, the answer so far, the
//! page it wrote and the web pages it read.

use nexus_desktop_core::chat::{WebSource, web_sources};
use nexus_protocol::session::{EventBody, StoredEvent};
use nexus_protocol::turns::TurnState;
use nexus_protocol::wire::Seq;
use nexus_session_store::SessionStore;
use nexus_session_types::event::WbEvent;
use serde_json::{Value, json};

use crate::model::PageBlock;

/// How a turn ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Answered,
    /// A person stopped it. What it said stays.
    Stopped,
    /// Why, in plain words.
    Failed(String),
}

/// What a turn does that takes a while and says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    WritingPage,
    SearchingWeb,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChatTurn {
    pub question: String,
    /// The answer so far, as Markdown.
    pub answer: String,
    /// The page it wrote. The server tells of it once the answer is whole.
    pub page: Option<PageBlock>,
    pub sources: Vec<WebSource>,
    /// The tool that runs, and where it began. Text that comes after it means that it ended: a delta has no place in
    /// the log, so whoever takes the deltas knows.
    pub doing: Option<(Seq, Doing)>,
    /// None: it runs.
    pub end: Option<End>,
}

impl ChatTurn {
    /// Turn `id` in `store`. None: the store does not have its start. The cost grows with the turn, not with the chat.
    pub fn read(store: &SessionStore, id: &str) -> Option<ChatTurn> {
        let span = store.turns().iter().rev().find(|span| span.id == id)?;
        let events = store.events();
        let start = events.partition_point(|stored| stored.seq < span.first);
        let after = events.partition_point(|stored| span.last.is_none_or(|last| stored.seq <= last));
        // The server writes a question, then its turn's start.
        let question = events[..start].last().and_then(asked).unwrap_or_default();
        let mut turn = ChatTurn {
            question: question.to_owned(),
            ..ChatTurn::default()
        };
        let mut calls: Vec<(&str, &str, &Value)> = Vec::new();
        for stored in &events[start..after] {
            let EventBody::Known(event) = &stored.event else {
                continue;
            };
            match &**event {
                WbEvent::Text { text, parent: None, .. } => {
                    turn.doing = None;
                    turn.say(text);
                }
                WbEvent::Tool { id, name, input, .. } => {
                    // It can come twice: when it starts, then with its whole input.
                    if !calls.iter().any(|(call, ..)| call == id) {
                        turn.doing = doing(name).map(|doing| (stored.seq, doing));
                    }
                    calls.push((id, name, input));
                }
                WbEvent::ToolResult { id, output, .. } => {
                    turn.doing = None;
                    if let Some((_, name, input)) = calls.iter().rev().find(|(call, ..)| call == id) {
                        turn.used(name, input, output);
                    }
                }
                _ => {}
            }
        }
        if span.last.is_none() {
            for partial in store.partials().iter().filter(|partial| partial.parent.is_none()) {
                turn.say(&partial.text);
            }
        }
        if span.last.is_some() {
            turn.doing = None;
        }
        turn.end = match span.state {
            TurnState::Queued | TurnState::Running | TurnState::Other(_) => None,
            TurnState::Done => Some(End::Answered),
            TurnState::Interrupted => Some(End::Stopped),
            TurnState::Failed => Some(End::Failed(nexus_desktop_protocol::words::failed_answer(
                span.error.as_deref(),
            ))),
        };
        Some(turn)
    }

    fn say(&mut self, text: &str) {
        if !self.answer.is_empty() && !text.is_empty() {
            self.answer.push_str("\n\n");
        }
        self.answer.push_str(text);
    }

    /// What a tool brought, back in the shape of a message's own fields, so one place reads both.
    fn used(&mut self, tool: &str, input: &Value, output: &str) {
        match tool {
            "write_page" | "edit_page" => {
                let Ok(Value::Object(mut page)) = serde_json::from_str(output) else {
                    return;
                };
                for field in ["title", "format"] {
                    if let Some(value) = input.get(field) {
                        page.insert(field.into(), value.clone());
                    }
                }
                self.page = PageBlock::from_message(&json!({ "page": page })).or(self.page.take());
            }
            // Two lines for each web page: its title and its address. An empty line is between two of them.
            "web_search" => {
                let found = output.split("\n\n").filter_map(|page| page.split_once('\n'));
                let sources: Vec<Value> = found
                    .map(|(title, url)| json!({"title": title, "url": url.trim(), "query": input["query"]}))
                    .collect();
                self.sources.extend(web_sources(&json!({ "sources": sources })));
            }
            _ => {}
        }
    }
}

fn doing(tool: &str) -> Option<Doing> {
    match tool {
        "write_page" | "edit_page" => Some(Doing::WritingPage),
        "web_search" => Some(Doing::SearchingWeb),
        _ => None,
    }
}

fn asked(stored: &StoredEvent) -> Option<&str> {
    match &stored.event {
        EventBody::Known(event) => match &**event {
            WbEvent::User { text, .. } => Some(text),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use nexus_protocol::session::SessionPush;

    use super::*;

    fn push(store: &mut SessionStore, name: &str, payload: Value) {
        let push = json!({"event": name, "sub": 1, "payload": payload});
        let push = SessionPush::read(serde_json::from_value(push).expect("a push"));
        store.apply(push.expect("its payload").expect("a known push"));
    }

    fn add(store: &mut SessionStore, events: &[Value]) {
        let from = store.after().0 + 1;
        let stored = |(at, event): (u64, &Value)| json!({"seq": at, "at": "2026-12-22T07:00:00Z", "event": event});
        let events: Vec<Value> = (from..).zip(events).map(stored).collect();
        push(store, "sessionEvents", json!({"session": "chs_1", "events": events}));
    }

    fn live(store: &mut SessionStore) {
        let head = store.after();
        let live = json!({"session": "chs_1", "head": head, "partials": [], "prompts": [], "turn": null});
        push(store, "sessionLive", live);
    }

    #[test]
    fn a_turn_grows_then_ends_with_what_it_brought() {
        let mut store = SessionStore::new("chs_1");
        add(
            &mut store,
            &[
                json!({"kind": "user", "text": "Before"}),
                json!({"kind": "turnStart", "turnId": "tu_0"}),
                json!({"kind": "text", "id": "m_0", "text": "Old answer", "parent": null}),
                json!({"kind": "turnEnd", "turnId": "tu_0", "status": "completed", "costUsd": null, "durationMs": 1, "error": null}),
                json!({"kind": "user", "text": "Find two and write a page"}),
                json!({"kind": "turnStart", "turnId": "tu_1"}),
            ],
        );
        live(&mut store);
        let delta = json!({"id": "tu_1:text", "text": "Here", "offset": 0});
        push(&mut store, "sessionDelta", json!({"session": "chs_1", "delta": delta}));
        let turn = ChatTurn::read(&store, "tu_1").expect("the turn");
        assert_eq!(turn.question, "Find two and write a page");
        assert_eq!((turn.answer.as_str(), &turn.end), ("Here", &None));
        let found = "Rust\nhttps://rust-lang.org\n\nCargo\nhttps://doc.rust-lang.org/cargo";
        add(
            &mut store,
            &[
                json!({"kind": "tool", "id": "t_0", "name": "web_search", "input": {"query": "rust"}, "parent": null}),
                json!({"kind": "toolResult", "id": "t_0", "output": found, "isError": false, "truncated": true}),
                json!({"kind": "tool", "id": "t_1", "name": "write_page", "input": {"title": "Two", "format": "md"}, "parent": null}),
                json!({"kind": "toolResult", "id": "t_1", "output": r#"{"pageId":"pg_1","version":2}"#, "isError": false, "truncated": false}),
                json!({"kind": "text", "id": "tu_1:text", "text": "Here they are.", "parent": null}),
                json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": 0.1, "durationMs": 1, "error": null}),
            ],
        );
        let turn = ChatTurn::read(&store, "tu_1").expect("the turn");
        assert_eq!(
            (turn.answer.as_str(), &turn.end),
            ("Here they are.", &Some(End::Answered))
        );
        let page = turn.page.expect("the page");
        assert_eq!(
            (page.page_id.as_str(), page.version, page.title.as_str()),
            ("pg_1", 2, "Two")
        );
        let urls: Vec<&str> = turn.sources.iter().map(|source| source.url.as_str()).collect();
        assert_eq!(urls, ["https://rust-lang.org", "https://doc.rust-lang.org/cargo"]);
        assert_eq!(turn.sources[1].query, "rust");
        assert_eq!(ChatTurn::read(&store, "tu_9"), None);
    }

    #[test]
    fn a_tool_shows_while_it_runs_and_its_later_event_counts() {
        let mut store = SessionStore::new("chs_1");
        let read = |store: &SessionStore| ChatTurn::read(store, "tu_1").expect("the turn");
        let tool =
            |input: Value| json!({"kind": "tool", "id": "t_1", "name": "write_page", "input": input, "parent": null});
        add(
            &mut store,
            &[
                json!({"kind": "user", "text": "Write a page"}),
                json!({"kind": "turnStart", "turnId": "tu_1"}),
                tool(json!({})),
            ],
        );
        let writing = Some((Seq(3), Doing::WritingPage));
        assert_eq!(read(&store).doing, writing);
        add(&mut store, &[tool(json!({"title": "Two", "format": "md"}))]);
        assert_eq!(read(&store).doing, writing);
        add(
            &mut store,
            &[
                json!({"kind": "toolResult", "id": "t_1", "output": r#"{"pageId":"pg_1","version":1}"#, "isError": false, "truncated": false}),
            ],
        );
        let turn = read(&store);
        assert_eq!((turn.doing, turn.page.expect("the page").title.as_str()), (None, "Two"));
    }

    #[test]
    fn a_failed_turn_says_why_in_plain_words_and_a_stopped_one_keeps_what_it_said() {
        let mut store = SessionStore::new("chs_1");
        let end = |id: &str, status: &str, error: Value| json!({"kind": "turnEnd", "turnId": id, "status": status, "costUsd": null, "durationMs": 1, "error": error});
        add(
            &mut store,
            &[
                json!({"kind": "user", "text": "One"}),
                json!({"kind": "turnStart", "turnId": "tu_1"}),
                end("tu_1", "error", json!("{\"error\": \"upstream\"}")),
                json!({"kind": "user", "text": "Two"}),
                json!({"kind": "turnStart", "turnId": "tu_2"}),
                json!({"kind": "text", "id": "tu_2:text", "text": "Half an", "parent": null}),
                end("tu_2", "interrupted", Value::Null),
            ],
        );
        let failed = ChatTurn::read(&store, "tu_1").expect("the turn");
        assert_eq!(
            failed.end,
            Some(End::Failed("Nexus couldn't finish this answer.".into()))
        );
        let stopped = ChatTurn::read(&store, "tu_2").expect("the turn");
        assert_eq!((stopped.answer.as_str(), stopped.end), ("Half an", Some(End::Stopped)));
    }
}
