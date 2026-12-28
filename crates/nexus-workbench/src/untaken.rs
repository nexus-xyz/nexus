//! The person's messages that a stop of Nexus kept from the agent.
//!
//! Nexus writes a message to the agent's input, and the agent reads it later: Claude Code when it has started, Codex when
//! its conversation is open, both at their next step for a message sent into a turn. A stop in between loses the
//! message, and the log looks as if the agent has it. So the next start asks what says that the agent took it:
//!
//! 1. The agent worked on the turn that the message started, or said that it read the message and worked after that.
//! 2. The agent's own transcript has the message. It is what a resumed agent knows. Claude Code says that it read a
//!    message some 60 ms before it writes it there, so an agent that only said so may know nothing of it.
//! 3. Without a transcript that Nexus can read, what the agent said is all there is. An agent that said nothing may still
//!    have the message ([`Took::Unknown`]): a stop does not wait for its last words, however Nexus stops.
//!
//! A message that the agent did not take is kept ([`crate::kept_line`]) and goes to it with the turn that resumes. One
//! that nobody can tell about waits for the person: Nexus never gives the agent the same message twice by itself.

use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Workbench;
use crate::event::{Cut, NoticeKind, SessionAgent, StoredEvent, TurnStatus, WbEvent};
use crate::store::ThreadRecord;
use crate::turn_results::message_turn_id;

/// The last events of a session that say what its last turn was given.
pub(crate) const TAIL: usize = 300;

/// A message of the person that was written to the agent.
#[derive(Debug, Clone, PartialEq)]
struct Given {
    seq: i64,
    /// When it was written at the earliest: when it was sent, or let go.
    at: i64,
    text: String,
    /// The agent said that it read it.
    read: bool,
    /// The agent worked on it.
    worked: bool,
    /// It waits for the person, and is not with the agent.
    kept: bool,
    /// A start after the stop kept it: the agent was given it before.
    given_before: bool,
}

impl Given {
    fn new(seq: i64, at: i64, text: &str) -> Self {
        Self {
            seq,
            at,
            text: text.to_owned(),
            read: false,
            worked: false,
            kept: false,
            given_before: false,
        }
    }
}

/// What began a turn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Opener {
    Message(i64),
    /// Nexus, another session, or the agent itself.
    #[default]
    Other,
}

#[derive(Debug, Clone, Default)]
struct Turn {
    id: String,
    start: i64,
    opener: Opener,
    /// The agent did something in it.
    worked: bool,
}

/// The turn that a stop of Nexus cut, when it is the last thing in a session's log.
#[derive(Debug)]
struct CutTurn {
    by: Cut,
    turn: Turn,
    given: Vec<Given>,
    /// It is the session's only turn.
    only: bool,
}

/// Whether the agent has a message.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Took {
    Yes,
    No,
    Unknown,
}

/// The agent's own record of the conversation.
#[derive(Debug, PartialEq)]
enum Transcript {
    /// The texts it was given and when, in milliseconds.
    Texts(Vec<(i64, String)>),
    /// This agent keeps one, and this conversation has none.
    Missing,
    /// Nexus cannot read this agent's.
    Unreadable,
}

/// What a session needs after the stop.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Untaken {
    /// The messages that the agent did not take, in the order of the log.
    pub(crate) lost: Vec<i64>,
    /// Those that nobody can tell about.
    pub(crate) unsure: Vec<i64>,
    /// The message that began the turn, when the agent did nothing in it: there is nothing to continue.
    pub(crate) opener: Option<i64>,
    /// The agent wrote nothing of the conversation, so it cannot open it again: it starts as a new one.
    pub(crate) unwritten: bool,
    /// Nobody can tell about [`Self::opener`]: it waits, and the turn does not go on by itself. An earlier start may have
    /// kept it already.
    pub(crate) stays: bool,
}

/// Work of the agent, by the log.
fn is_work(event: &WbEvent) -> bool {
    matches!(
        event,
        WbEvent::Text { .. }
            | WbEvent::Thinking { .. }
            | WbEvent::Tool { .. }
            | WbEvent::ToolResult { .. }
            | WbEvent::Approval { .. }
            | WbEvent::Task { .. }
    )
}

/// Reads the last turn of a session from `events`, its last ones. None unless a stop of Nexus cut it, with nothing since.
fn cut_turn(events: &[StoredEvent]) -> Option<CutTurn> {
    let mut given: Vec<Given> = Vec::new();
    // The person's messages with their last words, also those that `settle` took out.
    let mut said: HashMap<i64, String> = HashMap::new();
    let mut opener = Opener::Other;
    let mut open: Option<Turn> = None;
    // The turn that ended last, and the stop that cut it.
    let mut ended: Option<(Turn, TurnStatus)> = None;
    let mut cut = None;
    let mut turns = 0;
    for stored in events {
        match &stored.event {
            WbEvent::User { .. } | WbEvent::TurnStart { .. } => {
                if let Some((turn, _)) = ended.take() {
                    settle(&mut given, &turn, opener);
                }
                cut = None;
            }
            _ => {}
        }
        match &stored.event {
            WbEvent::User { text, from: None, .. } => {
                said.insert(stored.seq, text.clone());
                given.push(Given::new(stored.seq, stored.at, text));
                if open.is_none() {
                    opener = Opener::Message(stored.seq);
                }
            }
            WbEvent::User { .. } if open.is_none() => opener = Opener::Other,
            WbEvent::QueueEdit { seq, text } => {
                said.insert(*seq, text.clone());
                if let Some(message) = find(&mut given, *seq) {
                    message.text.clone_from(text);
                }
            }
            WbEvent::QueueNoticeHold { seq, held } => {
                if let Some(message) = find(&mut given, *seq) {
                    message.kept = *held;
                    message.given_before = *held && cut.is_some();
                    if !message.given_before {
                        (message.read, message.worked, message.at) = (false, false, stored.at);
                    }
                }
                if !held && open.is_none() {
                    opener = Opener::Message(*seq);
                }
            }
            WbEvent::QueueCancel { seq } | WbEvent::QueueDropped { seq } => given.retain(|message| message.seq != *seq),
            WbEvent::QueueDelivered { seq } => {
                if let Some(message) = find(&mut given, *seq) {
                    message.at = stored.at;
                } else if let Some(text) = said.get(seq) {
                    // It waited through more than one turn, and the agent gets it only now.
                    given.push(Given::new(*seq, stored.at, text));
                }
                if let Some(turn) = open.as_mut().filter(|turn| !turn.worked) {
                    turn.opener = Opener::Message(*seq);
                }
            }
            WbEvent::Read { seq } => {
                if let Some(message) = find(&mut given, *seq) {
                    message.read = true;
                }
            }
            WbEvent::TurnStart { turn_id } => {
                turns += 1;
                open = Some(Turn {
                    id: turn_id.clone(),
                    start: stored.seq,
                    opener: std::mem::take(&mut opener),
                    worked: false,
                });
            }
            WbEvent::TurnEnd { status, .. } => {
                ended = open.take().map(|turn| (turn, *status));
                opener = Opener::Other;
            }
            event if is_work(event) => {
                if let Some(turn) = &mut open {
                    turn.worked = true;
                    for message in &mut given {
                        message.worked |= message.read || turn.opener == Opener::Message(message.seq);
                    }
                }
            }
            event => match event.notice_kind() {
                Some(NoticeKind::Cut { by }) => cut = Some(by),
                Some(kind) if kind.resumed() => {
                    cut = None;
                    opener = Opener::Other;
                }
                _ => {}
            },
        }
    }
    let (mut turn, status) = ended?;
    if turn.opener == Opener::Other {
        // A message that waited begins its turn before the agent gets it, and only then says `QueueDelivered`. The
        // turn has its id from the message.
        let begins = |stored: &&StoredEvent| {
            matches!(stored.event, WbEvent::User { from: None, .. })
                && message_turn_id(&stored.thread_id, stored.seq) == turn.id
        };
        if let Some(message) = events.iter().rev().find(begins) {
            turn.opener = Opener::Message(message.seq);
        }
    }
    (status == TurnStatus::Interrupted).then_some(())?;
    Some(CutTurn {
        by: cut?,
        turn,
        given,
        only: turns == 1 && events.first().is_some_and(|event| event.seq == 1),
    })
}

fn find(given: &mut [Given], seq: i64) -> Option<&mut Given> {
    given.iter_mut().find(|message| message.seq == seq)
}

/// `turn` ended and the session went on: what began it is answered, or the person saw how it ended. What came before it
/// had a whole turn to be read. A message sent into it can still be on its way. So can `next`, which begins the turn after
/// it: an older message that waited goes only now.
fn settle(given: &mut Vec<Given>, turn: &Turn, next: Opener) {
    given.retain(|message| {
        message.kept
            || next == Opener::Message(message.seq)
            || !(message.read || message.seq < turn.start || turn.opener == Opener::Message(message.seq))
    });
}

/// Whether the agent has `message`, which it did not work on, by what is known after the stop. `started`: the
/// conversation was open once.
fn took(message: &Given, started: bool, transcript: &Transcript) -> Took {
    let words = message.text.trim();
    // An agent turns a command into other words, and a picture has none to look for.
    let named = !words.is_empty() && !words.starts_with('/');
    let has = |texts: &[(i64, String)]| texts.iter().any(|(at, text)| *at >= message.at && text.contains(words));
    match transcript {
        Transcript::Texts(texts) if named && has(texts) => Took::Yes,
        Transcript::Texts(_) if named => Took::No,
        // It said so and ended before its transcript was there.
        Transcript::Missing if message.read => Took::Unknown,
        _ if message.read => Took::Yes,
        _ if !started => Took::No,
        Transcript::Missing => Took::No,
        _ => Took::Unknown,
    }
}

/// What the stop kept from the agent of `record`'s session. `events`: its last ones. `owed`: the messages that the store
/// still owes the agent, which it was never given.
pub(crate) fn after_stop(
    workbench: &Workbench,
    record: &ThreadRecord,
    events: &[StoredEvent],
    owed: &[i64],
) -> Untaken {
    let Some(turn) = cut_turn(events) else {
        return Untaken::default();
    };
    let by = turn.by;
    judge(turn, owed, record.native_started, || {
        if by == Cut::Closed {
            // An agent that outlived Nexus may still read its input, until this start has ended it.
            crate::run_mark::wait_for_sweep();
        }
        transcript(workbench, record)
    })
}

/// [`after_stop`] for `cut`. `transcript` is read only when the log does not settle it.
fn judge(cut: CutTurn, owed: &[i64], started: bool, transcript: impl FnOnce() -> Transcript) -> Untaken {
    let CutTurn { turn, given, only, .. } = cut;
    let waits = |message: &Given| message.kept || owed.contains(&message.seq);
    let open: Vec<&Given> = given
        .iter()
        .filter(|message| (!waits(message) || message.given_before) && !message.worked)
        .collect();
    let mut found = Untaken::default();
    let mut missing = false;
    if !open.is_empty() {
        let transcript = transcript();
        missing = started && transcript == Transcript::Missing;
        for message in open {
            let took = took(message, started, &transcript);
            found.stays |= took == Took::Unknown && turn.opener == Opener::Message(message.seq);
            match took {
                _ if waits(message) => {}
                Took::Yes => {}
                Took::No => found.lost.push(message.seq),
                Took::Unknown => found.unsure.push(message.seq),
            }
        }
    }
    if let Opener::Message(seq) = turn.opener
        && !turn.worked
        && (found.lost.contains(&seq)
            || found.unsure.contains(&seq)
            || owed.contains(&seq)
            || given.iter().any(|message| message.seq == seq && waits(message)))
    {
        found.opener = Some(seq);
        found.unwritten = missing && only;
    }
    found
}

/// The agent's own record of `record`'s conversation.
fn transcript(workbench: &Workbench, record: &ThreadRecord) -> Transcript {
    let (agent, id) = (record.summary.agent, record.native_id.as_str());
    if !matches!(agent, SessionAgent::Claude | SessionAgent::Codex) {
        return Transcript::Unreadable;
    }
    let config = workbench.config();
    let env = |name: &str| std::env::var(name).ok();
    let home = env("HOME").or_else(|| env("USERPROFILE")).map(PathBuf::from);
    let home = home.unwrap_or_default();
    let Some(profile) = crate::accounts::profile_dir(agent, &home, &env) else {
        return Transcript::Unreadable;
    };
    let files = files(agent, &profile, &home, config.accounts.as_deref(), id);
    if files.is_empty() {
        return Transcript::Missing;
    }
    let mut texts = Vec::new();
    for file in files {
        match read_texts(&file) {
            Ok(found) => texts.extend(found),
            Err(error) => {
                eprintln!("nexus-workbench: could not read {}: {error}", file.display());
                return Transcript::Unreadable;
            }
        }
    }
    Transcript::Texts(texts)
}

/// The transcripts of conversation `id` in each of the person's profiles.
fn files(agent: SessionAgent, profile: &Path, home: &Path, accounts: Option<&Path>, id: &str) -> Vec<PathBuf> {
    if !crate::claude_transcripts::plain_id(id) {
        return Vec::new();
    }
    if agent == SessionAgent::Claude {
        let profiles = crate::claude_transcripts::profiles(profile, Some(home), accounts);
        return crate::claude_transcripts::found(&profiles, None, id);
    }
    let mut profiles = vec![profile.to_path_buf()];
    if let Some(root) = accounts {
        for account in crate::accounts::list(root, agent) {
            profiles.extend(crate::accounts::dir(root, agent, &account));
            profiles.extend(crate::accounts::linked(root, agent, &account));
        }
    }
    let rollouts = profiles.iter().filter_map(|home| nexus_local_agents::rollout(home, id));
    rollouts.collect()
}

/// The texts that the agent took in, from its transcript, with their times.
fn read_texts(file: &Path) -> std::io::Result<Vec<(i64, String)>> {
    let mut texts = Vec::new();
    for line in std::io::BufReader::new(std::fs::File::open(file)?).split(b'\n') {
        // The last line of a killed agent can be half a line.
        let Ok(row) = serde_json::from_slice::<Value>(&line?) else {
            continue;
        };
        if let Some(at) = row
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(crate::plans::rfc3339_ms)
            && let Some(input) = input(&row)
        {
            collect(input, &mut |text| texts.push((at, text.to_owned())));
        }
    }
    Ok(texts)
}

/// What a transcript's row says that the agent took in. Claude Code lists a message as `queue-operation` when it gets
/// it, which is before it takes it in, and one that joins a turn becomes an attachment.
fn input(row: &Value) -> Option<&Value> {
    match row.get("type").and_then(Value::as_str)? {
        "user" => row.pointer("/message/content"),
        "attachment"
            if row
                .pointer("/attachment/type")
                .is_some_and(|kind| kind == "queued_command") =>
        {
            row.pointer("/attachment/prompt")
        }
        "response_item" if row.pointer("/payload/role").is_some_and(|role| role == "user") => {
            row.pointer("/payload/content")
        }
        _ => None,
    }
}

fn collect(value: &Value, take: &mut impl FnMut(&str)) {
    match value {
        Value::String(text) => take(text),
        Value::Array(parts) => parts.iter().for_each(|part| collect(part, take)),
        Value::Object(part) => {
            if let Some(text) = part.get("text") {
                collect(text, take);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "untaken_tests.rs"]
mod tests;
