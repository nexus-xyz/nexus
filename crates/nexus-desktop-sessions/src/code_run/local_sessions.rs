//! The Desktop session interface. The shared Engine sees built-in sessions only.

use nexus_host::custom_agents::NewSession;
use nexus_remote::engine::Engine;
use nexus_workbench::{
    api::{CreateArgs, StartAuthority, UpdateArgs},
    event::{Decision, PermissionMode, SessionAgent, StoredEvent, ThreadSummary, Via},
    harness::harness,
    local_acp::{LOCAL_ONLY, SessionIdentity, is_custom_thread_id},
};
use serde_json::{Map, Value};
use std::sync::Arc;

use super::session_logs::SessionLogs;
use super::{AcpRunner, CodeRunner, local_session_projection as project, upload};
use crate::{
    attachments::Draft,
    services::{browser_calls::Guard, model::title_from},
};

const LOCAL_SETTINGS: &str = "This setting is unavailable for custom ACP sessions.";

#[derive(Clone, Debug)]
pub struct LocalSession {
    /// A saved custom session can outlive the profile ID format this version understands.
    pub identity: Option<SessionIdentity>,
    pub summary: ThreadSummary,
    pub profile_name: Option<String>,
    pub profile_icon: Option<nexus_desktop_ui::profile_mark::ProfileImage>,
}

impl LocalSession {
    fn builtin(summary: ThreadSummary) -> Result<Self, String> {
        Ok(Self {
            identity: Some(SessionIdentity::new(summary.agent, None)?),
            summary,
            profile_name: None,
            profile_icon: None,
        })
    }
}

#[derive(Clone)]
pub struct LocalSessions {
    engine: Engine,
    acp: Option<AcpRunner>,
    keep_running: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The engine over the core protocol, for what the person does. None: the older way only.
    core: Option<Arc<SessionLogs>>,
}

impl CodeRunner {
    pub fn sidebar_sessions(&self) -> Option<LocalSessions> {
        (self.host.acp_proposals.is_ok() && self.commands_in_process()).then(|| self.local_sessions())
    }

    /// How many messages wait in session `thread_id` of this computer; None when this app cannot say.
    pub fn waiting_message_count(&self, thread_id: &str) -> Option<usize> {
        self.api.waiting_message_count(thread_id)
    }

    /// The messages that wait in each session of this computer that has any.
    pub fn waiting_message_counts(&self) -> std::collections::HashMap<String, usize> {
        self.api.waiting_message_counts()
    }

    pub fn local_sessions(&self) -> LocalSessions {
        let sessions = LocalSessions::new(self.api.clone(), self.acp_runner(), self.keep_running.clone());
        LocalSessions {
            core: Some(self.session_logs()),
            ..sessions
        }
    }
}

impl LocalSessions {
    pub(crate) fn new(
        engine: Engine,
        acp: Option<AcpRunner>,
        keep_running: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Self {
        let acp = if engine.remote().is_none() { acp } else { None };
        Self {
            engine,
            acp,
            keep_running,
            core: None,
        }
    }

    pub(crate) fn custom_enabled(&self) -> Option<&AcpRunner> {
        self.acp.as_ref().filter(|_| !(self.keep_running)())
    }

    fn custom_for(&self, id: &str) -> Result<Option<&AcpRunner>, String> {
        if is_custom_thread_id(id) {
            Ok(Some(self.custom_enabled().ok_or(LOCAL_ONLY)?))
        } else {
            Ok(None)
        }
    }

    /// Read launch availability from the same registry view as outside access.
    pub async fn profiles(&self) -> Result<Vec<super::AcpProfileStatus>, String> {
        let keep_running = self.keep_running.clone();
        self.acp
            .as_ref()
            .ok_or(LOCAL_ONLY)?
            .profiles_guarded(Arc::new(move || !keep_running()))
            .await
    }

    pub async fn list(&self) -> Result<Vec<LocalSession>, String> {
        let (threads, _, _) = self.engine.sessions().await?;
        Ok(self.list_from(threads, None).await)
    }

    /// A window reads built-ins from its own scope, including any account-free rows it already shows.
    pub(crate) async fn list_from(
        &self,
        threads: Vec<ThreadSummary>,
        sidebar_epoch: Option<uuid::Uuid>,
    ) -> Vec<LocalSession> {
        let mut sessions: Vec<_> = threads
            .into_iter()
            .map(|summary| {
                let identity = SessionIdentity::new(summary.agent, None)
                    .map_err(|error| {
                        log::warn!("Could not identify built-in session {}: {error}", summary.id);
                    })
                    .ok();
                LocalSession {
                    identity,
                    summary,
                    profile_name: None,
                    profile_icon: None,
                }
            })
            .collect();
        sessions.extend(self.custom_rows(sidebar_epoch).await);
        sessions
    }

    pub(crate) async fn custom_rows(&self, sidebar_epoch: Option<uuid::Uuid>) -> Vec<LocalSession> {
        let Some(acp) = self.custom_enabled() else {
            return Vec::new();
        };
        match acp.session_rows(sidebar_epoch).await {
            Ok(rows) if self.custom_enabled().is_some() => {
                let sidebar = sidebar_epoch.is_some();
                return rows
                    .into_iter()
                    .map(|row| super::acp_sessions::session_row(row, sidebar))
                    .collect();
            }
            Err(error) if error != LOCAL_ONLY => log::warn!("Could not list local ACP sessions: {error}"),
            _ => {}
        }
        Vec::new()
    }

    /// The in-memory ticket for the account admitted in this window's scope.
    pub fn sidebar_epoch(&self, scope: &str) -> Option<uuid::Uuid> {
        self.acp.as_ref()?.sidebar_epoch(scope)
    }

    pub async fn has_events_after(&self, id: String, after: i64) -> Result<bool, String> {
        self.custom_for(&id)?
            .ok_or(LOCAL_ONLY)?
            .read_history(move |history| history.has_events_after(&id, after))
            .await
    }

    pub(super) async fn delete_custom(&self, id: String) -> Result<(), String> {
        self.custom_for(&id)?.ok_or(LOCAL_ONLY)?.delete(id).await
    }

    pub async fn transcript(
        &self,
        id: String,
        start: Option<i64>,
        older: bool,
    ) -> Result<crate::code::Transcript, String> {
        let mut events = self.events(id, 0).await?;
        let from = match start {
            Some(start) => events.partition_point(|event| event.seq < start),
            None => events.len().saturating_sub(crate::code::EVENTS),
        };
        let from = if older {
            from.saturating_sub(crate::code::EVENTS)
        } else {
            from
        };
        let mut transcript = crate::code::Transcript::of_delivered(
            events.drain(from..).map(|row| (row.seq, row.at, row.event)).collect(),
        );
        // A damaged event without a sequence can be placed before the first numbered event.
        transcript.more = from > 0;
        Ok(transcript)
    }

    pub async fn resolve(&self, id: &str) -> Result<LocalSession, String> {
        if let Some(acp) = self.custom_for(id)? {
            let id = id.to_owned();
            let session = acp
                .read_history(move |history| history.thread(&id).map(project::session))
                .await?;
            self.custom_enabled().ok_or(LOCAL_ONLY)?;
            return Ok(session);
        }
        let (threads, _, _) = self.engine.sessions().await?;
        let summary = threads
            .into_iter()
            .find(|thread| thread.id == id)
            .ok_or_else(|| format!("No such session: {id}."))?;
        LocalSession::builtin(summary)
    }

    pub async fn events(&self, id: String, after: i64) -> Result<Vec<StoredEvent>, String> {
        if let Some(acp) = self.custom_for(&id)? {
            let events = acp.events(id.clone()).await?;
            self.custom_enabled().ok_or(LOCAL_ONLY)?;
            return Ok(project::events(&id, after, events));
        }
        if let Some(core) = &self.core
            && let Some(events) = core.log_after(&id, after).await
        {
            return Ok(events);
        }
        self.engine.thread_events(id, after).await
    }

    pub(crate) async fn latest_events(&self, id: String, limit: usize) -> Result<Vec<StoredEvent>, String> {
        let Some(acp) = self.custom_for(&id)? else {
            return self.engine.latest_events(id, limit).await;
        };
        let thread = id.clone();
        let events = acp
            .read_history(move |history| history.latest_events(&thread, limit))
            .await?;
        self.custom_enabled().ok_or(LOCAL_ONLY)?;
        Ok(project::events(&id, 0, events))
    }

    pub async fn start(
        &self,
        identity: SessionIdentity,
        args: CreateArgs,
        branch_prefix: Option<String>,
        source: Option<&StartAuthority>,
        current: Option<Guard>,
    ) -> Result<LocalSession, String> {
        if identity.agent().as_str() != args.agent {
            return Err("The session agent does not match the requested identity.".into());
        }
        match identity {
            SessionIdentity::Builtin(_) => LocalSession::builtin(
                self.engine
                    .thread_create_at_scope(args, branch_prefix, source, current.as_deref())
                    .await?,
            ),
            SessionIdentity::Acp(profile) => {
                let keep_running = self.keep_running.clone();
                let valid: Guard = Arc::new(move || !keep_running() && current.as_ref().is_none_or(|valid| valid()));
                let acp = self.custom_enabled().ok_or(LOCAL_ONLY)?;
                let behavior = harness(identity.agent());
                check_model(args.model.is_some(), args.effort.is_some(), args.fast)?;
                if !args.permission_mode.is_empty() && args.permission_mode != behavior.default_mode().as_str() {
                    check_mode(&args.permission_mode)?;
                }
                if args.via != Via::Subscription.as_str()
                    || args.provider.is_some()
                    || args.worktree.is_some()
                    || args.orchestration == Some(true)
                    || args.name.is_some()
                    || args.request_id.is_some()
                {
                    return Err(LOCAL_SETTINGS.into());
                }
                check_attachments(!args.images.is_empty(), !args.files.is_empty())?;
                if args.text.trim().is_empty() {
                    return Err("Write a first message for the agent.".into());
                }
                let new = NewSession {
                    profile,
                    project: args.project_id,
                    title: title_from(&args.text),
                    prompt: args.text,
                };
                let thread = acp.start(new, source.cloned(), Some(valid)).await?;
                self.custom_enabled().ok_or(LOCAL_ONLY)?;
                Ok(project::session(thread))
            }
        }
    }

    pub async fn send(
        &self,
        id: &str,
        text: &str,
        attachments: &Draft,
        queued: bool,
        authority: Option<String>,
    ) -> Result<(), String> {
        if let Some(acp) = self.custom_for(id)? {
            check_attachments(!attachments.images.is_empty(), !attachments.files.is_empty())?;
            // The ACP runtime already queues prompts behind the current turn.
            if text.trim().is_empty() {
                return Err("The message is empty.".into());
            }
            return acp.prompt(id.to_owned(), text.trim_end().to_owned()).await;
        }
        if let Some(core) = &self.core
            && let Some(sent) = core.send(id, text, attachments, queued, authority.clone()).await
        {
            return sent;
        }
        let files = upload(&self.engine, id, attachments).await?;
        let images = crate::attachments::session_images(attachments);
        let send = self.engine.send_files_as(id, text, images, files, queued);
        nexus_workbench::app_actions::mcp::with_desktop_input(authority, send).await
    }

    pub async fn interrupt(&self, id: String) -> Result<(), String> {
        if let Some(acp) = self.custom_for(&id)? {
            return acp.interrupt(id).await;
        }
        if let Some(core) = &self.core
            && let Some(stopped) = core.interrupt(&id, || true).await
        {
            return stopped;
        }
        self.engine.interrupt(&id).await
    }

    pub async fn stop(&self, id: String) -> Result<(), String> {
        if let Some(acp) = self.custom_for(&id)? {
            return acp.stop(id).await;
        }
        if let Some(core) = &self.core
            && let Some(stopped) = core.stop(&id, false).await
        {
            return stopped;
        }
        self.engine.stop(&id).await
    }

    pub async fn interrupt_guarded(&self, id: String, valid: Guard) -> Result<(), String> {
        if let Some(acp) = self.custom_for(&id)? {
            let keep_running = self.keep_running.clone();
            return acp
                .interrupt_guarded(id, Arc::new(move || !keep_running() && valid()))
                .await;
        }
        if let Some(core) = &self.core
            && let Some(stopped) = core.interrupt(&id, || valid()).await
        {
            return stopped;
        }
        self.engine.interrupt_guarded(&id, valid.as_ref()).await
    }

    pub(crate) async fn pending_custom_approvals(&self, id: String) -> Result<Vec<String>, String> {
        let acp = self.custom_for(&id)?.ok_or(LOCAL_ONLY)?;
        let pending = acp.pending_approvals(id).await?;
        self.custom_enabled().ok_or(LOCAL_ONLY)?;
        Ok(pending)
    }

    pub async fn approve(
        &self,
        id: String,
        request: String,
        decision: Decision,
        message: Option<String>,
        suggestion: Option<usize>,
        answers: Option<Map<String, Value>>,
    ) -> Result<(), String> {
        if let Some(acp) = self.custom_for(&id)? {
            if !matches!(decision, Decision::Allow | Decision::Deny)
                || message.is_some()
                || suggestion.is_some()
                || answers.is_some()
            {
                return Err(LOCAL_SETTINGS.into());
            }
            return acp.decide(id, request, decision == Decision::Allow).await;
        }
        if let Some(core) = &self.core
            && let Some(answered) = core
                .answer(&id, &request, decision, message.clone(), suggestion, answers.as_ref())
                .await
        {
            return answered;
        }
        self.engine
            .approve(id, request, decision, message, suggestion, answers)
            .await
    }

    /// What the person changes about a session, as [`LocalSessions::update`] and over the core protocol where it has
    /// the words.
    pub(super) async fn change(&self, args: UpdateArgs) -> Result<(), String> {
        if !is_custom_thread_id(&args.thread_id)
            && let Some(core) = &self.core
            && let Some(changed) = core.change_session(&args).await
        {
            return changed;
        }
        self.update(args).await.map(drop)
    }

    pub async fn update(&self, args: UpdateArgs) -> Result<LocalSession, String> {
        let Some(acp) = self.custom_for(&args.thread_id)? else {
            return LocalSession::builtin(self.engine.thread_update(args).await?);
        };
        let UpdateArgs {
            thread_id,
            archived,
            pinned,
            name,
            title,
            model,
            effort,
            permission_mode,
            fast,
            orchestration,
            continue_at_reset,
            snoozed_until,
            keep_listed,
            settled,
            account,
        } = args;
        if let Some(mode) = permission_mode {
            check_mode(&mode)?;
        }
        check_model(model.is_some(), effort.is_some(), fast)?;
        if account.is_some() && harness(SessionAgent::Acp).accounts().is_none() {
            return Err("This session does not run on a plan account.".into());
        }
        if continue_at_reset == Some(true) {
            return Err("This session is not waiting for a plan's usage limit to reset.".into());
        }
        if orchestration.is_some() || snoozed_until.is_some() || keep_listed.is_some() || settled.is_some() {
            return Err(LOCAL_SETTINGS.into());
        }
        let name = name.map(|name| Some(name).filter(|name| !name.is_empty()));
        let thread = acp.update_details(thread_id, archived, pinned, name, title).await?;
        self.custom_enabled().ok_or(LOCAL_ONLY)?;
        Ok(project::session(thread))
    }
}

fn check_model(model: bool, effort: bool, fast: Option<bool>) -> Result<(), String> {
    let agent = SessionAgent::Acp;
    let behavior = harness(agent);
    if fast == Some(true) && !nexus_workbench::driver::fast_allowed(agent, Via::Subscription) {
        return Err("Fast mode is for Claude Code, and for Codex on your ChatGPT plan.".into());
    }
    if (model && !behavior.reads_model_catalog()) || (effort && !behavior.session_features().effort_selection) {
        return Err(LOCAL_SETTINGS.into());
    }
    Ok(())
}

fn check_mode(mode: &str) -> Result<(), String> {
    let mode = PermissionMode::parse(mode).ok_or_else(|| format!("Unknown permission mode {mode}."))?;
    nexus_workbench::driver::check_mode(SessionAgent::Acp, mode, None)
}

const NO_IMAGES: &str = " does not support images. Remove the image and send the message again.";

pub(super) fn attachment_error_for_display(error: String) -> String {
    if error.strip_prefix(harness(SessionAgent::Acp).label()) == Some(NO_IMAGES) {
        return format!("{}{NO_IMAGES}", crate::code::CUSTOM_AGENT_LABEL);
    }
    error
}

pub(super) fn check_attachments(images: bool, files: bool) -> Result<(), String> {
    if images {
        return Err(format!("{}{NO_IMAGES}", harness(SessionAgent::Acp).label()));
    }
    if files {
        return Err("This computer cannot save shared files for a local provider session.".into());
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[path = "local_sessions_tests.rs"]
mod tests;
