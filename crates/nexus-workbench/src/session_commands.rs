//! The core protocol's commands on a session (docs/protocol, "Turns and prompts"), over the handlers every app uses.
//! They take the protocol's arguments: a turn's id where [`Api`] takes a `seq`, and an attachment's id for a file.
//! The caller checks that its client may see the session.

use std::collections::BTreeMap;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::args::{
    AnswerSessionPromptArgs, ChangeQueuedMessageArgs, ConfigureSessionArgs, MessageDelivery, QueueChange,
    SendSessionMessageAnswer, SendSessionMessageArgs, UpdateSessionArgs, UploadAttachmentArgs,
};
use nexus_protocol::prompt_events::{always_suggestion, question_name, session_suggestion, unfit_answers};
use nexus_protocol::related::{
    FinishSessionAnswer, RelatedStart, SessionFinish, SessionMerge, SessionMergeKind, StartFromSessionArgs,
};
use nexus_protocol::requests::{SessionRequestAnswer, StartPlace};
use nexus_protocol::session::EventBody;
use nexus_protocol::turns::{Decision as Asked, PromptKind};
use nexus_protocol::wire::{Seq, Time};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::api::{Api, UpdateArgs, blocking};
use crate::app_actions;
use crate::attachments::{self, About, FileInput};
use crate::driver::Protocol;
use crate::event::{Decision, Image, SessionAgent, Via, WbEvent};
use crate::harness::harness;
use crate::late_answer;
use crate::linked::cloud::Location;
use crate::linked::merge::MergeOutcome;
use crate::session_choice::{self, Preference};
use crate::turn_results::message_turn_id;
use crate::{
    ForkSubscription, IMAGE_TYPES, MAX_IMAGE_BYTES, REQUEST_GONE, Result, Workbench, driver, git, now_ms, open_prompts,
    session_name,
};

/// `configureSession`'s `via` for the paid credits of the person's own plan ([`crate::past_plan`]).
const PLAN_CREDITS: &str = "planCredits";
/// `via` of the press that lets Nexus's own agent go on, on Nexus credits ([`crate::nexus_takeover`]).
const NEXUS_AGENT: &str = "nexusAgent";

/// Why a command was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The prompt has its answer, or its agent is gone.
    PromptNotOpen,
    /// No message of the session has this turn.
    NoTurn,
    /// Another session has the name.
    NameTaken,
    /// The argument with this name is at fault.
    Argument(&'static str, String),
    /// The person has to agree first: work would be lost.
    Confirm(String),
    /// Any other reason, in words for the person.
    Refused(String),
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Refusal::Refused(reason)
    }
}

/// How long a change waits for the running agent to take it: this pause, this many times. An agent that starts or that
/// is slow takes it later, and its row changes then.
const AGENT_ANSWERS: (Duration, u32) = (Duration::from_millis(20), 100);

/// The end of a snooze in epoch milliseconds. 0 wakes the session, and so does each time in the past.
fn snooze_end(until: &Time) -> std::result::Result<i64, Refusal> {
    let until = chrono::DateTime::parse_from_rfc3339(&until.0)
        .map_err(|_| Refusal::Argument("snoozedUntil", "This is not an RFC 3339 time.".into()))?
        .timestamp_millis();
    Ok(if until > now_ms() { until } else { 0 })
}

/// Whether an agent's request is refused an answer because it has one, or because it closed.
fn is_closed(reason: &str) -> bool {
    [
        session_choice::NOT_WAITING,
        session_choice::ANSWERED,
        app_actions::NOT_WAITING,
    ]
    .contains(&reason)
}

/// Why a place is refused: a session starts at one of these, or a newer app named another.
const PLACE: &str = "A session starts on this computer or in the cloud.";

fn location(place: StartPlace) -> std::result::Result<Location, ()> {
    match place {
        StartPlace::Computer => Ok(Location::Local),
        StartPlace::Cloud => Ok(Location::Cloud),
        StartPlace::Agent | StartPlace::Other(_) => Err(()),
    }
}

fn saved_place(place: StartPlace) -> std::result::Result<session_choice::StartPlace, ()> {
    match place {
        StartPlace::Computer => Ok(session_choice::StartPlace::Local),
        StartPlace::Cloud => Ok(session_choice::StartPlace::Cloud),
        StartPlace::Agent => Ok(session_choice::StartPlace::Agent),
        StartPlace::Other(_) => Err(()),
    }
}

/// Why another kind of event is refused: only Nexus writes those.
const CARDS: &str = "Only a voice call or a receipt can be added.";

type Done<T = ()> = std::result::Result<T, Refusal>;

/// A name of the app's as this host keeps it: plain, and of one length.
pub(crate) fn plain_name(of: &str) -> String {
    let digest = Sha256::digest(of);
    digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// The answers of a question's prompt, in the form its agent reads: by the question's `id` as a list, or by its text
/// with the entries joined. `given` has each question's own entries. With none, `text` answers every question.
pub(crate) fn answers(input: &Value, given: Option<&BTreeMap<String, Vec<String>>>, text: &str) -> Map<String, Value> {
    let questions = input.get("questions").and_then(Value::as_array).into_iter().flatten();
    let answer = |question: &Value| {
        let key = question_name(question)?;
        let entries = match given {
            Some(given) => given.get(key)?.clone(),
            None => vec![text.to_owned()],
        };
        let value: Value = if question.get("id").is_some_and(Value::is_string) {
            entries.into()
        } else {
            entries.join(", ").into()
        };
        Some((key.to_owned(), value))
    };
    questions.filter_map(answer).collect()
}

/// A merge in the protocol's words.
fn merge(outcome: MergeOutcome) -> SessionMerge {
    let (kind, branch, into, commit, paths) = match outcome {
        MergeOutcome::Merged { branch, into, commit } => (SessionMergeKind::Merged, branch, into, Some(commit), vec![]),
        MergeOutcome::UpToDate { branch, into } => (SessionMergeKind::UpToDate, branch, into, None, vec![]),
        MergeOutcome::Conflict { branch, into, paths } => (SessionMergeKind::Conflict, branch, into, None, paths),
    };
    SessionMerge {
        kind,
        branch,
        into,
        commit,
        paths,
    }
}

/// The queued message to place `message` before, so that it is number `position` (from 1). None: it goes last.
fn before(waiting: &[i64], message: i64, position: u32) -> Option<i64> {
    let mut others = waiting.iter().copied().filter(|seq| *seq != message);
    others.nth((position.max(1) - 1) as usize)
}

/// Whether `agent`, which speaks `protocol`, takes the person's message in the middle of a turn.
pub(crate) fn takes_a_steer(agent: SessionAgent, protocol: &dyn Protocol) -> bool {
    let takes = protocol.person_steering();
    takes.unwrap_or_else(|| harness(agent).session_features().steers_mid_turn)
}

impl Workbench {
    /// Those of sessions `ids` with a worktree on the disk, for [`crate::conflict_radar::scan`].
    pub fn conflict_candidates(&self, ids: &[String]) -> Result<Vec<crate::conflict_radar::Candidate>> {
        let mut candidates = Vec::new();
        for id in ids {
            let Some(record) = self.reader().thread(id)? else {
                continue;
            };
            let summary = record.summary;
            // The compare card's rule: the subsessions of one turn with one task are attempts at it. A turn also
            // starts different tasks in one group, and those are compared.
            let attempt_of = match summary.parent_thread_id.zip(summary.group_id) {
                None => None,
                Some((parent, group)) => self
                    .reader()
                    .events_of_kinds(id, &["user"], 0, i64::MAX)?
                    .into_iter()
                    .find_map(|stored| match stored.event {
                        WbEvent::User { text, .. } => Some(format!("{parent}\n{group}\n{}", text.trim())),
                        _ => None,
                    }),
            };
            if let Some(worktree) = summary.worktree.filter(|worktree| !worktree.removed) {
                candidates.push(crate::conflict_radar::Candidate {
                    session: id.clone(),
                    dir: worktree.path.into(),
                    branch: worktree.branch,
                    attempt_of,
                });
            }
        }
        Ok(candidates)
    }

    /// The seqs of the messages that wait for the running turn, first the next one.
    fn waiting_messages(&self, thread_id: &str) -> Vec<i64> {
        let line = self.waiting_line(thread_id);
        line.into_iter().map(|(seq, _)| seq).collect()
    }

    /// Whether the session's agent takes the person's message in the middle of a turn.
    fn takes_a_steer(&self, thread_id: &str) -> Result<bool> {
        if let Some(live) = self.live(thread_id) {
            return Ok(live.takes_a_steer);
        }
        let agent = self.record(thread_id)?.summary.agent;
        Ok(harness(agent).session_features().steers_mid_turn)
    }

    /// [`Self::approve`], from an async caller. An agent whose answer to an ask carries no text (ACP) gets the reason
    /// given with a denial as the person's own queued message ([`Self::queue_denial_reason`]). So does an answer to a
    /// question that a stop of the host closed ([`crate::late_answer`]).
    pub async fn answer(
        &self,
        thread_id: &str,
        request_id: &str,
        decision: Decision,
        message: Option<String>,
        suggestion: Option<usize>,
        answers: Option<Map<String, Value>>,
    ) -> Result<()> {
        if let Some(text) = message.as_deref().filter(|text| !text.trim().is_empty())
            && decision == Decision::Allow
            && let Some(question) = late_answer::closed_question(self, thread_id, request_id).await?
        {
            return late_answer::send(self, thread_id, &question, text).await;
        }
        self.queue_denial_reason(thread_id, request_id, decision, message.as_deref())
            .await?;
        let (this, thread_id, request_id) = (self.clone(), thread_id.to_string(), request_id.to_string());
        nexus_task::spawn_blocking(move || {
            this.approve(&thread_id, &request_id, decision, message, suggestion, answers)
        })
        .await
        .map_err(|error| error.to_string())?
    }

    /// The approval that opened prompt `request_id`, while it waits for its answer.
    fn open_approval(&self, thread_id: &str, request_id: &str) -> Result<Option<WbEvent>> {
        if self.live(thread_id).is_none() {
            return Ok(None);
        }
        let events = self
            .reader()
            .events_of_kinds(thread_id, &["approval", "approvalResolved"], 0, i64::MAX)?;
        let last = events.into_iter().rev().find(|stored| match &stored.event {
            WbEvent::Approval { request_id: id, .. } | WbEvent::ApprovalResolved { request_id: id, .. } => {
                id == request_id
            }
            _ => false,
        });
        Ok(last
            .map(|stored| stored.event)
            .filter(|event| matches!(event, WbEvent::Approval { .. })))
    }
}

impl Api {
    /// `sendSessionMessage`: the message starts a turn, or waits for the running one to end. With `steer`, it joins the
    /// running one when the agent can take it. It is logged once for its key.
    pub async fn send_session_message(&self, args: &SendSessionMessageArgs) -> Done<SendSessionMessageAnswer> {
        let session = &args.session;
        if args.turn.is_some() {
            return Err(Refusal::Argument(
                "turn",
                "Only Gateway gives a message its turn.".into(),
            ));
        }
        if args.text.trim().is_empty() && args.attachments.is_empty() {
            return Err(Refusal::Argument("text", "The message is empty.".into()));
        }
        let steers = match &args.delivery {
            None | Some(MessageDelivery::Wait) => false,
            // Asked first: a message that such an agent's driver holds is out of the queue, and nobody could change it.
            Some(MessageDelivery::Steer) => self.wb.takes_a_steer(session)?,
            Some(MessageDelivery::Other(_)) => {
                let reason = "A message steers the running turn, or waits for its end.";
                return Err(Refusal::Argument("delivery", reason.into()));
            }
        };
        let (images, files) = self.attached(session, &args.attachments)?;
        let key = plain_name(&args.idempotency_key);
        self.send_files_once(session, &args.text, images, files, !steers, Some(&key))
            .await?;
        let logged = self.wb.store().sent_seq(session, &key)?;
        let seq = match logged {
            Some(seq) => seq,
            // A command the agent runs itself is logged with no key of its own. This session's commands go one by one.
            None => {
                let messages = self.wb.reader().person_messages(session)?;
                *messages
                    .first()
                    .ok_or_else(|| "The message was not logged.".to_owned())?
            }
        };
        if steers {
            self.wb.steer_when_released(session, seq);
        }
        let place = self.wb.waiting_messages(session).iter().position(|waits| *waits == seq);
        Ok(SendSessionMessageAnswer {
            turn: message_turn_id(session, seq),
            queued: place.is_some(),
            position: place.map(|place| u32::try_from(place + 1).unwrap_or(u32::MAX)),
        })
    }

    /// The uploads `ids` as a message takes them: an image the agent can see, else a file on the session's computer.
    pub(crate) fn attached(&self, session: &str, ids: &[String]) -> Done<(Vec<Image>, Vec<FileInput>)> {
        let (mut images, mut files) = (Vec::new(), Vec::new());
        if ids.is_empty() {
            return Ok((images, files));
        }
        let root = self.attachments_root()?;
        for id in ids {
            let missing = |_| Refusal::Argument("attachments", format!("The session has no upload {id}."));
            let (About { name, media_type }, path) = attachments::about(&root, session, id).map_err(missing)?;
            let size = std::fs::metadata(&path)
                .map_err(|error| missing(error.to_string()))?
                .len();
            if IMAGE_TYPES.contains(&media_type.as_str()) && size <= MAX_IMAGE_BYTES as u64 {
                let bytes = std::fs::read(&path).map_err(|error| missing(error.to_string()))?;
                images.push(Image {
                    media_type,
                    data: STANDARD.encode(bytes),
                    name: Some(name),
                });
            } else {
                files.push(FileInput {
                    name,
                    data: None,
                    upload: Some(id.clone()),
                });
            }
        }
        Ok((images, files))
    }

    /// Gives new session `session` the uploads `ids`, which were sent before it had an id.
    pub(crate) fn take_uploads(&self, session: &str, ids: &[String]) -> Done {
        if ids.is_empty() {
            return Ok(());
        }
        let root = self.attachments_root()?;
        for id in ids {
            attachments::take_unowned(&root, session, id)
                .map_err(|_| Refusal::Argument("attachments", format!("There is no upload {id}.")))?;
        }
        Ok(())
    }

    /// `uploadAttachment`: adds a chunk. After the last one, the id a message names the file by.
    pub async fn upload_attachment(&self, args: UploadAttachmentArgs) -> Done<Option<String>> {
        let session = args.session.unwrap_or_else(|| attachments::NO_SESSION.to_owned());
        let root = self.attachments_root()?;
        let id = plain_name(&args.upload);
        let about = About {
            name: args.name,
            media_type: args.media_type,
        };
        let upload = id.clone();
        let added = nexus_task::spawn_blocking(move || {
            attachments::append(&root, &session, &upload, &args.data, args.done, &about)
        });
        added
            .await
            .map_err(|error| Refusal::Refused(error.to_string()))?
            .map_err(|reason| Refusal::Argument("data", reason))?;
        Ok(args.done.then_some(id))
    }

    /// `changeQueuedMessage`. `message` is the turn the message will have.
    pub async fn change_queued_message(&self, args: ChangeQueuedMessageArgs) -> Done {
        let session = args.session;
        let messages = self.wb.reader().person_messages(&session)?;
        let seq = messages
            .into_iter()
            .find(|seq| message_turn_id(&session, *seq) == args.message)
            .ok_or(Refusal::NoTurn)?;
        match args.change {
            QueueChange::Edit { text, attachments } => {
                let (images, files) = self.attached(&session, &attachments)?;
                self.queue_edit_attached(session, seq, text, images, files).await?;
            }
            QueueChange::Move { position } => {
                let before = before(&self.wb.waiting_messages(&session), seq, position);
                self.queue_move(session, seq, before).await?;
            }
            QueueChange::Hold { held } => self.queue_hold(session, seq, held).await?,
            QueueChange::SendNow => self.queue_steer(session, seq).await?,
            QueueChange::Cancel => self.queue_cancel(session, seq).await?,
        }
        Ok(())
    }

    /// `answerSessionPrompt`: with one of the decisions the prompt offers.
    pub async fn answer_session_prompt(&self, args: AnswerSessionPromptArgs) -> Done {
        let (session, request) = (args.session.clone(), args.request_id.clone());
        if args.answers.is_some() && args.decision != Asked::Allow {
            let reason = "Only an allowed prompt has answers.".to_owned();
            return Err(Refusal::Argument("answers", reason));
        }
        let Some(opened) = self.wb.open_approval(&session, &request)? else {
            return self.answer_closed_question(&session, &request, args).await;
        };
        let has_parent = self.wb.record(&session)?.summary.parent_thread_id.is_some();
        let prompt = open_prompts::opened(&opened, has_parent).ok_or(Refusal::PromptNotOpen)?;
        let WbEvent::Approval {
            tool,
            input,
            feature,
            suggestions,
            ..
        } = &opened
        else {
            return Err(Refusal::PromptNotOpen);
        };
        let offered = prompt.options.iter().any(|option| option.decision == args.decision);
        let decision = match args.decision {
            Asked::Allow if offered => Decision::Allow,
            // Both hand the agent one of its own rules. That rule says how long it holds.
            Asked::AllowSession | Asked::AllowAlways if offered => Decision::AllowSession,
            Asked::Deny => Decision::Deny,
            _ => {
                let reason = if !crate::tool_rows::can_allow_request(tool, input, feature.as_deref()) {
                    crate::INCOMPLETE_APPROVAL_ERROR
                } else {
                    "The prompt does not offer this decision."
                };
                return Err(Refusal::Argument("decision", reason.into()));
            }
        };
        let message = args.message.filter(|message| !message.trim().is_empty());
        let given = args.answers.as_ref();
        if let Some(reason) = given.and_then(|given| unfit_answers(input, given)) {
            return Err(Refusal::Argument("answers", reason));
        }
        let answers = match (prompt.kind, decision, &message) {
            (PromptKind::Question, Decision::Allow, None) if given.is_none() => {
                let reason = "An answer to a question needs its text.".to_owned();
                return Err(Refusal::Argument("message", reason));
            }
            (PromptKind::Question, Decision::Allow, text) => {
                Some(answers(input, given, text.as_deref().unwrap_or_default()))
            }
            _ => None,
        };
        let rule = match args.decision {
            Asked::AllowSession => session_suggestion(suggestions),
            Asked::AllowAlways => always_suggestion(suggestions),
            _ => None,
        };
        let answered = self.approve(session, request, decision, message, rule, answers).await;
        answered.map_err(|reason| match reason.as_str() {
            REQUEST_GONE => Refusal::PromptNotOpen,
            _ => Refusal::Refused(reason),
        })
    }

    /// An answer to a prompt that is not open: it goes on as the person's message when a stop of the host closed it
    /// ([`crate::late_answer`]).
    async fn answer_closed_question(&self, session: &str, request: &str, args: AnswerSessionPromptArgs) -> Done {
        if args.decision != Asked::Allow {
            return Err(Refusal::PromptNotOpen);
        }
        let closed = late_answer::closed_question(&self.wb, session, request).await?;
        let question = closed.ok_or(Refusal::PromptNotOpen)?;
        if let Some(reason) = args
            .answers
            .as_ref()
            .and_then(|given| unfit_answers(&question.input, given))
        {
            return Err(Refusal::Argument("answers", reason));
        }
        let message = args.message.filter(|message| !message.trim().is_empty());
        let text = message
            .or_else(|| {
                args.answers
                    .as_ref()
                    .map(|given| late_answer::words(&question.input, given))
            })
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| Refusal::Argument("message", "An answer to a question needs its text.".into()))?;
        Ok(late_answer::send(&self.wb, session, &question, &text).await?)
    }

    /// `configureSession`: another agent first, then what changes with the session's own.
    pub async fn configure_session(&self, args: ConfigureSessionArgs) -> Done {
        let now = self.wb.record(&args.session)?.summary;
        let agent = match &args.agent {
            Some(agent) => SessionAgent::parse(agent)
                .ok_or_else(|| Refusal::Argument("agent", "This host does not know this agent.".into()))?,
            None => now.agent,
        };
        // The plan still pays, and past it the person's own credits: no other payer to parse.
        let picks_credits = args.via.as_deref() == Some(PLAN_CREDITS);
        if picks_credits && (args.agent.is_some() || now.via != Via::Subscription) {
            let reason = "Only a session on the person's plan can use its credits.";
            return Err(Refusal::Argument("via", reason.into()));
        }
        if args.via.as_deref() == Some(NEXUS_AGENT) {
            return self.nexus_goes_on(args).await;
        }
        let via = match &args.via {
            Some(_) if picks_credits => now.via,
            Some(via) => {
                Via::parse(via).ok_or_else(|| Refusal::Argument("via", "This host does not know this payer.".into()))?
            }
            None => now.via,
        };
        let expected = match &args.expected_agent {
            Some(expected) => Some(
                SessionAgent::parse(expected)
                    .ok_or_else(|| Refusal::Argument("expectedAgent", "This host does not know this agent.".into()))?,
            ),
            None => None,
        };
        if expected.is_some_and(|expected| expected != now.agent) && agent != now.agent {
            let reason = "The session's agent changed. Choose the model again.";
            return Err(Refusal::Argument("expectedAgent", reason.into()));
        }
        // Without an agent: the person's own press, for this session ([`crate::plan_then_key`]). No tool of an agent gets
        // here: it would spend for the person.
        let press = args.via.is_some().then_some(via).filter(|_| args.agent.is_none());
        let unpaid = |reason: String| Refusal::Argument("via", reason);
        let on_credits = crate::past_plan::picked(&self.wb, &now).is_some();
        if press == Some(Via::Subscription) && !picks_credits && (now.via != Via::Subscription || on_credits) {
            crate::plan_then_key::person_picks_plan(&self.wb, &args.session)
                .await
                .map_err(unpaid)?;
        }
        let picks_key = press == Some(Via::Nexus) && now.via != Via::Nexus;
        if picks_key && args.account.is_some() {
            return Err(Refusal::Argument(
                "account",
                "An account can only pay through its own plan.".into(),
            ));
        }
        let can_be_fast = driver::fast_allowed(agent, via);
        if args.fast == Some(true) && !can_be_fast {
            return Err(Refusal::Argument("fast", "This session cannot have fast mode.".into()));
        }
        let mut fast = args.fast.filter(|_| can_be_fast);
        let (mut model, mut effort, mut account) = (args.model, args.effort, args.account);
        // With an expected agent, the switch itself says if the choice still holds, or is made already.
        if agent != now.agent || expected.is_some_and(|expected| expected != agent) {
            let switch = json!({
                "threadId": args.session,
                "expectedAgent": expected.unwrap_or(now.agent),
                "agent": agent,
                "model": model.take().filter(|model| !model.is_empty()),
                "effort": effort.take().filter(|effort| !effort.is_empty()),
                "via": via,
                "account": account.take().filter(|account| !account.is_empty()),
                "fast": fast.take().unwrap_or(now.fast) && can_be_fast,
            });
            self.call("wb_thread_switch_agent", switch).await?;
        }
        let own = model.is_some() || effort.is_some() || args.mode.is_some() || fast.is_some();
        if !own && account.is_none() && args.orchestration.is_none() {
            if picks_credits {
                crate::past_plan::person_picks_credits(&self.wb, &args.session).map_err(unpaid)?;
            }
            if picks_key {
                crate::plan_then_key::person_picks_key(&self.wb, &args.session)
                    .await
                    .map_err(unpaid)?;
            }
            return Ok(());
        }
        let changes = UpdateArgs {
            thread_id: args.session.clone(),
            model,
            effort,
            fast,
            permission_mode: args.mode,
            account,
            orchestration: args.orchestration,
            ..UpdateArgs::default()
        };
        self.thread_update(changes).await?;
        // A running agent takes a change a moment later, and the row says only what is in force.
        for _ in 0..AGENT_ANSWERS.1 {
            if self.wb.pending(&args.session).is_none() {
                break;
            }
            tokio::time::sleep(AGENT_ANSWERS.0).await;
        }
        // A change stops waiting a moment before it is saved, under this lock.
        if let Some(live) = self.wb.live(&args.session) {
            drop(live.status_lock());
        }
        if picks_credits {
            crate::past_plan::person_picks_credits(&self.wb, &args.session).map_err(unpaid)?;
        }
        if picks_key {
            crate::plan_then_key::person_picks_key(&self.wb, &args.session)
                .await
                .map_err(unpaid)?;
        }
        Ok(())
    }

    /// The person's press on "Continue with Nexus". It changes the agent, so nothing else can change with it.
    async fn nexus_goes_on(&self, args: ConfigureSessionArgs) -> Done {
        let more = args.agent.is_some() || args.model.is_some() || args.effort.is_some() || args.mode.is_some();
        if more || args.account.is_some() || args.fast.is_some() || args.orchestration.is_some() {
            return Err(Refusal::Argument(
                "via",
                "Let Nexus go on first, then change the session.".into(),
            ));
        }
        crate::nexus_takeover::person_picks_nexus(&self.wb, &args.session)
            .await
            .map_err(|reason| Refusal::Argument("via", reason))
    }

    /// `updateSession`.
    pub async fn update_session(&self, args: UpdateSessionArgs) -> Done {
        let now = self.wb.record(&args.session)?.summary;
        if args.continue_at_reset == Some(true) && now.limited.is_none_or(|stop| stop.resets_at.is_none()) {
            let reason = "The session does not wait for a usage limit's reset.";
            return Err(Refusal::Argument("continueAtReset", reason.into()));
        }
        if let Some(name) = args.name.as_deref().filter(|name| !name.is_empty()) {
            session_name::check(name).map_err(|reason| Refusal::Argument("name", reason))?;
            let holder = self.wb.store().thread_named(name)?;
            if holder.is_some_and(|holder| holder != args.session) {
                return Err(Refusal::NameTaken);
            }
        }
        let snoozed_until = args.snoozed_until.as_ref().map(snooze_end).transpose()?;
        let changes = UpdateArgs {
            thread_id: args.session,
            title: args.title,
            archived: args.archived,
            pinned: args.pinned,
            settled: args.settled,
            // Brought back by the person: the merge of a pull request does not settle it again.
            keep_listed: args.settled.filter(|settled| !settled).map(|_| true),
            snoozed_until,
            continue_at_reset: args.continue_at_reset,
            name: args.name,
            ..UpdateArgs::default()
        };
        self.thread_update(changes).await?;
        Ok(())
    }

    /// `startFromSession`: the new session's id.
    pub async fn start_from_session(&self, args: StartFromSessionArgs) -> Done<String> {
        let session = args.session;
        let started = match args.start {
            RelatedStart::Fork { after, agent, account } => {
                let subscription = match agent {
                    Some(agent) => Some(ForkSubscription {
                        agent: SessionAgent::parse(&agent)
                            .ok_or_else(|| Refusal::Argument("agent", "This host does not know this agent.".into()))?,
                        account: account.filter(|account| !account.is_empty()),
                    }),
                    None if account.is_some() => {
                        return Err(Refusal::Argument("account", "Name the account's agent too.".into()));
                    }
                    None => None,
                };
                let turn = after.map(|Seq(end)| i64::try_from(end).unwrap_or(i64::MAX));
                self.thread_fork_with_subscription(&session, turn, subscription).await?
            }
            RelatedStart::SideChat => self.side_chat(&session).await?,
            RelatedStart::Child { text } if text.trim().is_empty() => {
                return Err(Refusal::Argument("text", "A subsession needs a task.".into()));
            }
            RelatedStart::Child { text } => self.subsession_start(&session, &text).await?,
        };
        Ok(started.id)
    }

    /// `finishSession`.
    pub async fn finish_session(&self, session: &str, how: SessionFinish) -> Done<FinishSessionAnswer> {
        let nothing = FinishSessionAnswer::default();
        Ok(match how {
            SessionFinish::SendBack => {
                self.send_back(session).await?;
                nothing
            }
            SessionFinish::Merge => {
                let outcome = match self.wb.record(session)?.summary.parent_thread_id {
                    Some(_) => self.wb.merge_subsession(session).await?,
                    None => self.wb.merge_back(session).await?,
                };
                FinishSessionAnswer {
                    merge: Some(merge(outcome)),
                    ..nothing
                }
            }
            SessionFinish::Keep => {
                let kept = self.wb.keep_subsession(session).await?;
                FinishSessionAnswer {
                    merge: Some(merge(kept.merge)),
                    discarded: kept.discarded,
                    ..nothing
                }
            }
            SessionFinish::Discard => {
                self.wb.discard_subsession(session)?;
                FinishSessionAnswer {
                    discarded: vec![session.to_owned()],
                    ..nothing
                }
            }
            SessionFinish::Close => FinishSessionAnswer {
                deleted: self.side_chat_close(session).await?,
                ..nothing
            },
            SessionFinish::Other(how) => {
                return Err(Refusal::Argument("how", format!("This host does not know {how}.")));
            }
        })
    }

    /// `addSessionCard`.
    pub async fn add_session_card(&self, session: String, card: EventBody) -> Done {
        let EventBody::Known(card) = card else {
            return Err(Refusal::Argument("card", CARDS.into()));
        };
        match *card {
            WbEvent::VoiceCall(call) => self.voice_call(session, call).await?,
            WbEvent::Receipt(receipt) => self.receipt(session, receipt).await?,
            _ => return Err(Refusal::Argument("card", CARDS.into())),
        };
        Ok(())
    }

    /// `answerSessionRequest`.
    pub async fn answer_session_request(&self, session: String, request: String, answer: SessionRequestAnswer) -> Done {
        let wb = self.workbench().clone();
        // An approved action can wait on the store or on git.
        let answered = blocking(move || {
            let start = |choice, remember, location, place| {
                wb.answer_session_start_at(&session, &request, choice, remember, location, place)
            };
            match answer {
                SessionRequestAnswer::New { place, remember, later } => {
                    let Ok(location) = place.map(location).transpose() else {
                        return Ok(Err(PLACE));
                    };
                    let Ok(later) = later.map(saved_place).transpose() else {
                        return Ok(Err(PLACE));
                    };
                    start(Preference::New, remember, location, later)?;
                }
                SessionRequestAnswer::Here { remember } => start(Preference::Here, remember, None, None)?,
                SessionRequestAnswer::Dismiss => wb.dismiss_session_start(&session, &request)?,
                SessionRequestAnswer::Approve => drop(wb.answer_app_action(&session, &request, true)?),
                SessionRequestAnswer::Decline => drop(wb.answer_app_action(&session, &request, false)?),
            }
            Ok(Ok(()))
        })
        .await;
        match answered {
            Ok(Ok(())) => Ok(()),
            Ok(Err(reason)) => Err(Refusal::Argument("answer", reason.into())),
            Err(reason) if is_closed(&reason) => Err(Refusal::PromptNotOpen),
            Err(reason) => Err(Refusal::Refused(reason)),
        }
    }

    /// `undoSessionAction`.
    pub async fn undo_session_action(&self, session: String, run: String) -> Done {
        let wb = self.workbench().clone();
        blocking(move || wb.undo_session_action(&session, &run).map_err(|error| error.message)).await?;
        Ok(())
    }

    /// `deleteSession`. Work that is only in the session's worktree keeps it, unless the person agreed to lose it
    /// (`discard`). The answer says what stayed on the disk.
    pub async fn delete_session(&self, session: &str, discard: bool) -> Done<Option<String>> {
        let deleted = self.thread_delete_with_options(session, discard).await;
        deleted.map_err(|reason| match reason.as_str() {
            git::WORKTREE_UNCOMMITTED | git::WORKTREE_UNPUSHED => Refusal::Confirm(reason),
            _ => Refusal::Refused(reason),
        })
    }
}

#[cfg(test)]
#[path = "session_commands_tests.rs"]
mod tests;
