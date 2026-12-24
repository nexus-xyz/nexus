//! What a Code session's stored events and open prompts say, in the blocks Desktop's transcript draws
//! (`nexus_desktop_transcript::read`).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use nexus_desktop_transcript::agent_questions::QUESTION_TOOL;
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::permission_input::input_summary;
use nexus_desktop_transcript::prompts::permission::Choices;
use nexus_desktop_transcript::read;
use nexus_protocol::session::StoredEvent;
use nexus_protocol::turns::{Decision, OpenPrompt, PromptKind};
use nexus_protocol::wire::Seq;
use nexus_session_types::event::{SessionAgent, WbEvent};
use nexus_view_models::millis;
use nexus_view_models::session::Row;
use serde_json::Value;

use crate::lines::{Kind, Line};

/// The transcript, as the stored events tell it.
#[derive(Default)]
pub struct Log {
    pub blocks: Vec<Block>,
    /// The event each block comes from: what names its row as more arrive.
    pub starts: Vec<i64>,
    /// When the agent read each message.
    pub reads: BTreeMap<i64, i64>,
    /// The messages that wait for the turn that runs, each with its event.
    pub queued: Vec<(i64, String)>,
}

impl Log {
    /// Whether one of the agent's steps, or its turn, ended after `seq`: the session's files may be others now.
    pub fn worked(events: &[StoredEvent], seq: Seq) -> bool {
        let new = events.iter().rev().take_while(|stored| stored.seq > seq);
        new.map(Row::of)
            .any(|row| matches!(row, Row::Event(WbEvent::ToolResult { .. } | WbEvent::TurnEnd { .. })))
    }

    pub fn read(events: &[StoredEvent], agent: Option<SessionAgent>) -> Log {
        let events: Vec<(i64, i64, WbEvent)> = events
            .iter()
            .map(|stored| {
                let event = match Row::of(stored) {
                    Row::Event(event) => event.clone(),
                    // A step that cannot show says so in its place.
                    Row::Note(text) => WbEvent::Notice { text, kind: None },
                };
                let seq = i64::try_from(stored.seq.0).unwrap_or(i64::MAX);
                (seq, millis(&stored.at), event)
            })
            .collect();
        let reads = read::reads(&events);
        let (blocks, starts, _) = read::read_blocks_for_agent(events, true, agent);
        let queued = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Queued { seq, text } => Some((*seq, text.clone())),
                _ => None,
            })
            .collect();
        Log {
            blocks,
            starts,
            reads,
            queued,
        }
    }

    /// Where the turn that runs begins: the first block after the last turn that ended.
    pub fn after_last_turn(&self) -> usize {
        let ended = self
            .blocks
            .iter()
            .rposition(|block| matches!(block, Block::Turn { .. }));
        ended.map_or(0, |at| at + 1)
    }

    /// The transcript as text, for screen readers and the browser's find.
    pub fn lines(&self) -> Vec<Line> {
        let line = |(mine, text)| Line::new(if mine { Kind::Question } else { Kind::Answer }, text);
        self.blocks
            .iter()
            .filter_map(|block| said(block.inner()))
            .map(line)
            .collect()
    }
}

/// A block's words, and whether the person wrote them.
fn said(block: &Block) -> Option<(bool, String)> {
    let line = |text: &str| Some((false, text.to_owned()));
    let with = |first: &str, rest: Option<&str>| match rest.filter(|rest| !rest.is_empty()) {
        Some(rest) => Some((false, format!("{first}: {rest}"))),
        None => line(first),
    };
    match block {
        Block::User { text, from, .. } => Some((from.is_none(), text.clone())),
        Block::Text(text) => line(text),
        Block::Tool {
            name, summary, error, ..
        } => {
            let step = format!("{name} {summary}");
            match error {
                Some(error) => with(&format!("{} failed", step.trim_end()), Some(error)),
                None => line(step.trim_end()),
            }
        }
        Block::Agent(agent) => with("Sub-agent", Some(&agent.title)),
        Block::Error(error, detail) => with(error, detail.as_deref()),
        Block::Notice(text) => line(text),
        Block::Inbox(message) => Some((false, message.text.clone())),
        _ => None,
    }
}

/// What a session waits for the person to answer.
#[derive(Default, Clone, PartialEq)]
pub struct Asks {
    /// One [`Block::Approval`] for each open prompt, in the order they opened.
    pub blocks: Vec<Block>,
    choices: BTreeMap<String, Choices>,
}

impl Asks {
    /// The open prompts, each with what its event says of it. The server's list says which are open: another app may
    /// have answered one. A `ui` prompt waits for an app that can do its tool, so this app does not show it.
    pub fn of(blocks: &[Block], prompts: &[OpenPrompt]) -> Asks {
        let mut asks = Asks::default();
        for prompt in prompts.iter().filter(|prompt| prompt.kind != PromptKind::Ui) {
            let told = blocks.iter().map(Block::inner).find(|block| {
                matches!(block, Block::Approval { request_id, answer: None, .. } if *request_id == prompt.request_id)
            });
            asks.blocks.push(told.cloned().unwrap_or_else(|| short(prompt)));
            let takes = |decision| prompt.options.iter().any(|option| option.decision == decision);
            asks.choices.insert(
                prompt.request_id.clone(),
                Choices {
                    allow: told.is_some() && takes(Decision::Allow),
                    session: told.is_some() && takes(Decision::AllowSession),
                    deny: takes(Decision::Deny),
                },
            );
        }
        asks
    }

    /// Whether the server lists this request as open.
    pub fn has(&self, request: &str) -> bool {
        self.choices.contains_key(request)
    }

    /// The requests with no answer from here yet.
    pub fn without(mut self, answered: &HashSet<String>) -> Asks {
        let waits = |ask: &Block| match ask {
            Block::Approval { request_id, .. } => !answered.contains(request_id),
            _ => true,
        };
        self.blocks.retain(waits);
        self
    }

    /// The answers the agent takes for a request.
    pub fn choices(&self, request: &str) -> Choices {
        let none = Choices {
            allow: false,
            session: false,
            deny: false,
        };
        self.choices.get(request).copied().unwrap_or(none)
    }
}

pub(super) fn collapsed_approval_summary<'a>(
    agent: SessionAgent,
    tool: &str,
    input: &Value,
    summary: &'a str,
) -> Cow<'a, str> {
    if matches!(tool, "Bash" | "exec_command") {
        Cow::Owned(input_summary(Some(agent), tool, input))
    } else {
        Cow::Borrowed(summary)
    }
}

/// A prompt whose event is not here, such as one too large to send: only its one line is known.
fn short(prompt: &OpenPrompt) -> Block {
    Block::Approval {
        request_id: prompt.request_id.clone(),
        tool: match prompt.kind {
            PromptKind::Question => QUESTION_TOOL.to_owned(),
            _ => "a tool".to_owned(),
        },
        summary: prompt.summary.clone(),
        description: (prompt.kind != PromptKind::Question).then(|| {
            "Nexus has not loaded the full request. If it does not load, open this session in Desktop to review it."
                .into()
        }),
        input: Value::String(prompt.summary.clone()),
        suggestions: Vec::new(),
        answer: None,
        review: Default::default(),
        moved: false,
        message: None,
    }
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
