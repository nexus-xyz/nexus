//! Gateway's bot conversation contract: a custom bot keeps one long conversation, and each input (a person's message,
//! a trigger's event, a worker's end, a message from another bot) is one turn in it.
//!
//! Every route, body and field of that contract is named here, and only here, so a rename on Gateway's side changes
//! this file and its tests. Everything reads leniently: a Gateway that does not have the conversation sends none of
//! these fields, and the app then draws a bot's chat run by run, as before.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bots::one;
use crate::lenient::{lenient, objects, optional_object};
use crate::url::{search, segment};

/// Whether Gateway runs custom bots as one conversation for this sign-in (`features.botConversation` in
/// `GET /v1/tenants/me`). Gateway sends it only with the conversation on, the organization's cloud history on, and a
/// cloud image whose host takes bot turns; left out, the chat is drawn run by run.
pub fn served(account: &Value) -> bool {
    account.pointer("/features/botConversation").and_then(Value::as_bool) == Some(true)
}

/// `GET`: what computer `computer_id` must sign in to its Claude plan: its owner's bot conversations and plan workers
/// ([`SignIns`]). `claude` says it has a Claude cloud account to sign them in with. Gateway notes the computer as seen,
/// as a claim does, so plan workers may start while it is on; it changes nothing else. It answers 404 without the
/// conversation.
pub fn sign_ins(computer_id: &str, claude: bool) -> String {
    let agents = if claude { "claude-code" } else { "" };
    format!(
        "/v1/bots/plan/sign-ins{}",
        search(&[
            ("computerId", Some(computer_id.to_string())),
            ("agents", Some(agents.into()))
        ])
    )
}

/// `POST` [`SignInRequest`]: get bot `bot_id`'s conversation ready for this computer to sign in to the Claude plan.
/// Gateway reserves its machine and answers [`SignInAnswer`]. It never starts a turn.
pub fn sign_in(bot_id: &str) -> String {
    format!("{}/conversation/sign-in", one(bot_id))
}

/// `POST` [`SignedIn`]: this computer wrote the plan's sign-in on the conversation's machine.
pub fn signed_in(bot_id: &str) -> String {
    format!("{}/conversation/signed-in", one(bot_id))
}

/// `POST` [`WorkerSignedIn`]: this computer wrote the plan's sign-in on worker session `session_id`'s machine.
pub fn worker_signed_in(bot_id: &str, session_id: &str) -> String {
    format!("{}/workers/{}/signed-in", one(bot_id), segment(session_id))
}

/// `POST`: start a new conversation in bot session `session_id`. The next input begins it; nothing is removed.
pub fn fresh(bot_id: &str, session_id: &str) -> String {
    format!("{}/fresh", crate::bot_sessions::session(bot_id, session_id))
}

/// `POST`: stop run `run_id`, a turn that waits or works. Cancel (`bot_work::cancel_run`) only takes back one that waits.
pub fn stop_run(bot_id: &str, run_id: &str) -> String {
    format!("{}/runs/{}/stop", one(bot_id), segment(run_id))
}

/// `POST`: skip the waiting group run `run_id` is in: every waiting input from the same trigger.
pub fn skip_run(bot_id: &str, run_id: &str) -> String {
    format!("{}/runs/{}/skip", one(bot_id), segment(run_id))
}

/// The 409 code [`skip_run`] answers while another write holds the bot for a moment: try again.
pub const BOT_BUSY: &str = "bot_busy";

/// The body of [`sign_in`]: `{accountId}` only, and Gateway refuses any other field. `account_id` is the cloud account
/// the bot runs on here (`c_0` for the main one). The computer is not part of it: a sign-in is the owner's, whichever of
/// their apps sends it. The computer reports itself only through [`sign_ins`]' heartbeat.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRequest {
    pub account_id: String,
}

/// The body of [`signed_in`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedIn {
    pub generation: u32,
    pub machine_id: String,
    pub account_id: String,
}

/// The body of [`worker_signed_in`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerSignedIn {
    pub machine_id: String,
    pub account_id: String,
}

/// What [`sign_in`] answers: the conversation's generation and its machine, and the account Gateway took.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInAnswer {
    pub generation: u32,
    pub machine_id: String,
    pub account_id: String,
}

/// Read [`sign_in`]'s answer. None when it does not read.
pub fn read_sign_in(answer: &Value) -> Option<SignInAnswer> {
    crate::lenient::object::<SignInAnswer>(answer).filter(|answer| !answer.machine_id.is_empty())
}

/// What one sign-in is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInKind {
    /// A bot's conversation: sign in with [`sign_in`], then [`signed_in`].
    Generation,
    /// A plan worker Gateway reserved already: write its machine, then [`worker_signed_in`].
    Worker,
    #[default]
    #[serde(other)]
    Unknown,
}

/// One thing [`sign_ins`] asks this computer to sign in.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SignInEntry {
    #[serde(deserialize_with = "lenient")]
    pub kind: SignInKind,
    pub bot_id: String,
    pub generation: Option<u32>,
    pub worker_session_id: Option<String>,
    /// None for a conversation whose machine [`sign_in`] has not reserved yet.
    pub machine_id: Option<String>,
    pub account_id: Option<String>,
}

/// `GET` [`sign_ins`].
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SignIns {
    /// Gateway's `entries`.
    #[serde(rename = "entries", deserialize_with = "objects")]
    pub sign_ins: Vec<SignInEntry>,
    /// This sign-in has runs from before the conversation that wait for its plan: only then does the app claim them.
    pub legacy_waiting: bool,
}

/// Read `GET` [`sign_ins`]. An entry with no bot, or of a kind this client does not know, is dropped.
pub fn read_sign_ins(answer: &Value) -> SignIns {
    let mut read = crate::lenient::read::<SignIns>(answer);
    read.sign_ins
        .retain(|entry| !entry.bot_id.is_empty() && entry.kind != SignInKind::Unknown);
    read
}

/// A bot session's conversation, on a Gateway that has it. Each field reads on its own: one that is missing or does
/// not read takes its default, and the others still read.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Conversation {
    /// The current generation's session.
    #[serde(deserialize_with = "lenient")]
    pub session_id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub generation: u32,
    /// When the current generation began, in milliseconds since the epoch.
    #[serde(deserialize_with = "lenient")]
    pub started_at: Option<i64>,
    /// Its machine waits for the owner's computer to sign it in to the Claude plan.
    #[serde(deserialize_with = "lenient")]
    pub needs_sign_in: bool,
    /// A personal plan bot was signed in once, so every input is a turn of the conversation since. Others: true.
    #[serde(deserialize_with = "lenient")]
    pub enrolled: bool,
}

/// Why a run of a conversation bot ran on its own session instead of as a turn (`turn.legacyReason` on a card whose
/// turn is `per_run`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyReason {
    /// It carried an image, which a conversation turn does not take.
    Image,
    /// The conversation could not start.
    StartFailed,
    /// The bot's machine kept failing, so Gateway stopped making new ones for a while.
    GenerationChurn,
    /// A reason this app does not know yet.
    #[serde(other)]
    Other,
}

/// What started a turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnKind {
    /// A person's message.
    Message,
    /// A person pressed Run now.
    RunNow,
    /// A trigger's event.
    Event,
    /// A worker session the bot started ended.
    WorkerEnd,
    /// Another bot's message.
    BotMessage,
    #[default]
    #[serde(other)]
    Unknown,
}

impl TurnKind {
    /// A person's own input: it waits before the others, and the bot always answers it.
    pub fn by_person(self) -> bool {
        matches!(self, TurnKind::Message | TurnKind::RunNow)
    }
}

/// Where a turn stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Queued,
    Leased,
    Sending,
    /// The bot's machine took it: the bot works on it.
    Accepted,
    /// A Stop was asked and waits for the machine.
    Stopping,
    Done,
    Failed,
    Stopped,
    /// The machine never confirmed the Stop: part of the turn may have run.
    StoppedUncertain,
    Cancelled,
    FailedBeforeAccept,
    /// Not a turn: the run runs on its own session ([`Turn::legacy_reason`] says why).
    PerRun,
    #[default]
    #[serde(other)]
    Unknown,
}

impl TurnState {
    /// Stop is offered: the turn is on its way to the bot or with it. A leased turn is not yet: Gateway's stop route
    /// takes a turn that is sending or accepted.
    pub fn stoppable(self) -> bool {
        matches!(self, TurnState::Sending | TurnState::Accepted)
    }
}

/// What one event of a turn carried, as the bot read it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MemberEvent {
    /// `time`, `github`, `slack`, `linear`, `webhook`, `bot`, `manual` or `worker`.
    pub source: String,
    /// The event's own kind, such as `pull_request.opened`.
    pub kind: Option<String>,
    pub title: Option<String>,
    pub payload: Option<Value>,
}

/// One input a turn took: several when events from one trigger merged.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TurnMember {
    pub run_id: Option<String>,
    pub event_id: Option<String>,
    #[serde(deserialize_with = "optional_object")]
    pub event: Option<MemberEvent>,
}

/// A place the bot's answer went besides the chat, such as a Slack channel.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Posted {
    pub source: String,
    pub target: String,
    pub delivered_at: Option<String>,
}

/// The worker session a `worker_end` turn is about.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnWorker {
    pub session_id: String,
    /// The turn that started it.
    pub origin_run: String,
    #[serde(default)]
    pub title: Option<String>,
}

/// One turn of a bot's conversation, on the run card that stands for it. A run with no turn ran on its own session.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Turn {
    #[serde(deserialize_with = "lenient")]
    pub kind: TurnKind,
    /// Its generation's conversation session, where its events are.
    pub session_id: Option<String>,
    pub generation: u32,
    /// The number of the turn's own `user` event in that session, once the machine took it.
    pub start_event: Option<i64>,
    /// Its last event's number, once it ended. Both ends belong to the turn.
    pub end_event: Option<i64>,
    pub quiet: bool,
    pub quiet_reason: Option<String>,
    #[serde(deserialize_with = "objects")]
    pub members: Vec<TurnMember>,
    #[serde(deserialize_with = "objects")]
    pub posted: Vec<Posted>,
    /// A waiting input the person skipped.
    pub skipped: bool,
    #[serde(deserialize_with = "lenient")]
    pub state: TurnState,
    /// While it waits: its group (its first trigger), which Skip takes whole.
    pub group: Option<String>,
    #[serde(deserialize_with = "optional_object")]
    pub worker: Option<TurnWorker>,
    /// On a `per_run` card: why the run runs on its own session.
    #[serde(deserialize_with = "lenient")]
    pub legacy_reason: Option<LegacyReason>,
}

#[cfg(test)]
#[path = "bot_conversation_tests.rs"]
mod tests;
