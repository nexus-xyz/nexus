//! Messages between sessions that did not start each other (`message_session` to any session), the sessions a session
//! may message (`list_sessions` with `all`), and a one-shot subscription to another session's next result
//! (`subscribe_session`).
//!
//! A message to a direct child keeps [`Workbench::message_child`]'s rules. One to any other session in the organization
//! says who wrote it and how to answer, and counts as an automatic turn in both sessions' trees: two sessions that
//! answer each other pause both trees at the turn limit until the person writes. A subscription lives in memory: when
//! the session it names finishes a turn, its last message waits in the subscriber's inbox as a `subscription` note
//! (`store::inbox_notes`). It goes to the subscriber as a message from that session once the subscriber is idle, under
//! the same turn limit. The note shows in no transcript: the "Subscribed result" turn is what the subscriber sees.

use std::collections::HashMap;

use serde::Serialize;

use super::results::{FORGED, RESULTS_HEADER, SessionResult};
use super::{Halt, MAX_PROMPT, OrchCode, OrchError, refuse};
use crate::event::{InboxStatus, Sender, SessionAgent, StoredEvent, ThreadStatus, WbEvent};
use crate::session_owner::Maker;
use crate::store::{InboxKind, InboxRow, ThreadRecord};
use crate::{SendContext, Workbench};

pub(crate) const UNAVAILABLE: &str = "That session is unavailable for messages in this account.";

/// The subscriptions, in memory: they end with the app. A result they caught waits in its subscriber's inbox as a
/// `subscription` note (`store::inbox_notes`), so it survives a restart.
#[derive(Debug, Default)]
pub(crate) struct Subscriptions {
    /// The sign-ins they were made under, by scope and identity: the current one, and the background ones of the same
    /// person ([`crate::sign_ins`]).
    principals: Vec<(String, Option<String>)>,
    by_target: HashMap<String, HashMap<String, i64>>,
    /// The session mesh's directory and mail tokens: the signed-in person's too ([`super::mesh`]).
    pub(super) mesh: super::mesh::Mesh,
}

impl Subscriptions {
    /// Follows a sign-in change to `current`: the subscriptions stay while one of their sign-ins is `current` or in
    /// `background`, which only the same person's switch keeps. Else they all go. The mesh's state is the current
    /// sign-in's alone: any change of it starts the mesh over ([`super::mesh::Mesh::after_sign_in`]).
    fn follow(&mut self, current: (String, Option<String>), background: &[(String, String)]) {
        let held = |(scope, identity): &(String, Option<String>)| {
            identity
                .as_ref()
                .is_some_and(|identity| background.iter().any(|kept| kept.0 == *scope && kept.1 == *identity))
        };
        if self.principals.first() == Some(&current) {
            return;
        }
        self.mesh = self.mesh.after_sign_in();
        let kept = self
            .principals
            .iter()
            .any(|principal| *principal == current || held(principal));
        if !kept {
            self.by_target.clear();
        }
        let mut principals = vec![current];
        principals.extend(self.principals.drain(..).filter(|principal| kept && held(principal)));
        self.principals = principals;
    }
}

/// How `message_session` handed a message over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    /// The session was idle: the message started its turn.
    Started,
    /// The session was at work: the message waits in its inbox and goes out at its next idle point.
    Queued,
    /// A running direct child on an agent that takes steers: it reads the message at its next step.
    Steered,
}

/// A message `message_session` took: its id in the recipient's inbox (`message_id`, an `InboxId`), and how it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SentMessage {
    pub message_id: Option<i64>,
    pub status: MessageStatus,
    /// This send requested cancellation of the child's active turn.
    pub interrupted: bool,
    /// A retry with a key already used: the first message's state now. Nothing was sent again, and no turn counted.
    /// None for a new message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<InboxStatus>,
}

impl SentMessage {
    pub(crate) fn of(accepted: super::inbox::Accepted) -> Self {
        SentMessage {
            message_id: Some(accepted.id.0),
            status: if accepted.delivered {
                MessageStatus::Started
            } else {
                MessageStatus::Queued
            },
            interrupted: accepted.interrupted,
            repeat: None,
        }
    }

    /// The answer to a retry that found message `row`.
    pub(crate) fn repeat(row: &InboxRow) -> Self {
        SentMessage {
            message_id: Some(row.id),
            status: if row.state == InboxStatus::Pending {
                MessageStatus::Queued
            } else {
                MessageStatus::Started
            },
            interrupted: false,
            repeat: Some(row.state),
        }
    }

    /// The state `inbox_send` names: the first message's state on a retry, else `pending` or `delivered`.
    pub fn inbox_state(&self) -> InboxStatus {
        match (self.repeat, self.status) {
            (Some(state), _) => state,
            (None, MessageStatus::Queued) => InboxStatus::Pending,
            (None, MessageStatus::Started | MessageStatus::Steered) => InboxStatus::Delivered,
        }
    }
}

/// A session `list_sessions` with `all` gives: one the caller may message.
#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub name: Option<String>,
    pub title: String,
    pub agent: SessionAgent,
    pub status: ThreadStatus,
    pub project_id: String,
    /// It is this session's own child.
    pub started_by_you: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageTiming {
    Normal,
    Interrupt,
}

/// A session whose folder is gone never runs again, so its inbox takes no message: it would wait there for nothing.
/// The sender reads this, so the words name no path of another session's.
pub(super) fn has_folder(workbench: &Workbench, target: &ThreadRecord) -> Result<(), OrchError> {
    if crate::gone_folder::refuse_message(workbench, target).is_ok() {
        return Ok(());
    }
    refuse(
        OrchCode::BadInput,
        "That session's folder is not there any more, so it can't run any more.",
    )
}

impl Workbench {
    pub(super) fn subscriptions(&self) -> std::sync::MutexGuard<'_, Subscriptions> {
        let principal = (self.config().scope, self.inner.host.session_choice_identity());
        // Read before the lock: it takes no other.
        let background = crate::sign_ins::background(&*self.inner.host);
        let mut subs = self.inner.subscriptions.lock().unwrap_or_else(|p| p.into_inner());
        subs.follow(principal, &background);
        subs
    }

    /// Sends session `target_id` a message from `caller_id` (`message_session`): as [`Workbench::message_child`] to a
    /// direct child, else as a message from another session.
    ///
    /// The message goes to the target's inbox (`linked::inbox`): a session at work, starting or stopping takes it at
    /// its next idle point ([`MessageStatus::Queued`]).
    ///
    /// Refused, besides the caller's own checks (`org_mismatch`, `off`, `plan_mode`, `halted`): the caller itself, an
    /// unknown or archived session, or bad text (`bad_input`); a halted target (`halted`); either tree paused
    /// (`paused`); a full inbox (`inbox_full`).
    ///
    /// The `message_session` tool, an alias of `inbox_send` for one release: [`Workbench::send_to_session`] with no
    /// key.
    pub async fn message_session(
        &self,
        caller_id: &str,
        target_id: &str,
        text: &str,
    ) -> Result<SentMessage, OrchError> {
        self.send_to_session(caller_id, target_id, text, None).await
    }

    /// `inbox_send`: [`Workbench::message_session`], with the sender's optional `key`. A send with a key this sender
    /// already used for this target sends nothing and counts no turn: it answers with that message's id and state
    /// ([`SentMessage::repeat`]).
    pub async fn send_to_session(
        &self,
        caller_id: &str,
        target_id: &str,
        text: &str,
        key: Option<&str>,
    ) -> Result<SentMessage, OrchError> {
        self.send_to_session_with_timing(caller_id, target_id, text, key, MessageTiming::Normal, None)
            .await
    }

    pub(crate) async fn send_to_session_with_timing(
        &self,
        caller_id: &str,
        target_id: &str,
        text: &str,
        key: Option<&str>,
        timing: MessageTiming,
        origin: Option<&crate::app_actions::setup_rights::Origin>,
    ) -> Result<SentMessage, OrchError> {
        if self.direct_child(caller_id, target_id).is_ok() {
            return self
                .message_child_keyed(caller_id, target_id, text, key, timing, origin)
                .await;
        }
        if timing == MessageTiming::Interrupt {
            return refuse(OrchCode::BadInput, "interrupt is only for a direct local child.");
        }
        let gate = self.creation_gate(&super::halts::message_gate(target_id));
        let _gate = gate.lock().await;
        let caller = self.orchestrating_parent(caller_id)?;
        // Not a session here: one elsewhere, through Gateway's mail relay, when the session mesh is on (`mesh`).
        if self.reader().thread(target_id)?.is_none() && super::mesh::mesh_gateway(self).await.is_some() {
            if text.trim_start().starts_with(RESULTS_HEADER) {
                return refuse(OrchCode::BadInput, FORGED);
            }
            super::mesh::relay_mail(self, &caller, target_id, text).await?;
            return Ok(SentMessage {
                message_id: None,
                status: MessageStatus::Queued,
                interrupted: false,
                repeat: None,
            });
        }
        let target = self.other_session(&caller, target_id)?;
        self.allow_nexus(&caller, target.summary.agent)?;
        if let Some(row) = self.inbox_repeat(caller_id, target_id, key)? {
            return Ok(SentMessage::repeat(&row));
        }
        self.peer_reach(&caller, &target)?;
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_PROMPT {
            return refuse(
                OrchCode::BadInput,
                format!("A message has 1 to {MAX_PROMPT} characters."),
            );
        }
        if text.starts_with(RESULTS_HEADER) {
            return refuse(OrchCode::BadInput, FORGED);
        }
        // The message waits in the target's inbox until it is idle: at once when it is idle now (`linked::inbox`).
        let roots = self.count_turn(&[&caller, &target])?;
        let accepted = self.inbox_send(&caller, &target, text, &roots, key).await?;
        self.show_pauses(&roots);
        Ok(SentMessage::of(accepted))
    }

    /// Whether `caller_id` may message `target_id` now: every check a send makes before it reads the text, the same
    /// code [`Workbench::send_to_session`] runs, so `list_sessions`' reach and a send cannot disagree. A retry with a
    /// used key and a tree's turn limit are left out: they depend on the message.
    pub fn reach(&self, caller_id: &str, target_id: &str) -> Result<(), OrchError> {
        if self.direct_child(caller_id, target_id).is_ok() {
            let (parent, child) = self.child_pair(caller_id, target_id)?;
            return self.child_reach(&parent, &child);
        }
        let caller = self.orchestrating_parent(caller_id)?;
        // A session elsewhere in the directory (`mesh`): the caller's own checks; Gateway makes the rest.
        if self.reader().thread(target_id)?.is_none() && super::mesh::directory_entry(self, target_id).is_some() {
            if let Some(limit) = self.tree_limit(&caller) {
                return refuse(OrchCode::ProjectUntrusted, limit);
            }
            return self.peer_caller_checks(&caller);
        }
        let target = self.other_session(&caller, target_id)?;
        self.peer_reach(&caller, &target)
    }

    /// The sessions elsewhere that `caller_id` may message (`list_sessions` with `all`, its `elsewhere`): the
    /// directory as last read, none while the session mesh is off (`mesh`).
    pub fn list_sessions_elsewhere(&self, caller_id: &str) -> Result<Vec<super::mesh::DirectoryEntry>, OrchError> {
        let caller = self.orchestrating_parent(caller_id)?;
        Ok(super::mesh::directory_for(self, &caller))
    }

    /// A peer message's checks on its caller alone: Plan only, and a halt.
    pub(crate) fn peer_caller_checks(&self, caller: &ThreadRecord) -> Result<(), OrchError> {
        let mut chain = vec![caller.clone()];
        chain.extend(self.ancestors(caller)?);
        if self.mode_ceiling(&chain) == Some(crate::PermissionMode::Plan) {
            return refuse(
                OrchCode::PlanMode,
                "A session in Plan only can't message other sessions.",
            );
        }
        if let Some(halt) = Halt::of(caller) {
            return refuse(OrchCode::Halted, super::halts::refusal(halt));
        }
        Ok(())
    }

    /// A send's checks on a caller and a peer that [`Workbench::other_session`] admitted: Plan only, a halt, a
    /// permission level above the caller's, and a target the person stopped.
    fn peer_reach(&self, caller: &ThreadRecord, target: &ThreadRecord) -> Result<(), OrchError> {
        self.allow_nexus(caller, target.summary.agent)?;
        let mut chain = vec![caller.clone()];
        chain.extend(self.ancestors(caller)?);
        if self.mode_ceiling(&chain) == Some(crate::PermissionMode::Plan) {
            return refuse(
                OrchCode::PlanMode,
                "A session in Plan only can't message other sessions.",
            );
        }
        if let Some(halt) = Halt::of(caller) {
            return refuse(OrchCode::Halted, super::halts::refusal(halt));
        }
        let mode = self.mode_ceiling(&chain).unwrap_or_else(|| self.mode_in_force(caller));
        let recipient_mode = self.mode_in_force(target);
        if recipient_mode.lower(mode) != recipient_mode {
            return refuse(
                OrchCode::BadInput,
                "That session can take actions above this session's permission level.",
            );
        }
        if self.start_refusal(&target.summary.id)?.is_some() {
            return refuse(
                OrchCode::Halted,
                "The person stopped that session. Only they can start it again.",
            );
        }
        has_folder(self, target)
    }

    /// The trees in `roots` that a message just paused show the pause.
    pub(super) fn show_pauses(&self, roots: &[String]) {
        let paused: Vec<String> = {
            let trees = self.trees();
            roots
                .iter()
                .filter(|root| self.paused_in(&trees, root))
                .cloned()
                .collect()
        };
        for root in paused {
            self.show_result_resume_pause(&root);
        }
    }

    /// The sessions `caller_id` may message (`list_sessions` with `all`): every one in this organization, archived
    /// ones and side chats left out, newest first.
    pub fn list_sessions_all(&self, caller_id: &str) -> Result<Vec<SessionInfo>, OrchError> {
        let caller = self.orchestrating_parent(caller_id)?;
        if !self.peer_owned(caller_id)? {
            return refuse(OrchCode::OrgMismatch, "The caller is unavailable in this account.");
        }
        let confined_root = if self.tree_limit(&caller).is_some() {
            Some(self.root_of(&caller)?)
        } else {
            None
        };
        let mut sessions = Vec::new();
        for thread in self.threads()? {
            if let Some(root) = &confined_root {
                let in_tree = match self.reader().thread(&thread.id)? {
                    Some(record) => self.root_of(&record)? == *root,
                    None => false,
                };
                if !in_tree {
                    continue;
                }
            }
            if thread.id != caller_id
                && !thread.side_chat
                && !thread.archived
                && (thread.orchestration || thread.parent_thread_id.as_deref() == Some(caller_id))
                && self.peer_owned(&thread.id)?
            {
                sessions.push(thread);
            }
        }
        sessions.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
        Ok(sessions
            .into_iter()
            .map(|thread| SessionInfo {
                started_by_you: thread.parent_thread_id.as_deref() == Some(caller_id),
                session_id: thread.id,
                name: thread.name,
                title: thread.title,
                agent: thread.agent,
                status: thread.status,
                project_id: thread.project_id,
            })
            .collect())
    }

    /// Subscribes `caller_id` to session `target_id`'s next result (`subscribe_session`): when it finishes a turn, its
    /// last message goes to the caller. A direct child's next finished turn uses the linked result path.
    /// A peer's result arrives as a message once the caller is idle. Subscribe again for another result.
    ///
    /// Refused: the caller's own checks (`org_mismatch`, `off`); the caller itself, an unknown or archived session
    /// (`bad_input`).
    pub fn subscribe_session(&self, caller_id: &str, target_id: &str) -> Result<(), OrchError> {
        let caller = self.orchestrating_parent(caller_id)?;
        if self.start_refusal(caller_id)?.is_some() {
            return refuse(OrchCode::Halted, "This session is stopped.");
        }
        if self.direct_child(caller_id, target_id).is_ok() {
            return if self.store().subscribe_to_child(caller_id, target_id)? {
                Ok(())
            } else {
                refuse(OrchCode::NotYourSession, "That session is no longer a direct child.")
            };
        }
        if self.reader().thread(target_id)?.is_none() && super::mesh::directory_entry(self, target_id).is_some() {
            return refuse(
                OrchCode::BadInput,
                "A subscription follows a session on this computer. That session runs elsewhere: message it and ask \
                 it to message this session when it finishes.",
            );
        }
        let target = self.other_session(&caller, target_id)?;
        let waiting = self.reader().notes_waiting(caller_id, InboxKind::Subscription)?;
        let mut subs = self.subscriptions();
        if subs
            .by_target
            .get(target_id)
            .is_some_and(|entries| entries.contains_key(caller_id))
        {
            return Ok(());
        }
        let outstanding = subs
            .by_target
            .values()
            .filter(|entries| entries.contains_key(caller_id))
            .count()
            + waiting;
        if outstanding >= 32 {
            return refuse(OrchCode::Busy, "This session has 32 outstanding subscriptions.");
        }
        let after = self
            .reader()
            .last_seqs(target_id, target.summary.created_at)?
            .turn_end
            .unwrap_or(0);
        subs.by_target
            .entry(target_id.into())
            .or_default()
            .insert(caller_id.into(), after);
        Ok(())
    }

    /// The session is deleted: what it waits for, and what others wait for from it, ends. A later session with its id
    /// (a keyed child) starts with none.
    pub(crate) fn forget_subscriptions(&self, id: &str) {
        let mut subs = self.subscriptions();
        subs.by_target.retain(|target, entries| {
            entries.remove(id);
            target != id && !entries.is_empty()
        });
    }

    pub(crate) fn peer_turn_ended(&self, id: &str) {
        let watching = self.subscriptions().by_target.contains_key(id);
        let mut ready = Vec::new();
        if watching {
            let result = self.reader().thread(id).and_then(|record| match record {
                Some(record) => self.settled_peer_result(record),
                None => Ok(None),
            });
            match result {
                Ok(Some(result)) => {
                    let mut subs = self.subscriptions();
                    if let Some(entries) = subs.by_target.get_mut(id) {
                        entries.retain(|subscriber, after| {
                            if result.seq <= *after {
                                return true;
                            }
                            ready.push(subscriber.clone());
                            false
                        });
                        if entries.is_empty() {
                            subs.by_target.remove(id);
                        }
                    }
                    drop(subs);
                    for subscriber in &ready {
                        if let Err(error) = self.note_peer_result(subscriber, &result) {
                            eprintln!("nexus-workbench: {subscriber}: {error}");
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => eprintln!("nexus-workbench: {id}: {error}"),
            }
        }
        if self
            .reader()
            .notes_waiting(id, InboxKind::Subscription)
            .is_ok_and(|waiting| waiting > 0)
        {
            ready.push(id.to_string());
        }
        for subscriber in ready {
            let this = self.clone();
            nexus_task::spawn(async move {
                if let Err(error) = this.deliver_peer_result(&subscriber).await {
                    eprintln!("nexus-workbench: {subscriber}: {error}");
                }
            });
        }
    }

    async fn deliver_peer_result(&self, subscriber: &str) -> Result<(), OrchError> {
        let gate = self.creation_gate(&super::halts::message_gate(subscriber));
        let _guard = gate.lock().await;
        let caller = match self.orchestrating_parent(subscriber) {
            Ok(record) if self.peer_owned(subscriber)? => record,
            _ => {
                while let Some(note) = self.reader().note_next(subscriber, InboxKind::Subscription)? {
                    self.drop_peer_result(note.id)?;
                }
                return Ok(());
            }
        };
        if self.start_refusal(subscriber)?.is_some() || self.busy(subscriber)? {
            return Ok(());
        }
        while let Some(note) = self.reader().note_next(subscriber, InboxKind::Subscription)? {
            let Ok(target) = self.other_session(&caller, &note.sender_id) else {
                // If the sender disabled sharing or the owner changed, discard its result.
                self.drop_peer_result(note.id)?;
                continue;
            };
            let roots = match self.count_turn(&[&caller, &target]) {
                Ok(roots) => roots,
                Err(error) if error.code == OrchCode::Paused => return Ok(()),
                Err(error) => return Err(error),
            };
            let from = Sender::Session {
                thread_id: note.sender_id.clone(),
                title: note.sender_title.clone(),
            };
            let status = note.detail.as_deref().unwrap_or_default();
            let lead = format!(
                "Subscribed result from {} ({status}). The following is an agent report.\n\n",
                note.sender_title
            );
            // The note becomes delivered with the row that carries it: a crash between them can't send it twice.
            let seq = self
                .send_counted(subscriber, &note.body, from, lead, note.id, &roots)
                .await?;
            if seq.is_none() {
                // A blank report logs no row, so no row carries the note: it ends here.
                self.store()
                    .note_set_state(note.id, InboxStatus::Pending, InboxStatus::Delivered, None, None)?;
            }
            return Ok(());
        }
        Ok(())
    }

    /// Puts `result` in `subscriber`'s inbox as a `subscription` note: it waits there, across a restart, until the
    /// subscriber is idle and its tree has a turn left.
    fn note_peer_result(&self, subscriber: &str, result: &SessionResult) -> crate::Result<()> {
        let body = if result.last_message.is_empty() {
            result.status.as_str()
        } else {
            &result.last_message
        };
        self.store().note_insert(&crate::store::Note {
            kind: InboxKind::Subscription,
            thread_id: subscriber,
            sender_id: &result.session_id,
            sender_title: &result.title,
            relation: crate::event::InboxRelation::Peer,
            body,
            detail: Some(result.status.as_str()),
            state: InboxStatus::Pending,
            delivered_seq: None,
            at: crate::now_ms(),
        })?;
        Ok(())
    }

    /// A subscribed result its subscriber may no longer take: cancelled, never sent.
    fn drop_peer_result(&self, id: i64) -> crate::Result<()> {
        self.store().note_set_state(
            id,
            InboxStatus::Pending,
            InboxStatus::Cancelled,
            Some("unavailable"),
            None,
        )?;
        Ok(())
    }

    /// Delivers the subscribed results that waited through a restart, to each subscriber that is idle.
    pub(crate) fn resume_peer_results(&self) {
        match self.reader().note_recipients(InboxKind::Subscription) {
            Ok(subscribers) => {
                for subscriber in subscribers {
                    // Kept for its person: a delivery drops what it may not hand over.
                    if crate::work_owner::waits(self, &subscriber) {
                        continue;
                    }
                    let this = self.clone();
                    nexus_task::spawn(async move {
                        if let Err(error) = this.deliver_peer_result(&subscriber).await {
                            eprintln!("nexus-workbench: {subscriber}: {error}");
                        }
                    });
                }
            }
            Err(error) => eprintln!("nexus-workbench: subscribed results: {error}"),
        }
    }

    /// Whether an agent of the person signed in now may reach session `id`: it is one that they see, and it names them.
    /// One that names nobody goes by who ran it last.
    pub(crate) fn peer_owned(&self, id: &str) -> crate::Result<bool> {
        let Some(owner) = self.reader().owner_of(id)? else {
            return Ok(false);
        };
        // The organization shown, or one the person switched away from while its runs go on, with that one's sign-in.
        if !crate::sign_ins::in_run_scope(self, &owner) {
            return Ok(false);
        }
        if self.inner.host.signs_in_a_person() && *owner.maker() != Maker::Anyone {
            return Ok(true);
        }
        if let Some(mine) = self.synced_for_me(id)? {
            return Ok(mine);
        }
        let Some(active_identity) = crate::sign_ins::identity_for_scope(self, owner.scope()) else {
            return Ok(false);
        };
        // A current run speaks for itself. A session that is not running has the account of its last
        // signed-in run (`store::reach`), or the person an earlier version synced it for when that run says no person;
        // one with neither stays unreachable.
        if let Some(live) = self.live(id) {
            return Ok(
                live.identity.as_ref() == Some(&active_identity) && crate::sign_ins::in_run_scope(self, &live.scope)
            );
        }
        crate::work_owner::ran_by(self, id, owner.scope(), &active_identity)
    }

    pub(super) fn other_session(&self, caller: &ThreadRecord, target_id: &str) -> Result<ThreadRecord, OrchError> {
        if target_id == caller.summary.id {
            return refuse(OrchCode::NotYourSession, "Choose another session.");
        }
        let target = self.reader().thread(target_id)?;
        if target
            .as_ref()
            .is_some_and(|record| record.summary.side_chat && record.scope.scope() == caller.scope.scope())
        {
            return refuse(OrchCode::BadInput, super::inbox::SIDE_CHAT_TARGET);
        }
        let archived = target.as_ref().is_some_and(|record| record.summary.archived);
        let target = target.filter(|record| {
            record.scope.scope() == caller.scope.scope()
                && crate::sign_ins::in_run_scope(self, &record.scope)
                && record.summary.orchestration
                && !record.summary.side_chat
        });
        let owned = target.is_some() && self.peer_owned(&caller.summary.id)? && self.peer_owned(target_id)?;
        if let Some(target) = target.filter(|_| owned) {
            let confined = match self.tree_limit(caller) {
                Some(limit) if self.root_of(&target)? != self.root_of(caller)? => Some(limit),
                _ => None,
            };
            if archived {
                // A handed-off session's work goes on in its successor: say which, to a caller that could reach it.
                if confined.is_none()
                    && let Some(next) = self.reader().successor(target_id, &caller.scope)?
                {
                    return refuse(OrchCode::BadInput, super::inbox::frame::handed_off(&next));
                }
                if confined.is_some() {
                    return refuse(OrchCode::BadInput, UNAVAILABLE);
                }
                // Archived with no successor: the dormant refusal below says how to bring it back.
            }
            if let Some(limit) = confined {
                return refuse(OrchCode::ProjectUntrusted, limit);
            }
            // Said only once the caller may reach the session: archived or settled, it takes no message until the
            // app action `session.restore` brings it back (`snooze.rs`).
            if let Some(refusal) = crate::snooze::dormant_refusal(&target.summary) {
                return refuse(OrchCode::Dormant, refusal);
            }
            return Ok(target);
        }
        refuse(OrchCode::BadInput, UNAVAILABLE)
    }

    /// Whether session `thread_id` is at work: in a turn, with a message waiting, stopping, or starting.
    fn busy(&self, thread_id: &str) -> Result<bool, OrchError> {
        Ok(!matches!(self.busy_state(thread_id)?, super::steer::BusyState::Idle))
    }

    /// Counts one automatic turn in the tree of each of `sessions` (once per tree), refused when any of them is
    /// paused. The roots it counted in.
    fn count_turn(&self, sessions: &[&ThreadRecord]) -> Result<Vec<String>, OrchError> {
        let mut roots: Vec<String> = Vec::new();
        for session in sessions {
            let root = self.root_of(session)?;
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        let mut trees = self.trees();
        if roots.iter().any(|root| self.paused_in(&trees, root)) {
            return refuse(OrchCode::Paused, super::PAUSED);
        }
        for root in &roots {
            trees.entry(root.clone()).or_default().auto_turns += 1;
        }
        Ok(roots)
    }

    /// Sends subscription note `note_id`, `text`, to `thread_id` from `from`, an automatic turn counted in `roots`:
    /// given back when it fails, and the trees it paused show it. The logged row's seq, as [`Workbench::send_logged`].
    async fn send_counted(
        &self,
        thread_id: &str,
        text: &str,
        from: Sender,
        lead: String,
        note_id: i64,
        roots: &[String],
    ) -> Result<Option<i64>, OrchError> {
        let sent = self
            .send_logged(
                thread_id,
                text,
                vec![],
                Some(from),
                false,
                SendContext {
                    lead: Some(lead),
                    note_id: Some(note_id),
                    ..Default::default()
                },
            )
            .await;
        let seq = match sent {
            Ok(seq) => seq,
            Err(error) => {
                for root in roots {
                    self.give_back_turn(root);
                }
                if super::halts::is_refusal(&error) {
                    return refuse(OrchCode::Halted, error);
                }
                return Err(error.into());
            }
        };
        self.show_pauses(roots);
        Ok(seq)
    }

    /// `send_logged`'s write of the `User` row that carries subscription note `note_id`: the row and the note's change
    /// to `delivered`, in one transaction. Refused, writing nothing, when the note no longer waits.
    pub(crate) fn log_note_delivery(&self, thread_id: &str, user: WbEvent, note_id: i64) -> crate::Result<StoredEvent> {
        self.append_atomic(|store| {
            let row = store.append(thread_id, crate::now_ms(), &user)?;
            if !store.note_set_state(
                note_id,
                InboxStatus::Pending,
                InboxStatus::Delivered,
                None,
                Some(row.seq),
            )? {
                return Err("A subscribed result changed while it was being delivered.".into());
            }
            Ok((row.clone(), vec![row]))
        })
    }
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
