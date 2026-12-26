//! A new session of the form, started by this computer's engine: the core protocol's `createSession`, the same call
//! that every other client makes, with the same rules.
//!
//! The app's own workbench takes the call here, and not over a connection: only here does a start carry the person's
//! own input. The background service takes it on its socket.
//!
//! The older way starts the session whenever the engine does not: a service that is too old or away, an answer that
//! was lost, or a value that the engine's rules refuse and the older way may take. It uses the same creation request,
//! so an engine that did start the session after all gives that session, and not a second one.
//!
//! A server's own engine starts its sessions the same way. This app does not know the account there, so it cannot name
//! the creation request: an answer that was lost ends the start.

use std::sync::Arc;

use nexus_protocol::args::UploadAttachmentArgs;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{CreateSession, UploadAttachment};
use nexus_protocol::start::{CreateSessionArgs, StartIntent};
use nexus_protocol_client::{CallError, Client};
use nexus_workbench::api::{Api, StartAuthority};
use nexus_workbench::app_actions::mcp::with_desktop_input;
use nexus_workbench::attachment_upload::{CANCELLED, Outgoing, Piece, Stopped, send_ahead};
use nexus_workbench::session_commands::Refusal;
use nexus_workbench::start_resolver::{DEFAULT, NotStarted, request_id, route_id};

use super::NewSession;
use crate::attachments::Draft;

/// The engine that runs this computer's sessions.
pub(crate) enum Engine {
    /// This app's own workbench, and the person's input that the start carries ([`with_desktop_input`]).
    Own(Arc<Api>, Option<String>),
    Service(Client),
}

/// What the engine did with a start.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Session(String),
    /// Start it the older way, with this creation request.
    Older(String),
    /// Start it the older way: the server's engine did not.
    OlderThere,
}

/// Who a session is for.
#[derive(Debug, Clone)]
pub(crate) enum For<'a> {
    /// The account that was signed in here when the person sent it.
    Here(&'a StartAuthority),
    /// The account of the server it runs on. A new branch takes this computer's prefix, which a server does not keep.
    Server { branch_prefix: Option<String> },
}

/// Why the engine did not do a call.
#[derive(Debug, PartialEq, Eq)]
enum Why {
    /// The older way would say the same, or must not be tried. In words for the person.
    Final(String),
    /// The older way may do it.
    Older(String),
    /// Nobody knows if it did it.
    Lost,
}

impl From<ErrorObject> for Why {
    fn from(error: ErrorObject) -> Self {
        let another_account = error.code == "start_refused" && error.param.as_deref() == Some("account");
        if another_account || matches!(error.code.as_str(), "invalid_request" | "confirmation_required") {
            Why::Final(error.message)
        } else {
            Why::Older(format!("{}: {}", error.code, error.message))
        }
    }
}

impl From<CallError> for Why {
    fn from(error: CallError) -> Self {
        match error {
            CallError::Refused(error) => (*error).into(),
            CallError::Lost | CallError::TimedOut => Why::Lost,
            other => Why::Older(format!("{other:?}")),
        }
    }
}

impl From<Refusal> for Why {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Argument(_, reason) | Refusal::Confirm(reason) | Refusal::Refused(reason) => Why::Final(reason),
            // They are about a turn or a rename, and a new session has neither.
            other @ (Refusal::PromptNotOpen | Refusal::NoTurn | Refusal::NameTaken) => Why::Older(format!("{other:?}")),
        }
    }
}

impl From<NotStarted> for Why {
    fn from(why: NotStarted) -> Self {
        match why {
            NotStarted::Refused(error) => error.into(),
            NotStarted::Failed(refusal) => refusal.into(),
        }
    }
}

impl Engine {
    /// Starts `new`. Err: it did not start, in words for the person.
    pub(crate) async fn start(self, new: &NewSession, whose: For<'_>) -> Result<Start, String> {
        let key = Client::new_key();
        let started = match self.upload(&new.attachments).await {
            Ok(attachments) => {
                let mut args = CreateSessionArgs {
                    intent: intent(new, attachments),
                    account: None,
                    notes: None,
                    idempotency_key: key.clone(),
                };
                match &whose {
                    For::Here(account) => args.account = Some(account.account()),
                    For::Server { branch_prefix } => args.intent.branch_prefix = branch_prefix.clone(),
                }
                self.create(args).await
            }
            // No session was asked for yet.
            Err(Why::Lost) => Err(Why::Older("a file did not arrive".into())),
            Err(why) => Err(why),
        };
        match started {
            Ok(session) => Ok(Start::Session(session)),
            Err(Why::Final(reason)) => Err(reason),
            Err(why) => {
                log::warn!("the engine did not start the session, so it starts the older way: {why:?}");
                match (whose, why) {
                    (For::Here(account), _) => Ok(Start::Older(request_id(&account.scope, &key))),
                    (For::Server { .. }, Why::Lost) => Err("The server's answer was lost.".into()),
                    (For::Server { .. }, _) => Ok(Start::OlderThere),
                }
            }
        }
    }

    async fn create(self, args: CreateSessionArgs) -> Result<String, Why> {
        match self {
            Engine::Own(api, input) => Ok(with_desktop_input(input, api.create_session(args)).await?.session),
            Engine::Service(client) => Ok(client.call::<CreateSession>(&args).await?.row.id),
        }
    }

    /// The images and files of the first message, in that order, as the engine names them.
    async fn upload(&self, draft: &Draft) -> Result<Vec<String>, Why> {
        let all: Vec<_> = draft.all().collect();
        let files: Vec<Outgoing> = all
            .iter()
            .map(|file| Outgoing {
                id: file.id,
                name: &file.name,
                bytes: file.bytes.as_slice(),
            })
            .collect();
        let images = draft.images.len();
        let about = |index: usize| {
            let kind = match all[index].media_type {
                Some(kind) if index < images => kind,
                _ if index < images => "image/png",
                // A file stays a file, also when it is an image that the person attached as one.
                _ => "application/octet-stream",
            };
            (all[index].name.clone(), kind.to_owned())
        };
        let run = draft.upload.clone().filter(|run| run.outcome().is_none());
        let send = |piece: Piece| {
            let (name, media_type) = about(piece.file);
            self.send(UploadAttachmentArgs {
                session: None,
                idempotency_key: format!("{}-{}", piece.upload, piece.offset),
                upload: piece.upload,
                name,
                media_type,
                data: piece.data,
                done: piece.done,
            })
        };
        let sent = send_ahead(&files, &run.unwrap_or_default(), send).await;
        sent.map_err(|stopped| match stopped {
            Stopped::Cancelled => Why::Final(CANCELLED.into()),
            // The older way sends the files in its own way.
            Stopped::Failed(Why::Final(reason) | Why::Older(reason)) => Why::Older(reason),
            Stopped::Failed(Why::Lost) => Why::Lost,
        })
    }

    async fn send(&self, args: UploadAttachmentArgs) -> Result<Option<String>, Why> {
        match self {
            Engine::Own(api, _) => Ok(api.upload_attachment(args).await?),
            Engine::Service(client) => Ok(client.call::<UploadAttachment>(&args).await?.attachment),
        }
    }
}

/// What the form asks for. It names every value the person saw, so the engine picks none by its own rules.
fn intent(new: &NewSession, attachments: Vec<String>) -> StartIntent {
    let or_default = |value: Option<String>| Some(value.unwrap_or_else(|| DEFAULT.into()));
    // A saved provider works in the project's folder.
    let worktree = new.worktree && new.provider.is_none();
    let provider = match &new.provider {
        Some(saved) => saved.clone(),
        None => route_id(new.via, new.agent),
    };
    StartIntent {
        project: Some(new.project_id.clone()),
        text: new.text.clone(),
        place: None,
        agent: Some(new.agent.as_str().into()),
        model: or_default(new.model.clone()),
        effort: or_default(new.effort.map(|effort| effort.as_str().into())),
        mode: Some(new.permission_mode.clone()).filter(|mode| !mode.is_empty()),
        provider: Some(provider.as_str().into()),
        plan_account: None,
        worktree: Some(worktree),
        base: new.base.clone().filter(|_| worktree && new.review.is_none()),
        branch: None,
        branch_prefix: None,
        review: new.review.filter(|_| worktree).map(|number| number.to_string()),
        attachments,
    }
}

#[cfg(test)]
#[path = "engine_start_tests.rs"]
mod tests;
