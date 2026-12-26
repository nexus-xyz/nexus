//! What the person does in a session on this computer, over the core protocol: a message, Stop, the answer to a prompt
//! and a change to a message that waits.
//!
//! All of it goes to this computer's engine on the one connection of [`SessionLogs`], which keeps the order. None from
//! a function here means that the engine did not do it, so the caller goes the older way and the person reads that
//! answer. That is so when the engine is away or too old, when the protocol has no word for the act, and when the
//! engine refused. An act whose answer was lost never goes twice: it goes again with the same key.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_host::typed_input::Typed;
use nexus_protocol::args::{
    AddSessionCardArgs, AnswerSessionPromptArgs, ChangeQueuedMessageArgs, QueueChange, RewindSessionArgs,
    SendSessionMessageArgs, SessionCommandArgs, StopSessionArgs, UploadAttachmentArgs,
};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    AddSessionCard, AnswerSessionPrompt, ChangeQueuedMessage, InterruptSession, Operation, RewindSession,
    SendSessionMessage, StopSession, UploadAttachment,
};
use nexus_protocol::prompt_events::{always_suggestion, session_suggestion};
use nexus_protocol::session::EventBody;
use nexus_protocol::turns::Decision as Asked;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::{CallError, Client, Status};
use nexus_workbench::attachments::FileInput;
use nexus_workbench::event::{Decision, Image, WbEvent};
use nexus_workbench::turn_results::message_turn_id;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::local_rows::knows_lifecycle;
use super::session_logs::SessionLogs;
use crate::attachments::Draft;

/// What came of an act. None: the engine did not do it.
pub(super) type Did = Option<Result<(), String>>;

/// How long the engine may take, in the client's waits for an answer of half a minute each: a message can start an
/// agent, which can prepare a folder first.
const WAITS: usize = 40;
/// How many times the connection may drop under one act.
const DROPS: usize = 3;
/// The bytes of one piece of an upload.
const PIECE: usize = 512 * 1024;
/// A larger image is refused on the older way, which says so. The protocol would send it as a file.
const MAX_IMAGE: usize = 20 * 1024 * 1024;

/// A file goes as a file, also when it is an image.
const PLAIN: &str = "application/octet-stream";

pub(super) const UNHEARD: &str = "Nexus did not hear whether this was done. Look at the session before you try again.";

/// The arguments of the older calls that [`SessionLogs::call`] knows. A call has some of them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Older {
    thread_id: String,
    #[serde(default)]
    seq: Option<i64>,
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    images: Vec<Image>,
    #[serde(default)]
    files: Vec<FileInput>,
    #[serde(default)]
    queued: bool,
    #[serde(default)]
    message_id: Option<String>,
    #[serde(default)]
    on: bool,
    #[serde(default)]
    restart: bool,
    #[serde(default)]
    request_id: Option<String>,
    #[serde(default)]
    decision: Option<Decision>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    suggestion: Option<usize>,
    #[serde(default)]
    answers: Option<Map<String, Value>>,
}

pub(super) enum Not {
    /// The engine did not do it.
    Done(Option<Box<ErrorObject>>),
    /// Nobody knows.
    Heard,
}

/// Sends a change until its answer comes. `still`: whether it may go out, asked each time.
pub(super) async fn change<O: Operation>(
    client: &Client,
    args: &O::Args,
    still: impl Fn() -> bool,
) -> Result<O::Answer, Not> {
    let (mut waits, mut drops) = (0, 0);
    let mut sent = false;
    loop {
        if !still() {
            return Err(if sent { Not::Heard } else { Not::Done(None) });
        }
        let answer = client.call::<O>(args).await;
        sent = true;
        match answer {
            Ok(answer) => return Ok(answer),
            Err(CallError::Refused(error)) => return Err(Not::Done(Some(error))),
            Err(CallError::TooLarge { .. }) => return Err(Not::Done(None)),
            Err(CallError::TimedOut) if waits < WAITS && client.status() == Status::Up => waits += 1,
            Err(CallError::Lost) if drops < DROPS => drops += 1,
            Err(CallError::TimedOut | CallError::Lost | CallError::NotConnected | CallError::Unreadable(_)) => {
                return Err(Not::Heard);
            }
        }
    }
}

/// Whether a refusal says that the engine cannot do the call, or does not show the session. Nothing was done, so the
/// older way may.
pub(super) fn unserved(code: &str) -> bool {
    matches!(code, "unknown_call" | "session_not_found" | "engine_signed_out")
}

/// An act whose refusal the older way says.
pub(super) fn did<T>(answer: Result<T, Not>) -> Did {
    match answer {
        Ok(_) => Some(Ok(())),
        Err(Not::Done(_)) => None,
        Err(Not::Heard) => Some(Err(UNHEARD.into())),
    }
}

/// A call on its way that can take a while, counted until this is dropped ([`SessionLogs::is_sending`]).
pub(super) struct Sending<'a> {
    logs: &'a SessionLogs,
    id: &'a str,
}

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        self.logs.sent(self.id);
    }
}

impl SessionLogs {
    pub(super) fn on_its_way<'a>(&'a self, id: &'a str) -> Sending<'a> {
        self.sends(id);
        Sending { logs: self, id }
    }

    /// The older call `name`, for the parts of the app that name their calls: a prompt's card, a side chat, a page's
    /// comments. None for a call that is not here, or that brings what the older way must send.
    pub(super) async fn call(&self, name: &str, args: &Value) -> Did {
        let known = [
            "wb_send",
            "wb_send_files",
            "wb_interrupt",
            "wb_stop",
            "wb_thread_switch_agent",
            "wb_approve",
            "wb_rewind_message",
            "wb_queue_cancel",
            "wb_queue_edit",
            "wb_queue_move",
            "wb_queue_hold",
            "wb_queue_steer",
        ];
        if !known.contains(&name) {
            return None;
        }
        if name == "wb_thread_switch_agent" {
            return self.switch_agent(args).await;
        }
        let args = Older::deserialize(args).ok()?;
        let id = args.thread_id.as_str();
        // A message with an id of its own is told apart by it on the older way.
        if matches!(name, "wb_send" | "wb_send_files") && args.message_id.is_none() {
            let client = self.client()?;
            let _sending = self.on_its_way(id);
            let attachments = upload_all(&client, id, &args.images, &args.files).await?;
            return self
                .send_with(&client, id, &args.text?, attachments, args.queued, None)
                .await;
        }
        if !args.images.is_empty() || !args.files.is_empty() {
            return None;
        }
        let change = match name {
            "wb_interrupt" => return self.interrupt(id, || true).await,
            "wb_stop" => return self.stop(id, args.restart).await,
            "wb_rewind_message" => return self.rewind(id, args.seq?).await,
            "wb_approve" => {
                let request = args.request_id?;
                return self
                    .answer(
                        id,
                        &request,
                        args.decision?,
                        args.message,
                        args.suggestion,
                        args.answers.as_ref(),
                    )
                    .await;
            }
            "wb_queue_move" => return self.move_queued(id, args.seq?, args.before).await,
            "wb_queue_cancel" => QueueChange::Cancel,
            "wb_queue_edit" => QueueChange::Edit {
                text: args.text?,
                attachments: Vec::new(),
            },
            "wb_queue_hold" => QueueChange::Hold { held: args.on },
            "wb_queue_steer" => QueueChange::SendNow,
            _ => return None,
        };
        self.change_queue(id, args.seq?, change, None).await
    }

    /// A message with its attachments. `queued`: it waits for the turn that runs, else it joins that turn.
    /// `authority`: the account of the person who typed it here.
    pub(super) async fn send(
        &self,
        id: &str,
        text: &str,
        draft: &Draft,
        queued: bool,
        authority: Option<String>,
    ) -> Did {
        // A large file goes the older way: its chip shows the progress, and a cancel deletes what went up.
        if draft.sends_in_pieces() || draft.images.iter().any(|image| image.bytes.len() > MAX_IMAGE) {
            return None;
        }
        let client = self.client()?;
        let _sending = self.on_its_way(id);
        let mut attachments = Vec::new();
        for file in draft.all() {
            // Nothing was sent yet, so whatever is wrong, the older way sends it all.
            let kind = file.media_type.unwrap_or(PLAIN);
            attachments.push(upload(&client, id, &file.name, kind, &file.bytes).await?);
        }
        self.send_with(&client, id, text, attachments, queued, authority).await
    }

    /// The message itself, once its attachments are up.
    async fn send_with(
        &self,
        client: &Client,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        queued: bool,
        authority: Option<String>,
    ) -> Did {
        let args = SendSessionMessageArgs {
            session: id.into(),
            text: text.into(),
            attachments,
            turn: None,
            team: None,
            web_search: None,
            delivery: None,
            idempotency_key: Client::new_key(),
        };
        let _typed = self.typed(&args.idempotency_key, authority);
        match change::<SendSessionMessage>(client, &args, || true).await {
            Ok(answer) => {
                if !queued && answer.queued {
                    // Refused: its own turn began already, or the agent stops and takes it next.
                    let _ = change_queued(client, id, answer.turn, QueueChange::SendNow, Client::new_key()).await;
                }
                Some(Ok(()))
            }
            Err(Not::Done(Some(error))) if !unserved(&error.code) => {
                // The message can be in the log all the same, such as when its agent did not start. Never twice.
                Some(Err(error.message))
            }
            Err(Not::Done(_)) => None,
            Err(Not::Heard) => Some(Err(UNHEARD.into())),
        }
    }

    /// Stop: the turn that runs. `valid`: whether it may still go out.
    pub(super) async fn interrupt(&self, id: &str, valid: impl Fn() -> bool) -> Did {
        // Commands of one session wait for each other. A message can start an agent, and Stop must not wait for that.
        if self.is_sending(id) {
            return None;
        }
        let client = self.client()?;
        did(change::<InterruptSession>(&client, &on(id), valid).await)
    }

    /// Ends the session's agent. `restart`: the log says that it starts again with the next message.
    pub(super) async fn stop(&self, id: &str, restart: bool) -> Did {
        if self.is_sending(id) {
            return None;
        }
        let client = self.client()?;
        if restart && !knows_lifecycle(&client) {
            return None;
        }
        let args = StopSessionArgs {
            session: id.into(),
            restart: restart.then_some(true),
            idempotency_key: Client::new_key(),
        };
        did(change::<StopSession>(&client, &args, || true).await)
    }

    /// Adds the card of a voice call or a purchase to the log.
    pub(super) async fn add_card(&self, id: &str, card: WbEvent) -> Did {
        let client = self.client()?;
        let args = AddSessionCardArgs {
            session: id.into(),
            card: EventBody::Known(Box::new(card)),
            idempotency_key: Client::new_key(),
        };
        did(change::<AddSessionCard>(&client, &args, || true).await)
    }

    /// Takes the conversation back to before the person's message `seq`.
    pub(super) async fn rewind(&self, id: &str, seq: i64) -> Did {
        let client = self.client()?;
        let args = RewindSessionArgs {
            session: id.into(),
            to: Seq(u64::try_from(seq).ok()?),
            idempotency_key: Client::new_key(),
        };
        // The engine stops the agent first. Stop must not wait behind that.
        let _on_its_way = self.on_its_way(id);
        did(change::<RewindSession>(&client, &args, || true).await)
    }

    /// The answer to a prompt. `suggestion`: the rule to keep, by its place in the prompt's event. `answers`: the
    /// answer to each question, when the agent asked some.
    pub(super) async fn answer(
        &self,
        id: &str,
        request: &str,
        decision: Decision,
        message: Option<String>,
        suggestion: Option<usize>,
        answers: Option<&Map<String, Value>>,
    ) -> Did {
        let answers = match answers {
            Some(answers) => Some(entries(answers)?),
            None => None,
        };
        let decision = match (decision, suggestion) {
            (Decision::Deny, None) => Asked::Deny,
            // With words, the engine takes an answer to a question for the answer of each of its questions.
            (Decision::Allow, None) if message.is_none() || answers.is_some() => Asked::Allow,
            (Decision::AllowSession, Some(rule)) => self.rule(id, request, rule)?,
            _ => return None,
        };
        let client = self.client()?;
        // An older engine drops `answers`, and takes the message for the answer to every question. One that has
        // `fullWorkspace`, which came later, knows them.
        if answers.is_some() && !client.hello()?.features.contains(&Feature::FullWorkspace) {
            return None;
        }
        let args = AnswerSessionPromptArgs {
            session: id.into(),
            request_id: request.into(),
            decision,
            message,
            answers,
            idempotency_key: Client::new_key(),
        };
        did(change::<AnswerSessionPrompt>(&client, &args, || true).await)
    }

    /// The protocol's decision that keeps rule `rule` of prompt `request`. None: it has none for that rule.
    fn rule(&self, id: &str, request: &str, rule: usize) -> Option<Asked> {
        let rules = self.last_event(id, |event| match event {
            WbEvent::Approval {
                request_id,
                suggestions,
                ..
            } if request_id == request => Some(suggestions.clone()),
            _ => None,
        })?;
        if session_suggestion(&rules) == Some(rule) {
            Some(Asked::AllowSession)
        } else if always_suggestion(&rules) == Some(rule) {
            Some(Asked::AllowAlways)
        } else {
            None
        }
    }

    /// A change to message `seq` that waits. `authority`: as in [`SessionLogs::send`], for new words.
    pub(super) async fn change_queue(&self, id: &str, seq: i64, change: QueueChange, authority: Option<String>) -> Did {
        let client = self.client()?;
        let key = Client::new_key();
        let _typed = self.typed(&key, authority);
        did(change_queued(&client, id, message_turn_id(id, seq), change, key).await)
    }

    /// New words for message `seq`, and more images and files.
    pub(super) async fn edit_queued(
        &self,
        id: &str,
        seq: i64,
        text: String,
        images: &[Image],
        files: &[FileInput],
        authority: Option<String>,
    ) -> Did {
        let client = self.client()?;
        if (!images.is_empty() || !files.is_empty()) && !knows_lifecycle(&client) {
            return None;
        }
        let attachments = upload_all(&client, id, images, files).await?;
        self.change_queue(id, seq, QueueChange::Edit { text, attachments }, authority)
            .await
    }

    /// Puts message `seq` just before message `before`, or last.
    pub(super) async fn move_queued(&self, id: &str, seq: i64, before: Option<i64>) -> Did {
        let position = place(
            &self.waiting(id)?,
            &message_turn_id(id, seq),
            before.map(|seq| message_turn_id(id, seq)),
        )?;
        self.change_queue(id, seq, QueueChange::Move { position }, None).await
    }

    fn typed(&self, key: &str, authority: Option<String>) -> Option<Typed> {
        Some(self.news()?.typed(key, authority?))
    }
}

/// The answers of a form (`question_answers`) in the protocol's shape. None: one is neither words nor a list of them.
fn entries(answers: &Map<String, Value>) -> Option<BTreeMap<String, Vec<String>>> {
    let words = |value: &Value| value.as_str().map(str::to_owned);
    let given = answers.iter().map(|(question, answer)| {
        let entries = match answer {
            Value::Array(entries) => entries.iter().map(words).collect::<Option<_>>()?,
            answer => vec![words(answer)?],
        };
        Some((question.clone(), entries))
    });
    given.collect()
}

/// The number, from 1, that puts `message` just before `before`, or last. None: `before` does not wait any more.
fn place(waiting: &[String], message: &str, before: Option<String>) -> Option<u32> {
    let mut others = waiting.iter().filter(|turn| *turn != message);
    let ahead = match before {
        Some(before) => others.position(|turn| *turn == before)?,
        None => others.count(),
    };
    u32::try_from(ahead + 1).ok()
}

fn on(id: &str) -> SessionCommandArgs {
    SessionCommandArgs {
        session: id.into(),
        idempotency_key: Client::new_key(),
    }
}

async fn change_queued(
    client: &Client,
    id: &str,
    turn: String,
    queue_change: QueueChange,
    key: String,
) -> Result<(), Not> {
    let args = ChangeQueuedMessageArgs {
        session: id.into(),
        message: turn,
        change: queue_change,
        idempotency_key: key,
    };
    change::<ChangeQueuedMessage>(client, &args, || true).await.map(drop)
}

/// Sends the images and files of a message, and gives the ids that it names them by. None: they did not all go.
async fn upload_all(client: &Client, id: &str, images: &[Image], files: &[FileInput]) -> Option<Vec<String>> {
    let mut attachments = Vec::new();
    for image in images {
        let bytes = STANDARD.decode(&image.data).ok()?;
        if bytes.len() > MAX_IMAGE {
            return None;
        }
        let name = image.name.as_deref().unwrap_or("image");
        attachments.push(upload(client, id, name, &image.media_type, &bytes).await?);
    }
    for file in files {
        // A large file went up the older way already, so its message goes that way too.
        let bytes = STANDARD.decode(file.data.as_deref()?).ok()?;
        attachments.push(upload(client, id, &file.name, PLAIN, &bytes).await?);
    }
    Some(attachments)
}

/// Sends one file, and gives the id that a message names it by. None: it did not go.
async fn upload(client: &Client, id: &str, name: &str, media_type: &str, bytes: &[u8]) -> Option<String> {
    // An empty file is one empty piece.
    let pieces = bytes.len().div_ceil(PIECE).max(1);
    let upload = Client::new_key();
    let mut attachment = None;
    for piece in 0..pieces {
        let start = piece * PIECE;
        let args = UploadAttachmentArgs {
            session: Some(id.into()),
            upload: upload.clone(),
            name: name.into(),
            media_type: media_type.into(),
            data: STANDARD.encode(&bytes[start..bytes.len().min(start + PIECE)]),
            done: piece + 1 == pieces,
            idempotency_key: Client::new_key(),
        };
        let answer = change::<UploadAttachment>(client, &args, || true).await.ok()?;
        attachment = answer.attachment;
    }
    attachment
}

#[cfg(test)]
#[path = "local_commands_tests.rs"]
mod tests;
