//! Gateway's bot-mode session routes: the chat a person has with a bot, and the run cards it shows.
//!
//! A bot other than Nexus has exactly one session, like a direct message with a teammate; a person's Nexus has many.
//! A message in a session wakes a run, and each run shows as a card ([`RunCard`]): the run, the message that woke it,
//! and the sessions it started (its own, one per attempt, then its workers). Each path is named once here.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::bots::{BotRun, one};
use crate::lenient::objects;
use crate::url::segment;

/// `GET`: one bot's sessions, newest first ([`BotSessionList`]). `POST`: open one. For a bot other than Nexus this
/// answers its one session (200) or makes it (201); for Nexus it always makes a new one.
pub fn sessions(bot_id: &str) -> String {
    format!("{}/sessions", one(bot_id))
}

/// `GET`: one session with its run cards, newest first ([`BotSessionDetail`]).
pub fn session(bot_id: &str, session_id: &str) -> String {
    format!("{}/{}", sessions(bot_id), segment(session_id))
}

/// `POST` [`message_body`]: the @-mention. It queues a run and answers the run's card.
pub fn messages(bot_id: &str, session_id: &str) -> String {
    format!("{}/messages", session(bot_id, session_id))
}

/// The body of a message.
pub fn message_body(text: &str) -> Value {
    json!({ "text": text })
}

/// One bot-mode session.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BotSession {
    pub id: String,
    pub bot_id: String,
    pub title: Option<String>,
    /// Its conversation, on a Gateway that runs the bot as one ([`crate::bot_conversation`]).
    #[serde(deserialize_with = "crate::lenient::optional_object")]
    pub conversation: Option<crate::bot_conversation::Conversation>,
}

/// `GET /v1/bots/{id}/sessions`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct BotSessionList {
    #[serde(default, deserialize_with = "objects")]
    pub sessions: Vec<BotSession>,
}

/// What a session on a card is to its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRole {
    /// The run's own session, one per attempt.
    Run,
    /// A worker session the run started.
    Worker,
    #[serde(other)]
    Unknown,
}

/// One session a card links to.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CardSession {
    pub id: String,
    pub role: CardRole,
    #[serde(default)]
    pub attempt: Option<u32>,
    /// Who pays for this session. None from a Gateway that does not say.
    #[serde(default)]
    pub payer: Option<CardPayer>,
}

/// Who pays for a session a card links to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPayer {
    /// The owner's own agent plan.
    Plan,
    /// The organization's Nexus budget.
    Nexus,
    #[serde(other)]
    Unknown,
}

/// Why a run waits or stopped, as Gateway puts it on the card.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReason {
    pub code: RunReasonCode,
    /// With `PlanUsedUp`: when the allowance is back, in milliseconds since the epoch.
    #[serde(default)]
    pub until_ms: Option<i64>,
    /// With `BudgetLimit`: whose limit it is (`person`, `team`, `organization` or `product`).
    #[serde(default)]
    pub level: Option<String>,
    /// With `BudgetLimit`: the person's own limit, in micro-dollars.
    #[serde(default)]
    pub limit_micros: Option<i64>,
    /// With `StartFailed`: Gateway's code for why the session did not start, such as `cloud_capacity`.
    #[serde(default)]
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunReasonCode {
    /// The computer with the plan's sign-in is off.
    WaitingForComputer,
    /// No computer of the owner has the plan's sign-in.
    NoPlan,
    PlanUsedUp,
    /// A budget refused the run.
    BudgetLimit,
    /// Nexus's cloud account refused the machine, so the run failed without a retry.
    CloudUnavailable,
    /// The last attempt's session did not start; the run expired after its attempts.
    StartFailed,
    /// A conversation's turn: its machine never confirmed it got the input.
    DeliveryUncertain,
    /// A conversation's turn: the organization turned cloud history off while it waited or worked.
    HistoryOff,
    #[serde(other)]
    Unknown,
}

/// What woke a run: its trigger's kind, a message in a chat, another bot, or a person by hand. A value this client
/// does not know reads as `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunSource {
    /// A schedule.
    Time,
    Github,
    Slack,
    Linear,
    Webhook,
    /// An @-mention, or a message in the bot's chat.
    Mention,
    Chat,
    /// A message from another bot.
    Bot,
    /// Run now.
    Manual,
    #[serde(other)]
    Unknown,
}

/// A run as a chat shows it, and as the bot's runs list it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "CardWire")]
pub struct RunCard {
    pub run: BotRun,
    /// What woke it. None from a Gateway that does not say, or a value that does not read.
    pub source: Option<RunSource>,
    pub message: Option<String>,
    pub bot_session_id: Option<String>,
    pub sessions: Vec<CardSession>,
    /// Why the run waits or stopped. A reason that does not read is dropped.
    pub reason: Option<RunReason>,
    /// The conversation's turn this run stands for. None for a run that ran on its own session.
    pub turn: Option<crate::bot_conversation::Turn>,
    /// Why a conversation bot's run ran on its own session. None for a turn, and for a bot with no conversation.
    pub legacy_reason: Option<crate::bot_conversation::LegacyReason>,
}

/// A card as Gateway sends it. A run that runs on its own session has a `turn` too, in state `per_run`, with its
/// `legacyReason`: [`RunCard`] keeps that reason and no turn.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CardWire {
    #[serde(flatten)]
    run: BotRun,
    #[serde(default, deserialize_with = "crate::lenient::lenient")]
    source: Option<RunSource>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    bot_session_id: Option<String>,
    #[serde(default, deserialize_with = "objects")]
    sessions: Vec<CardSession>,
    #[serde(default, deserialize_with = "crate::lenient::optional_object")]
    reason: Option<RunReason>,
    #[serde(default, deserialize_with = "crate::lenient::optional_object")]
    turn: Option<crate::bot_conversation::Turn>,
}

impl From<CardWire> for RunCard {
    fn from(wire: CardWire) -> Self {
        use crate::bot_conversation::{LegacyReason, TurnState};
        let (turn, legacy_reason) = match wire.turn {
            Some(turn) if turn.state == TurnState::PerRun => {
                (None, Some(turn.legacy_reason.unwrap_or(LegacyReason::Other)))
            }
            turn => (turn, None),
        };
        RunCard {
            run: wire.run,
            source: wire.source,
            message: wire.message,
            bot_session_id: wire.bot_session_id,
            sessions: wire.sessions,
            reason: wire.reason,
            turn,
            legacy_reason,
        }
    }
}

/// `GET /v1/bots/{id}/sessions/{sessionId}`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct BotSessionDetail {
    #[serde(default)]
    pub session: BotSession,
    #[serde(default, deserialize_with = "objects")]
    pub runs: Vec<RunCard>,
}

/// Read one session (`POST /v1/bots/{id}/sessions` answers with it). None when it does not read.
pub fn read_session(answer: &Value) -> Option<BotSession> {
    crate::lenient::object::<BotSession>(answer).filter(|session| !session.id.is_empty())
}

/// Read `GET /v1/bots/{id}/sessions`: newest first. A session without an id is dropped.
pub fn read_sessions(answer: &Value) -> Vec<BotSession> {
    let mut sessions = crate::lenient::read::<BotSessionList>(answer).sessions;
    sessions.retain(|session| !session.id.is_empty());
    sessions
}

/// Read a card (`POST .../messages` answers with it). None when it does not read.
pub fn read_card(answer: &Value) -> Option<RunCard> {
    crate::lenient::object::<RunCard>(answer).filter(|card| !card.run.id.is_empty())
}

/// Read `GET /v1/bots/{id}/sessions/{sessionId}`.
pub fn read_detail(answer: &Value) -> BotSessionDetail {
    crate::lenient::read(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::BotRunStatus;

    #[test]
    fn each_path_is_under_its_bot() {
        assert_eq!(sessions("bot_1"), "/v1/bots/bot_1/sessions");
        assert_eq!(session("nexus", "bss_1"), "/v1/bots/nexus/sessions/bss_1");
        assert_eq!(messages("bot_1", "bss_1"), "/v1/bots/bot_1/sessions/bss_1/messages");
        assert_eq!(session("bot_1", "a/b"), "/v1/bots/bot_1/sessions/a%2Fb");
    }

    #[test]
    fn a_card_reads_with_its_sessions_and_drops_what_it_cannot_read() {
        let answer = json!({
            "id": "brun_1", "botId": "bot_1", "status": "done", "queuedAt": "2026-12-10T12:00:00Z",
            "outcomeLine": "fixed it", "message": "fix the build", "botSessionId": "bss_1",
            "sessions": [
                { "id": "cs_r", "role": "run", "attempt": 1 },
                { "id": "cs_w", "role": "worker" },
                { "id": "cs_x", "role": "later" },
                "not an object"
            ]
        });
        let card = read_card(&answer).expect("a card");
        assert_eq!(card.run.status, BotRunStatus::Done);
        assert_eq!(card.run.outcome_line.as_deref(), Some("fixed it"));
        assert_eq!(card.message.as_deref(), Some("fix the build"));
        assert_eq!(
            card.sessions
                .iter()
                .map(|s| (s.id.as_str(), s.role))
                .collect::<Vec<_>>(),
            [
                ("cs_r", CardRole::Run),
                ("cs_w", CardRole::Worker),
                ("cs_x", CardRole::Unknown)
            ]
        );
        assert_eq!(read_card(&json!({ "status": "done" })), None);
        assert_eq!(read_detail(&json!("nope")).runs, Vec::new());
        assert_eq!(
            read_session(&json!({ "id": "bss_1", "kind": "bot", "botId": "bot_1" })).map(|session| session.id),
            Some("bss_1".into())
        );
    }
}
