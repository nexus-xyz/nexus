//! One app's watch of a session, as the core protocol sends it (docs/protocol, "One session"): the log's events in
//! pages, then the live state, then each new event and the streamed text.
//!
//! The text is the agent's own, before the "Show replies" filter. A feed keeps what it sent of each message and works
//! out what comes next from the text now. So a slow app gets fewer and longer pieces, and never misses an event.

use std::collections::HashMap;

use nexus_protocol::facts::TextKind;
use nexus_protocol::parts::{Part, Range};
use nexus_protocol::requests::SessionRequests;
use nexus_protocol::session::{Delta, QueuedMessage, SessionLive, StoredEvent};
use nexus_protocol::turns::Turn;
use nexus_protocol::wire::Seq;

use crate::draft_boundary::DraftKey;
use crate::event::WbEvent;
use crate::session_asks::Asks;
use crate::session_rows::{PageError, PageSize, current_turn, last_part, read_page};
use crate::store::ThreadRecord;
use crate::stream_snapshot::Message;
use crate::waiting_words::WaitingWords;
use crate::{Result, Sent, Workbench, delta_suffix};

/// Something changed that a watch may have to tell its app ([`crate::Host::moved`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moved {
    /// The session's row or log, or the session was deleted.
    Session(String),
    /// The session's streamed text.
    Text(String),
    /// The projects, or that a clone started or ended.
    Projects,
    /// How far a clone is. git says it many times a second.
    Clone,
    /// Which sessions this computer shows.
    Every,
}

/// What a feed sends next.
#[derive(Debug, Clone, PartialEq)]
pub enum Feed {
    Events(Vec<StoredEvent>),
    Live(Box<SessionLive>),
    /// The messages that wait changed: all of them now.
    Queue(Vec<QueuedMessage>),
    /// What the agent asks for or can have undone changed: all of it now.
    Requests(SessionRequests),
    Deltas(Vec<Delta>),
    /// The app has everything.
    Nothing,
    /// The session was deleted.
    Deleted,
    /// This computer shows the session no more: its organization or its person changed.
    Hidden,
}

/// Where one watch of a session stands.
pub struct SessionFeed {
    thread_id: String,
    /// The last event sent.
    after: u64,
    /// The text sent of each message that still streams.
    sent: HashMap<DraftKey, Sent>,
    /// The messages that wait, as the app knows them.
    waiting: WaitingWords,
    /// What the agent asks the person for, as the app knows it.
    asks: Asks,
    /// The app has the live state.
    live: bool,
}

/// Coherent state after the last stored event.
struct Now {
    head: u64,
    messages: Vec<Message>,
    live: Option<(Vec<nexus_protocol::turns::OpenPrompt>, Option<Turn>)>,
}

impl SessionFeed {
    fn new(thread_id: &str, after: u64) -> Self {
        SessionFeed {
            thread_id: thread_id.to_owned(),
            after,
            sent: HashMap::new(),
            waiting: WaitingWords::default(),
            asks: Asks::default(),
            live: false,
        }
    }

    pub fn session(&self) -> &str {
        &self.thread_id
    }

    /// Reads what to send now. After anything but [`Feed::Nothing`] there can be more. Without `text`, streamed text
    /// waits for a later call.
    pub fn next(&mut self, workbench: &Workbench, text: bool) -> std::result::Result<Feed, PageError> {
        loop {
            let Some(record) = workbench.reader().thread(&self.thread_id)? else {
                return Ok(Feed::Deleted);
            };
            if !workbench.emits_scope(&record.scope) {
                return Ok(Feed::Hidden);
            }
            let page = read_page(workbench.reader(), &self.thread_id, self.after, PageSize::default())?;
            if let Some(last) = page.events.last() {
                self.after = last.seq.0;
                self.forget_finished(&page.events);
                return Ok(Feed::Events(page.events));
            }
            // Before the log's head: a message that leaves the line after this moves the session, and is read again.
            let line = workbench.waiting_line(&self.thread_id);
            let asks = workbench.session_asks(&self.thread_id);
            let now = workbench.after_the_log(&record, !self.live)?;
            // An event was stored between the two reads: it goes before the text that follows it.
            if now.head > self.after {
                continue;
            }
            let queue_moved = self.waiting.update(workbench, &self.thread_id, now.head, line)?;
            return Ok(self.say(now, queue_moved, asks, text));
        }
    }

    fn say(&mut self, now: Now, queue_moved: bool, asks: Asks, text: bool) -> Feed {
        if let Some((prompts, turn)) = now.live {
            self.asks = asks.clone();
            self.live = true;
            return Feed::Live(Box::new(SessionLive {
                session: self.thread_id.clone(),
                head: Seq(now.head),
                partials: self.deltas(now.messages),
                prompts,
                turn,
                queue: Some(self.waiting.said.clone()),
                requests: Some(asks.requests),
                actions: Some(asks.actions),
            }));
        }
        if queue_moved {
            return Feed::Queue(self.waiting.said.clone());
        }
        if asks != self.asks {
            self.asks = asks.clone();
            return Feed::Requests(SessionRequests {
                session: self.thread_id.clone(),
                requests: asks.requests,
                actions: asks.actions,
            });
        }
        if !text {
            return Feed::Nothing;
        }
        match self.deltas(now.messages) {
            deltas if deltas.is_empty() => Feed::Nothing,
            deltas => Feed::Deltas(deltas),
        }
    }

    /// A message's final event replaces its text, so the app hears nothing more of that text.
    fn forget_finished(&mut self, events: &[StoredEvent]) {
        for event in events {
            if let nexus_protocol::session::EventBody::Known(event) = &event.event
                && let WbEvent::Text { id, parent, .. } = event.as_ref()
            {
                self.sent.remove(&(id.clone(), parent.clone()));
            }
        }
    }

    /// What the app misses of `messages`, the text that streams now.
    fn deltas(&mut self, messages: Vec<Message>) -> Vec<Delta> {
        let messages: Vec<Message> = messages
            .into_iter()
            .filter(|message| !message.text.is_empty())
            .collect();
        let streams = |key: &DraftKey| {
            messages
                .iter()
                .any(|message| message.id == key.0 && message.parent == key.1)
        };
        let mut deltas = Vec::new();
        // The agent took the text back, or the turn ended before its final event.
        self.sent.retain(|key, _| {
            let streams = streams(key);
            if !streams {
                deltas.push(Delta {
                    id: key.0.clone(),
                    text: String::new(),
                    offset: None,
                    parent: key.1.clone(),
                    kind: Some(TextKind::Text),
                });
            }
            streams
        });
        for Message { id, parent, text } in messages {
            let same = self.sent.get(&(id.clone(), parent.clone()));
            if same.is_some_and(|sent| sent.text == text) {
                continue;
            }
            let (text, offset) = delta_suffix(&mut self.sent, &id, &parent, text);
            deltas.push(Delta {
                id,
                text,
                offset: offset.map(|units| u32::try_from(units).unwrap_or(u32::MAX)),
                parent,
                // An agent's thinking does not stream here: it comes whole.
                kind: Some(TextKind::Text),
            });
        }
        deltas
    }
}

impl Workbench {
    /// A watch of session `thread_id` for an app that has its events up to `after`, and the session's last event now.
    /// None: this computer shows no such session.
    pub fn feed_session(
        &self,
        thread_id: &str,
        after: u64,
    ) -> std::result::Result<Option<(SessionFeed, Seq)>, PageError> {
        if !self.holds_session(thread_id)? {
            return Ok(None);
        }
        let head = self.reader().latest_event_seq(thread_id)?;
        if i64::try_from(after).unwrap_or(i64::MAX) > head {
            return Err(PageError::Ahead(head));
        }
        Ok(Some((SessionFeed::new(thread_id, after), Seq(head.unsigned_abs()))))
    }

    /// A watch that starts with the session's last turns, where that part starts, and the session's last event now.
    /// None: this computer shows no such session.
    pub fn feed_last_part(
        &self,
        thread_id: &str,
        range: &Range,
    ) -> std::result::Result<Option<(SessionFeed, Part, Seq)>, PageError> {
        if !self.holds_session(thread_id)? {
            return Ok(None);
        }
        let (part, head) = last_part(self.reader(), thread_id, range)?;
        Ok(Some((SessionFeed::new(thread_id, part.first.0 - 1), part, head)))
    }

    /// The live state after the session's last event. The store is locked first, then the running agents, then the
    /// text, as every writer does ([`crate::stream_snapshot`]): no text here is older than its final event.
    fn after_the_log(&self, record: &ThreadRecord, live: bool) -> Result<Now> {
        let thread_id = &record.summary.id;
        let _store = self.store();
        let head = self.reader().latest_event_seq(thread_id)?.unsigned_abs();
        let live = match live {
            true => Some((
                self.answerable_prompts(record)?,
                current_turn(self.reader(), thread_id)?,
            )),
            false => None,
        };
        let running = self.inner.live.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let messages = running
            .get(thread_id)
            .filter(|run| run.scope == record.scope)
            .map(|run| {
                run.partial
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .messages()
            })
            .unwrap_or_default();
        Ok(Now { head, messages, live })
    }

    pub(crate) fn text_moved(&self, thread_id: &str) {
        self.inner.host.moved(Moved::Text(thread_id.to_owned()));
    }
}
