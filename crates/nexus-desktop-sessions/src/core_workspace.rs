//! A session's files, changes and git, over the core protocol.
//!
//! The Files, Changes and git views make the calls of a machine's workbench (`wb_*`, `nexus_workbench::api`). For a
//! session that a protocol server has, [`CoreWorkspace`] makes the protocol's calls instead and gives the answer in the
//! workbench's own shape, so no view knows the difference. What the server does not do, the caller does the old way.

mod changes;
mod draft;
mod extras;
mod files;
mod git;

pub(crate) use extras::{PROJECT_COMMANDS, save_project_commands};
pub use git::GitFacts;

use std::time::Duration;

use nexus_protocol::error::{ErrorObject, ErrorType};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::Operation;
use nexus_protocol_client::{CallError, Client};
use nexus_remote::CallError as Failed;
use nexus_workbench::{diff_source, output_files, output_media, project_files};
use serde_json::Value;

/// How many times a call goes out when the server does not answer. A change has the same key each time, so it counts
/// once.
const TRIES: usize = 3;
/// The longest wait before a call that came too soon goes out again.
const LONGEST_WAIT: Duration = Duration::from_secs(5);
/// Nobody knows whether the change was made.
pub(crate) const ANSWER_LOST: &str = "The answer was lost, so this may have been done. Check before you try again.";

/// What a host's hello names for the calls that [`CoreWorkspace`] makes. A server with `fullWorkspace` does them all.
const FEATURES: [&str; 6] = [
    output_files::FEATURE,
    output_files::PIECES_FEATURE,
    output_files::WRITE_FEATURE,
    output_media::FEATURE,
    project_files::FEATURE,
    diff_source::FEATURE,
];

/// Whether [`CoreWorkspace`] does what a host names `feature` for.
pub(crate) fn covers(feature: &str) -> bool {
    FEATURES.contains(&feature)
}

/// `files` of a commit or its draft: only these. None: every change.
fn picked(args: &Value) -> Got<Option<Vec<String>>> {
    serde_json::from_value(args["files"].clone()).map_err(|_| Miss::Elsewhere)
}

/// Why a call has no answer.
#[derive(Debug)]
enum Miss {
    /// The server did not do it, and another way to the session's computer may.
    Elsewhere,
    /// The session's computer says no.
    Refused(Box<ErrorObject>),
    /// The same, in words made here.
    Said(String),
    /// The answer to a change was lost.
    Unheard,
}

type Got<T> = Result<T, Miss>;

fn said<T>(words: impl Into<String>) -> Got<T> {
    Err(Miss::Said(words.into()))
}

impl Miss {
    fn code(&self) -> Option<&str> {
        match self {
            Miss::Refused(error) => Some(&error.code),
            Miss::Elsewhere | Miss::Said(_) | Miss::Unheard => None,
        }
    }

    /// What goes with a refusal, by name.
    fn detail(&self, name: &str) -> Option<&Value> {
        match self {
            Miss::Refused(error) => error.nexus.as_ref()?.get(name),
            Miss::Elsewhere | Miss::Said(_) | Miss::Unheard => None,
        }
    }

    /// The failure, in words for the person: git's own when there are any. None: another way may do it.
    fn failed(self) -> Option<Failed> {
        let output = self.detail("output").and_then(Value::as_str).map(str::to_owned);
        match self {
            Miss::Elsewhere => None,
            Miss::Refused(error) => {
                let words = output.filter(|output| !output.is_empty()).unwrap_or(error.message);
                Some(Failed::Refused(words))
            }
            Miss::Said(words) => Some(Failed::Refused(words)),
            Miss::Unheard => Some(Failed::MaybeApplied(ANSWER_LOST.into())),
        }
    }
}

/// Whether a refusal says nothing of the session's folder: the server cannot reach it, or does not serve the call to
/// this app. Nothing was done.
pub(crate) fn not_served(code: &str) -> bool {
    matches!(
        code,
        "host_offline"
            | "computer_offline"
            | "unknown_call"
            | "session_not_found"
            | "session_deleted"
            | "session_local"
            | "session_ended"
            | "owner_only"
            | "client_scope"
            | "access_revoked"
            | "invalid_token"
            | "engine_signed_out"
            | "confirmation_required"
            | "rate_limited"
            | "file_too_large"
    )
}

/// One session on a server that has the `fullWorkspace` feature.
pub(crate) struct CoreWorkspace {
    client: Client,
    session: String,
    /// The session's folder, when the caller knows it.
    folder: Option<String>,
}

fn text<'a>(args: &'a Value, name: &str) -> Got<&'a str> {
    args[name].as_str().ok_or(Miss::Elsewhere)
}

fn json(value: impl serde::Serialize) -> Got<Value> {
    serde_json::to_value(value).map_err(|error| Miss::Said(error.to_string()))
}

impl CoreWorkspace {
    /// None: the server does not have all that the views need.
    pub(crate) fn new(client: Client, session: String) -> Option<CoreWorkspace> {
        let full = client.hello()?.features.contains(&Feature::FullWorkspace);
        full.then_some(CoreWorkspace {
            client,
            session,
            folder: None,
        })
    }

    /// Whether the server commits only the files that it is given.
    pub(crate) fn picks_files(&self) -> bool {
        let hello = self.client.hello();
        hello.is_some_and(|hello| hello.features.contains(&Feature::CommitFiles))
    }

    /// The same session, whose folder is `folder`.
    pub(crate) fn in_folder(self, folder: String) -> CoreWorkspace {
        CoreWorkspace {
            folder: Some(folder),
            ..self
        }
    }

    /// The answer of the workbench's `call` with `args`. None: this is no such call, or the server did not do it.
    pub(crate) async fn call(&self, call: &str, args: &Value) -> Option<Result<Value, Failed>> {
        let repo = args["repo"].as_str();
        let done = match call {
            "wb_files" => self.files().await,
            "wb_file_search" => self.search(args).await,
            "wb_file_read" => self.read_text(args).await,
            "wb_file_preview" => self.preview(args).await,
            "wb_file_media" => self.media(args).await,
            "wb_file_write" => self.write(args).await,
            "wb_changes" => self.changes(args).await,
            "wb_diff" => self.diff(args).await,
            "wb_turn_files" => self.turn_files(args).await,
            "wb_changed_turns" => self.changed_turns().await,
            "wb_diff_targets" => self.diff_targets().await,
            "wb_git_state" => self.git_state(repo).await,
            "wb_git_fetch" => self.fetch(repo).await,
            "wb_commit" => self.commit(repo, args).await,
            "wb_switch_branch" => self.switch_branch(repo, args).await,
            "wb_branch_create" => self.create_branch(repo, args).await,
            "wb_git_pull" => self.pull(repo, args).await,
            "wb_pull_request" => self.open_pull_request(args).await,
            "wb_draft_context" => self.draft_context(repo, args).await,
            "wb_pushed_branches" => self.pushed_branches().await,
            "wb_link_pull_request" | "wb_attach_pull_requests" | "wb_detach_pull_requests" | "wb_settle_merged" => {
                self.change_pull_requests(call, args).await
            }
            "wb_project_scripts" => self.project_commands().await,
            "wb_project_scripts_set" => self.set_project_commands(args).await,
            _ => return None,
        };
        match done {
            Ok(value) => Some(Ok(value)),
            Err(miss) => miss.failed().map(Err),
        }
    }

    /// Reads something. A read that gets no answer can go another way.
    async fn read<O: Operation>(&self, args: &O::Args) -> Got<O::Answer> {
        self.ask::<O>(args).await.map_err(|error| match error {
            CallError::Refused(error) if !not_served(&error.code) && error.kind != ErrorType::ServerError => {
                Miss::Refused(error)
            }
            _ => Miss::Elsewhere,
        })
    }

    /// Changes something, once. Without an answer it goes no other way, for the server may have done it.
    async fn change<O: Operation>(&self, args: &O::Args) -> Got<O::Answer> {
        self.ask::<O>(args).await.map_err(|error| match error {
            CallError::Refused(error) if not_served(&error.code) => Miss::Elsewhere,
            CallError::Refused(error) => Miss::Refused(error),
            CallError::NotConnected | CallError::TooLarge { .. } => Miss::Elsewhere,
            CallError::Lost | CallError::TimedOut | CallError::Unreadable(_) => Miss::Unheard,
        })
    }

    async fn ask<O: Operation>(&self, args: &O::Args) -> Result<O::Answer, CallError> {
        let mut tries = 1;
        loop {
            let error = match self.client.call::<O>(args).await {
                Ok(answer) => return Ok(answer),
                Err(error) => error,
            };
            // `host_offline` waits for no one here: the other way wakes the machine.
            let again = matches!(error, CallError::Lost | CallError::TimedOut) || error.code() == Some("rate_limited");
            let Some(wait) = error.retry_after(true).filter(|_| again && tries < TRIES) else {
                return Err(error);
            };
            tries += 1;
            tokio::time::sleep(wait.min(LONGEST_WAIT)).await;
        }
    }
}

#[cfg(test)]
#[path = "core_workspace_tests.rs"]
mod tests;
