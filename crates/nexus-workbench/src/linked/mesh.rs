//! The session mesh: this computer's sessions in Gateway's directory, and messages to and from sessions that run
//! elsewhere (another computer of the person's, a cloud machine, a bot run).
//!
//! On only when the app is signed in ([`crate::Host::bots_gateway`]) and Gateway serves it (`features.sessionMesh` in
//! the account). Off, nothing here calls Gateway and every local rule stays as it was.
//!
//! - **Publish.** Every [`TICK`] the loop reads the sessions another session may message here (orchestration on, not
//!   archived, not a side chat, the signed-in person's) and, when the list changed or [`REPUBLISH`] passed, puts it in
//!   the directory as a full list (`PUT /v1/directory/sessions` with `replace`): an archived session leaves it at the
//!   next tick. Metadata only: id, title, status and project name, never a message or a transcript. A session whose
//!   project is not trusted, or a review session, is left out: it may reach only its own tree.
//! - **Relay.** `message_session` to an id that is not a session here asks the directory, then sends through
//!   `POST /v1/mail` as the calling session (a mail token Gateway mints for it). Every local check on the caller runs
//!   first; Gateway applies the inbox's limits and the hop limit.
//! - **Receive.** A long-poll on the computer's inbox (`GET /v1/computers/{id}/inbox`) takes each `mail` item into the
//!   target session's inbox, as a message from that session, then acks it. The item's id is the message's key, so an
//!   item read twice is taken once. A cloud machine receives its mail as its next input, with no loop here.
//!
//! Nothing here logs a message's text.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_task::SpawnBoxed;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{OrchCode, OrchError, refuse};
use crate::event::InboxRelation;
use crate::store::ThreadRecord;
use crate::{Inner, Workbench};

/// Where the account says whether Gateway serves the mesh.
pub const FEATURE: &str = "/features/sessionMesh";
/// How often the loop looks for a change to publish, and reads the directory.
pub const TICK: Duration = Duration::from_secs(10);
/// How often an unchanged list is published again, so the directory never takes it for stale.
pub const REPUBLISH: Duration = Duration::from_secs(30 * 60);
/// How long the account's answer holds.
const FEATURE_TTL: Duration = Duration::from_secs(5 * 60);
/// How long one read of the computer's inbox waits on Gateway.
const INBOX_WAIT_S: u64 = 25;
/// How long a mail token is used: Gateway's live an hour.
const TOKEN_TTL: Duration = Duration::from_secs(50 * 60);
/// How long the loops wait after Gateway failed.
const BACKOFF: Duration = Duration::from_secs(30);
/// The most sessions one publish carries: Gateway's limit.
const MAX_PUBLISH: usize = 500;

/// What a refusal says when the mesh can't reach a session.
pub const UNREACHABLE: &str = "That session is not on this computer, and Nexus could not find it elsewhere.";

/// A session elsewhere, as Gateway's directory gives it (`DirectorySession`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEntry {
    pub id: String,
    /// `local`, `cloud` or `bot_run`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub computer_id: Option<String>,
    #[serde(default)]
    pub online: bool,
    /// `direct`, `held` or `ended`.
    #[serde(default)]
    pub reach: String,
}

/// What a relayed message did, as Gateway answered (`MailSent`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relayed {
    pub id: String,
    pub to: String,
    pub route: String,
    pub status: String,
    pub hop: u8,
}

/// The mesh's state on this workbench: in memory, rebuilt from Gateway after a restart.
#[derive(Debug, Default)]
pub(crate) struct Mesh {
    /// Whether Gateway serves it, and when that was read.
    served: Option<(bool, Instant)>,
    /// The directory as last read: the sessions elsewhere that the person's sessions may reach.
    directory: Vec<DirectoryEntry>,
    /// The list last published, and when.
    published: Option<(Vec<Value>, Instant)>,
    /// Each local session's mail token, and when it was minted.
    tokens: HashMap<String, (String, Instant)>,
    /// The loops run.
    started: bool,
}

/// One session as the directory takes it, from this computer's store.
fn published_entry(record: &ThreadRecord, project_name: Option<&str>) -> Value {
    let mut entry = json!({
        "id": record.summary.id,
        "title": record.summary.title.chars().take(200).collect::<String>(),
        "status": record.summary.status.as_str(),
    });
    if let Some(name) = project_name {
        entry["projectName"] = json!(name.chars().take(200).collect::<String>());
    }
    entry
}

/// Gateway's error code in an error answer, if any.
fn gateway_code(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(body)
        .ok()?
        .pointer("/error/code")?
        .as_str()
        .map(str::to_string)
}

/// A relay refused by Gateway, as the caller reads it.
fn refused(status: u16, body: &[u8]) -> OrchError {
    let code = gateway_code(body);
    let (orch, message) = match code.as_deref() {
        Some("mail_sender_full" | "mail_target_full") => (
            OrchCode::InboxFull,
            "Too many messages wait for that session: at most 20 from this session and 100 in all.",
        ),
        Some("mail_loop") => (
            OrchCode::Paused,
            "These sessions answered each other too many times: the message is not sent.",
        ),
        Some("session_ended") => (OrchCode::BadInput, "That session ended: it takes no message."),
        Some("session_not_found") => (OrchCode::BadInput, UNREACHABLE),
        _ if status == 404 => (OrchCode::BadInput, UNREACHABLE),
        _ => (OrchCode::Failed, "Nexus could not relay the message. Try again."),
    };
    let mut error = OrchError::new(orch, message);
    error.gateway_code = code;
    error
}

impl Workbench {
    fn mesh(&self) -> std::sync::MutexGuard<'_, Mesh> {
        self.inner.mesh.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Gateway, when the app is signed in and Gateway serves the mesh. The account is read at most every
    /// [`FEATURE_TTL`]; no answer reads as off.
    pub(crate) async fn mesh_gateway(&self) -> Option<nexus_client::Client> {
        let gateway = self.inner.host.bots_gateway()?;
        let cached = self
            .mesh()
            .served
            .filter(|(_, at)| at.elapsed() < FEATURE_TTL)
            .map(|(on, _)| on);
        let on = match cached {
            Some(on) => on,
            None => {
                let on = tokio::time::timeout(Duration::from_secs(5), gateway.get(nexus_client::account::TENANT))
                    .await
                    .is_ok_and(|answer| {
                        answer.is_ok_and(|me| me.pointer(FEATURE).and_then(Value::as_bool) == Some(true))
                    });
                self.mesh().served = Some((on, Instant::now()));
                on
            }
        };
        on.then_some(gateway)
    }

    /// Whether the mesh was on at its last read: the synchronous checks ([`Workbench::reach`]) go by it.
    pub(crate) fn mesh_on(&self) -> bool {
        self.inner.host.bots_gateway().is_some() && self.mesh().served.is_some_and(|(on, _)| on)
    }

    /// The directory entry `id`, as last read, when it is not a session here.
    pub(crate) fn directory_entry(&self, id: &str) -> Option<DirectoryEntry> {
        if !self.mesh_on() {
            return None;
        }
        self.mesh().directory.iter().find(|entry| entry.id == id).cloned()
    }

    /// The sessions elsewhere that the caller may message, as last read: none while the mesh is off or the caller
    /// may reach only its own tree.
    pub(crate) fn directory_for(&self, caller: &ThreadRecord) -> Vec<DirectoryEntry> {
        if !self.mesh_on() || self.tree_limit(caller).is_some() {
            return Vec::new();
        }
        let here: std::collections::HashSet<String> = self
            .threads()
            .map(|threads| threads.into_iter().map(|thread| thread.id).collect())
            .unwrap_or_default();
        self.mesh()
            .directory
            .iter()
            .filter(|entry| !here.contains(&entry.id) && entry.id != caller.summary.id && entry.reach != "ended")
            .cloned()
            .collect()
    }

    /// Starts the mesh's loops, once, when a Tokio runtime runs. Each loop holds the workbench only while it works, so
    /// it ends when the workbench is dropped.
    pub(crate) fn start_mesh(&self) {
        if !self.inner.host.session_mesh() || self.inner.host.bots_gateway().is_none() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        {
            let mut mesh = self.mesh();
            if mesh.started {
                return;
            }
            mesh.started = true;
        }
        runtime.spawn_boxed(directory_loop(Arc::downgrade(&self.inner)));
        if !self.inner.host.on_cloud_machine() {
            runtime.spawn_boxed(inbox_loop(Arc::downgrade(&self.inner)));
        }
    }

    /// The sessions here that the directory lists: those another session may message, of the signed-in person, in a
    /// trusted project and not a review.
    fn publishable(&self) -> Vec<Value> {
        let Ok(threads) = self.threads() else {
            return Vec::new();
        };
        let projects: HashMap<String, String> = self
            .store()
            .projects()
            .map(|projects| projects.into_iter().map(|project| (project.id, project.name)).collect())
            .unwrap_or_default();
        let mut entries = Vec::new();
        for thread in threads {
            if thread.archived || thread.side_chat || !thread.orchestration {
                continue;
            }
            if !self.peer_owned(&thread.id).unwrap_or(false) {
                continue;
            }
            let Ok(Some(record)) = self.reader().thread(&thread.id) else {
                continue;
            };
            if self.tree_limit(&record).is_some() {
                continue;
            }
            entries.push(published_entry(
                &record,
                projects.get(&thread.project_id).map(String::as_str),
            ));
            if entries.len() >= MAX_PUBLISH {
                break;
            }
        }
        entries.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        entries
    }

    /// One tick of the directory loop: publish when the list changed, and read the directory.
    async fn mesh_tick(&self, gateway: &nexus_client::Client) -> Result<(), String> {
        if !self.inner.host.on_cloud_machine() {
            let computer_id = self.computer_id().map_err(|error| error.to_string())?;
            let entries = self.publishable();
            let due = match &self.mesh().published {
                Some((last, at)) => *last != entries || at.elapsed() >= REPUBLISH,
                None => true,
            };
            if due {
                let body = json!({"computerId": computer_id, "sessions": entries, "replace": true});
                gateway
                    .put("/v1/directory/sessions", body)
                    .await
                    .map_err(|error| error.to_string())?;
                self.mesh().published = Some((entries, Instant::now()));
            }
        }
        let listed = gateway
            .get("/v1/directory/sessions?limit=200")
            .await
            .map_err(|error| error.to_string())?;
        let directory: Vec<DirectoryEntry> = listed
            .get("sessions")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        self.mesh().directory = directory;
        Ok(())
    }

    /// A mail token for local session `caller_id`, minted when there is none or it is old. None on a cloud machine:
    /// its own sign-in sends as its session.
    async fn mail_token(&self, gateway: &nexus_client::Client, caller_id: &str) -> Result<Option<String>, OrchError> {
        if self.inner.host.on_cloud_machine() {
            return Ok(None);
        }
        if let Some((token, _)) = self
            .mesh()
            .tokens
            .get(caller_id)
            .filter(|(_, at)| at.elapsed() < TOKEN_TTL)
        {
            return Ok(Some(token.clone()));
        }
        // The caller may not be in the directory yet: publish first.
        if let Err(error) = self.mesh_tick(gateway).await {
            eprintln!("nexus-workbench: session mesh: {error}");
        }
        let minted = gateway
            .post("/v1/mail/tokens", json!({"sessionId": caller_id}))
            .await
            .map_err(|_| {
                OrchError::new(
                    OrchCode::Failed,
                    "Nexus could not let this session send to sessions elsewhere. Try again.",
                )
            })?;
        let token = minted
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| OrchError::new(OrchCode::Failed, "Gateway gave no mail token."))?
            .to_string();
        self.mesh()
            .tokens
            .insert(caller_id.to_string(), (token.clone(), Instant::now()));
        Ok(Some(token))
    }

    /// Sends `text` from `caller` to `target_id`, a session elsewhere, through Gateway's mail relay. The caller's own
    /// checks ran; this adds the ones a peer message makes of its caller (Plan only, a halt, a confined tree).
    pub(crate) async fn relay_mail(
        &self,
        caller: &ThreadRecord,
        target_id: &str,
        text: &str,
    ) -> Result<Relayed, OrchError> {
        let Some(gateway) = self.mesh_gateway().await else {
            return refuse(OrchCode::BadInput, super::messages::UNAVAILABLE);
        };
        if let Some(limit) = self.tree_limit(caller) {
            return refuse(OrchCode::ProjectUntrusted, limit);
        }
        self.peer_caller_checks(caller)?;
        let text = text.trim();
        if text.is_empty() || text.chars().count() > super::MAX_PROMPT {
            return refuse(
                OrchCode::BadInput,
                format!("A message has 1 to {} characters.", super::MAX_PROMPT),
            );
        }
        let mut headers = Vec::new();
        if let Some(token) = self.mail_token(&gateway, &caller.summary.id).await? {
            headers.push(("x-nexus-mail-token".to_string(), token));
        }
        let body = serde_json::to_vec(&json!({"to": target_id, "body": text})).map_err(|e| e.to_string())?;
        let exchange = gateway
            .exchange(Method::POST, "/v1/mail", &headers, Some(body.into()))
            .await
            .map_err(|_| OrchError::new(OrchCode::Failed, "Nexus could not reach Gateway to relay the message."))?;
        if exchange.status == 401 {
            // The token expired early (Gateway restarted its clock, say): mint again next time.
            self.mesh().tokens.remove(&caller.summary.id);
        }
        if !(200..300).contains(&exchange.status) {
            return Err(refused(exchange.status, &exchange.body));
        }
        serde_json::from_slice(&exchange.body).map_err(|error| OrchError::from(error.to_string()))
    }

    /// Takes one `mail` item of the computer's inbox into its target's inbox. What the ack's result says.
    fn take_mail(&self, item_id: &str, payload: &Value) -> Value {
        let target = payload.get("to").and_then(Value::as_str).unwrap_or_default();
        let body = payload.get("body").and_then(Value::as_str).unwrap_or_default();
        // Answers go to `replyTo`, which is the sender unless the sender named another session.
        let sender = payload
            .get("replyTo")
            .and_then(Value::as_str)
            .or_else(|| payload.pointer("/from/id").and_then(Value::as_str))
            .unwrap_or_default();
        let title = payload
            .pointer("/from/title")
            .and_then(Value::as_str)
            .filter(|title| !title.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("session {sender}"));
        let Ok(Some(record)) = self.reader().thread(target) else {
            return json!({"taken": false, "why": "no_such_session"});
        };
        if record.summary.archived || !record.summary.orchestration || !self.peer_owned(target).unwrap_or(false) {
            return json!({"taken": false, "why": "unavailable"});
        }
        if self.tree_limit(&record).is_some() {
            return json!({"taken": false, "why": "confined"});
        }
        match self.reader().inbox_keyed(sender, target, item_id, crate::now_ms()) {
            Ok(Some(_)) => return json!({"taken": true, "repeat": true}),
            Ok(None) => {}
            Err(error) => return json!({"taken": false, "why": error.to_string()}),
        }
        let taken = self.inbox_accept(
            sender,
            &title,
            target,
            InboxRelation::Peer,
            body,
            super::inbox::Taken {
                counted: false,
                key: Some(item_id),
                next_turn_only: false,
                setup_authority: None,
            },
        );
        match taken {
            Ok(id) => {
                self.poke_inbox(target);
                json!({"taken": true, "messageId": id.0})
            }
            Err(error) => json!({"taken": false, "why": error.message}),
        }
    }
}

/// Publishes and reads the directory every [`TICK`] while the mesh is on.
async fn directory_loop(inner: std::sync::Weak<Inner>) {
    loop {
        let Some(workbench) = inner.upgrade().map(|inner| Workbench { inner }) else {
            return;
        };
        let wait = match workbench.mesh_gateway().await {
            None => FEATURE_TTL,
            Some(gateway) => match workbench.mesh_tick(&gateway).await {
                Ok(()) => TICK,
                Err(error) => {
                    eprintln!("nexus-workbench: session mesh: {error}");
                    BACKOFF
                }
            },
        };
        drop(workbench);
        tokio::time::sleep(wait).await;
    }
}

/// Reads the computer's inbox and takes its mail while the mesh is on.
async fn inbox_loop(inner: std::sync::Weak<Inner>) {
    loop {
        let Some(workbench) = inner.upgrade().map(|inner| Workbench { inner }) else {
            return;
        };
        let (Some(gateway), Ok(computer_id)) = (workbench.mesh_gateway().await, workbench.computer_id()) else {
            drop(workbench);
            tokio::time::sleep(FEATURE_TTL).await;
            continue;
        };
        drop(workbench);
        let path = format!("/v1/computers/{computer_id}/inbox?wait={INBOX_WAIT_S}");
        let items = match gateway.get(&path).await {
            Ok(answer) => answer
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            Err(error) => {
                eprintln!("nexus-workbench: session mesh inbox: {error}");
                tokio::time::sleep(BACKOFF).await;
                continue;
            }
        };
        let Some(workbench) = inner.upgrade().map(|inner| Workbench { inner }) else {
            return;
        };
        let mut took = false;
        let left = !items.is_empty();
        for item in items {
            let (Some(id), Some(kind)) = (
                item.get("id").and_then(Value::as_str),
                item.get("kind").and_then(Value::as_str),
            ) else {
                continue;
            };
            // Another kind is another part's to take (an app action): it stays for it.
            if kind != "mail" {
                continue;
            }
            let result = workbench.take_mail(id, item.get("payload").unwrap_or(&Value::Null));
            let ack = format!("/v1/computers/{computer_id}/inbox/{id}/ack");
            if let Err(error) = gateway.post(&ack, json!({"result": result})).await {
                eprintln!("nexus-workbench: session mesh inbox ack: {error}");
            }
            took = true;
        }
        drop(workbench);
        // Only items of other kinds wait: Gateway answers at once while they do, so read again after a tick.
        if left && !took {
            tokio::time::sleep(TICK).await;
        }
    }
}

#[cfg(test)]
#[path = "mesh_tests.rs"]
mod tests;
