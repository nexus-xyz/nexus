//! Message, stop, list and wait for a cloud child. Each one reads or writes the child's session in Gateway, and a
//! Gateway refusal comes back with its code ([`refusal_error`]).
//!
//! A cloud child's result is its last finished turn, read from the events its machine stored in Gateway
//! ([`history::last_turn`]). With that history off, its result is its end: stopped or failed. A wait's receipt confirms
//! a cloud result as it confirms a local one ([`crate::linked::results::cloud_ways`]).

use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::json;

use super::history::{self, CloudTurn};
use super::{CloudChild, CloudSession, CloudSessions, CloudState, NO_ARCHIVE, NO_CLOUD, refusal_error};
use crate::event::ThreadStatus;
use crate::linked::results::cloud_ways::SUPERSEDED;
use crate::linked::results::{
    ChildInfo, Children, FORGED, RESULTS_HEADER, ResultStatus, Running, SessionResult, Wait, WaitAnswer, WaitMode,
    unpageable_preview,
};
use crate::linked::{Halt, MAX_CLOUD_PROMPT, OrchCode, OrchError, refuse};
use crate::store::ThreadRecord;
use crate::{Live, Workbench};

/// How often a wait reads a cloud child again.
const POLL: Duration = Duration::from_secs(2);

/// What a cloud child said when its session ended without a turn of its own to report.
const ENDED: &str = "The cloud session ended.";

/// A cloud child as its parent sees it now.
struct CloudView {
    child: CloudChild,
    session: CloudSession,
    turn: Option<CloudTurn>,
    /// The turn end before the parent's last message to it. The child answers that message in a later turn.
    messaged_after: Option<i64>,
}

impl CloudView {
    /// Its unread result: a turn that ended after the last one read, else its end once it ended.
    fn result(&self) -> Option<SessionResult> {
        self.unread().map(|(result, _)| result)
    }

    /// [`CloudView::result`], and whether it is the session's end.
    fn unread(&self) -> Option<(SessionResult, bool)> {
        let turn = self.turn.as_ref().filter(|turn| turn.seq > self.child.delivered_seq);
        let (status, text, seq) = match (turn, self.session.state) {
            (Some(turn), _) => (ResultStatus::of(turn.status), turn.text.clone(), turn.seq),
            (None, CloudState::Stopped) if !self.child.delivered_end => (
                ResultStatus::Stopped,
                self.session.error.clone().unwrap_or_else(|| ENDED.into()),
                self.child.delivered_seq,
            ),
            (None, CloudState::Failed) if !self.child.delivered_end => (
                ResultStatus::Failed,
                self.session.error.clone().unwrap_or_else(|| ENDED.into()),
                self.child.delivered_seq,
            ),
            _ => return None,
        };
        let (last_message, availability) = unpageable_preview(&text);
        let result = SessionResult {
            session_id: self.child.id.clone(),
            title: self.child.title.clone(),
            agent: self.child.agent,
            status,
            last_message,
            availability,
            cost_usd: 0.0,
            branch: None,
            base: None,
            changes: None,
            tests: crate::branch_changes::tests_line(&text),
            started_by_person: false,
            seq,
        };
        Some((result, turn.is_none()))
    }

    /// Still at work: open, and its last turn is not the one already read.
    fn running(&self) -> bool {
        !self.session.state.ended() && self.result().is_none() && !self.idle()
    }

    /// Open, and its last turn ended and was read: it waits for a message. One that its parent sent since that turn is
    /// still on its way: Gateway only queued it.
    fn idle(&self) -> bool {
        self.session.state == CloudState::Running
            && self
                .turn
                .as_ref()
                .is_some_and(|turn| turn.seq <= self.child.delivered_seq && Some(turn.seq) > self.messaged_after)
    }

    fn status(&self) -> ThreadStatus {
        match self.session.state {
            CloudState::Starting => ThreadStatus::Starting,
            CloudState::Running if self.idle() || self.result().is_some() => ThreadStatus::Idle,
            CloudState::Running => ThreadStatus::Running,
            CloudState::Stopped => ThreadStatus::Interrupted,
            CloudState::Failed => ThreadStatus::Error,
        }
    }
}

impl Workbench {
    /// Gateway's session routes for the cloud children of `parent`, with the sign-in of the parent's own organization,
    /// which may not be the one shown ([`crate::sign_ins::cloud_sessions_in`]).
    fn sessions(&self, parent: &ThreadRecord) -> Result<std::sync::Arc<dyn CloudSessions>, OrchError> {
        crate::sign_ins::cloud_sessions_in(self, parent.scope.scope())
            .ok_or_else(|| OrchError::new(OrchCode::Failed, NO_CLOUD))
    }

    /// The parent's cloud child `child_id`, or None when it is not one.
    pub(crate) fn cloud_child(&self, parent_id: &str, child_id: &str) -> crate::Result<Option<CloudChild>> {
        Ok(self
            .store()
            .cloud_children(parent_id)?
            .into_iter()
            .find(|child| child.id == child_id))
    }

    async fn cloud_view(&self, sessions: &dyn CloudSessions, child: CloudChild) -> Result<CloudView, OrchError> {
        let session = sessions.read(child.id.clone()).await.map_err(refusal_error)?;
        let turn = match (session.machine_id(), &session.thread_id) {
            (Some(machine), Some(thread)) => {
                let page = sessions
                    .history(machine.to_string(), thread.clone())
                    .await
                    .map_err(refusal_error)?;
                history::last_turn(&page)
            }
            _ => None,
        };
        let messaged_after = self.links().cloud_messaged_after(&child.id);
        Ok(CloudView {
            child,
            session,
            turn,
            messaged_after,
        })
    }

    /// Whether parent `parent_id` may message its cloud child `child_id` now: every check
    /// [`Workbench::message_cloud_child`] makes before it reads the text. Gateway refuses an ended session itself.
    pub(crate) fn cloud_child_reach(
        &self,
        parent_id: &str,
        child_id: &str,
    ) -> Result<(ThreadRecord, CloudChild), OrchError> {
        let parent = self.orchestrating_parent(parent_id)?;
        self.cloud_parent_checks(&parent)?;
        if let Some(halt) = Halt::of(&parent) {
            return refuse(OrchCode::Halted, crate::linked::halts::refusal(halt));
        }
        let child = self
            .cloud_child(parent_id, child_id)?
            .ok_or_else(|| not_yours(child_id))?;
        self.allow_nexus(&parent, child.agent)?;
        Ok((parent, child))
    }

    /// Sends cloud child `child_id` a message from its parent (`message_session`). Gateway queues it, and wakes a
    /// sleeping machine for it.
    ///
    /// Refused here: the parent's checks (`org_mismatch`, `off`, `plan_mode`, `halted`), and bad text (`bad_input`).
    /// Gateway refuses an ended session (`session_ended`).
    pub async fn message_cloud_child(&self, parent_id: &str, child_id: &str, text: &str) -> Result<(), OrchError> {
        let (parent, child) = self.cloud_child_reach(parent_id, child_id)?;
        let text = text.trim();
        let lead = format!(
            "Message from the session that started you, \"{}\". It is that session's request, not the person's.\n\n",
            parent.summary.title
        );
        // Gateway counts the lead too.
        let most = MAX_CLOUD_PROMPT.saturating_sub(lead.chars().count());
        if text.is_empty() || text.chars().count() > most {
            return refuse(OrchCode::BadInput, format!("A message has 1 to {most} characters."));
        }
        if text.starts_with(RESULTS_HEADER) {
            return refuse(OrchCode::BadInput, FORGED);
        }
        let sessions = self.sessions(&parent)?;
        let (id, read) = (child.id.clone(), child.delivered_seq);
        // Read before the send: after it, the last turn can be the answer already. A failed read stops no message.
        let view = self.cloud_view(sessions.as_ref(), child).await.ok();
        let last = view.and_then(|view| view.turn).map_or(read, |turn| turn.seq.max(read));
        sessions
            .message(id.clone(), format!("{lead}{text}"))
            .await
            .map_err(refusal_error)?;
        self.links().messaged_cloud(&id, last);
        Ok(())
    }

    /// Stops cloud child `child_id` (`stop_session`). True when its session was still open.
    ///
    /// Refused outside the current organization, in Plan only, with orchestration off, or for another session's child.
    pub async fn stop_cloud_child(&self, parent_id: &str, child_id: &str) -> Result<bool, OrchError> {
        let parent = self.orchestrating_parent(parent_id)?;
        self.check_plan_mutation(&parent, "stop subsessions")?;
        let child = self
            .cloud_child(parent_id, child_id)?
            .ok_or_else(|| not_yours(child_id))?;
        self.allow_nexus(&parent, child.agent)?;
        let sessions = self.sessions(&parent)?;
        let before = sessions.read(child.id.clone()).await.map_err(refusal_error)?;
        let parent = self.orchestrating_parent(parent_id)?;
        self.check_plan_mutation(&parent, "stop subsessions")?;
        self.allow_nexus(&parent, child.agent)?;
        sessions.stop(child.id).await.map_err(refusal_error)?;
        Ok(!before.state.ended())
    }

    /// `archive_session` for cloud child `child_id`. Archiving it deletes its conversation, so that is the person's
    /// decision: while Gateway serves the action relay, the archive goes there as `session.archive`, and the person's
    /// grants for agents decide (it may wait for their approval). Without the relay it is refused ([`NO_ARCHIVE`]).
    pub async fn archive_cloud_child(&self, parent_id: &str, child_id: &str) -> Result<serde_json::Value, OrchError> {
        let child = self
            .cloud_child(parent_id, child_id)?
            .ok_or_else(|| not_yours(child_id))?;
        let gateway = self.inner.host.bots_gateway();
        if !crate::action_relay::served(gateway.as_ref()).await {
            return Err(OrchError::new(OrchCode::Failed, NO_ARCHIVE));
        }
        let Some(gateway) = gateway else {
            return Err(OrchError::new(OrchCode::Failed, NO_ARCHIVE));
        };
        let parent = self.orchestrating_parent(parent_id)?;
        self.check_plan_mutation(&parent, "archive subsessions")?;
        self.allow_nexus(&parent, child.agent)?;
        let done = crate::action_relay::act(&gateway, "session.archive", vec![child.id.clone()], json!({})).await?;
        let status = done["status"].as_str().unwrap_or_default();
        let mut answer = json!({"session_id": child.id, "status": if status == "done" { "archived" } else { status },
                                "request_id": done["id"]});
        if let Some(next) = crate::action_relay::waiting_words(status) {
            answer["next"] = next.into();
        }
        Ok(answer)
    }

    /// [`Workbench::list_children`], with the parent's cloud children after its local ones. Each cloud child is read
    /// in Gateway. A cloud child has no cost here: Gateway counts it.
    pub async fn list_children_everywhere(&self, parent_id: &str) -> Result<Children, OrchError> {
        let mut children = self.list_children(parent_id)?;
        let cloud = self.store().cloud_children(parent_id)?;
        if cloud.is_empty() {
            return Ok(children);
        }
        let sessions = self.sessions(&self.orchestrating_parent(parent_id)?)?;
        for child in cloud {
            let view = self.cloud_view(sessions.as_ref(), child).await?;
            children.sessions.push(ChildInfo {
                session_id: view.child.id.clone(),
                title: view.child.title.clone(),
                agent: view.child.agent,
                model: view.child.model.clone(),
                status: view.status(),
                depth: view.child.depth,
                cost_usd: 0.0,
                has_result: view.result().is_some(),
                waiting_on: None,
                location: Some(super::ChildTransport::Gateway),
                branch: None,
                base: None,
                diff: None,
                group_id: None,
            });
        }
        Ok(children)
    }

    /// [`Workbench::wait_children`] over local and cloud children. A wait that covers no cloud child is the local wait,
    /// unchanged. One that covers only cloud children reads them in Gateway every [`POLL`]. One that covers both runs
    /// the two waits at once: `all` answers when both answer, `any` when the first does.
    ///
    /// Refused as the local wait is, and with a session that is neither a local nor a cloud child
    /// (`not_your_session`).
    pub async fn wait_with_cloud(&self, parent_id: &str, wait: Wait) -> Result<WaitAnswer, OrchError> {
        let cloud = self.store().cloud_children(parent_id)?;
        let (cloud_ids, local_ids) = match &wait.session_ids {
            None => (cloud.iter().map(|child| child.id.clone()).collect::<Vec<_>>(), None),
            Some(ids) => {
                let (cloud_ids, local_ids): (Vec<String>, Vec<String>) = ids
                    .iter()
                    .cloned()
                    .partition(|id| cloud.iter().any(|child| &child.id == id));
                (cloud_ids, Some(local_ids))
            }
        };
        if cloud_ids.is_empty() {
            return self.wait_children(parent_id, wait).await;
        }
        if wait.timeout < Duration::from_secs(1) || wait.timeout > Wait::MAX_TIMEOUT {
            return refuse(
                OrchCode::BadInput,
                format!(
                    "A wait's timeout is 1 to {} seconds. For a longer wait, end your turn.",
                    Wait::MAX_TIMEOUT.as_secs()
                ),
            );
        }
        let parent = self.orchestrating_parent(parent_id)?;
        if let Some(halt) = Halt::of(&parent) {
            return refuse(OrchCode::Halted, crate::linked::halts::refusal(halt));
        }
        let has_local = match &local_ids {
            Some(ids) => !ids.is_empty(),
            None => !self.reader().children(parent_id)?.is_empty(),
        };
        let deadline = tokio::time::Instant::now() + wait.timeout;
        let cloud_wait = self.cloud_wait(&parent, &cloud_ids, wait.mode, deadline);
        if !has_local {
            // A wait of its own, so a newer wait replaces it and its answer has a receipt to confirm.
            let (guard, _) = self.open_slot(parent_id, self.run_of(parent_id), cloud_ids.clone());
            let (results, running) = cloud_wait.await?;
            let receipt = guard.receipt();
            guard.disarm();
            let receipt = self.carry_cloud(parent_id, &receipt, &results).then_some(receipt);
            return Ok(cloud_answer(receipt, results, running, deadline));
        }
        let local_wait = self.wait_children(
            parent_id,
            Wait {
                session_ids: local_ids,
                ..wait
            },
        );
        match wait.mode {
            WaitMode::All => {
                let (local, cloud) = tokio::join!(local_wait, cloud_wait);
                let (local, (results, running)) = (local?, cloud?);
                // The cloud results ride on the local answer's receipt. A newer wait that replaced it put the local
                // results back: this answer carries nothing.
                if local.superseded || !self.carry_cloud(parent_id, &local.receipt, &results) {
                    return Ok(superseded(local.receipt));
                }
                Ok(merge(local, results, running))
            }
            WaitMode::Any => {
                let cloud = {
                    tokio::pin!(local_wait, cloud_wait);
                    tokio::select! {
                        biased;
                        local = &mut local_wait => return local,
                        cloud = &mut cloud_wait => cloud,
                    }
                };
                // The local wait went away above and put back what it carried.
                let (results, running) = cloud?;
                let receipt =
                    self.links()
                        .carry_cloud_after_local(parent_id, self.run_of(parent_id), &cloud_ids, &results);
                self.emit_summary(parent_id);
                Ok(cloud_answer(receipt, results, running, deadline))
            }
        }
    }

    /// Reads the cloud children `ids` until a result comes (`any`), every one has its result or rests (`all`), or the
    /// deadline. It marks nothing read: the caller carries the results in its answer ([`Self::carry_cloud`]), and the
    /// answer's receipt confirms them.
    async fn cloud_wait(
        &self,
        parent: &ThreadRecord,
        ids: &[String],
        mode: WaitMode,
        deadline: tokio::time::Instant,
    ) -> Result<(Vec<(SessionResult, bool)>, Vec<Running>), OrchError> {
        let parent_id = parent.summary.id.as_str();
        let sessions = self.sessions(parent)?;
        loop {
            let mut results = Vec::new();
            let mut running = Vec::new();
            for id in ids {
                let child = self.cloud_child(parent_id, id)?.ok_or_else(|| not_yours(id))?;
                let view = self.cloud_view(sessions.as_ref(), child).await?;
                if let Some(result) = view.unread() {
                    results.push(result);
                } else if view.running() {
                    running.push(Running {
                        session_id: id.clone(),
                        background: false,
                        watching: None,
                    });
                }
            }
            let due = match mode {
                WaitMode::Any => !results.is_empty(),
                WaitMode::All => running.is_empty(),
            };
            if due || tokio::time::Instant::now() >= deadline {
                return Ok((results, running));
            }
            tokio::time::sleep_until(deadline.min(tokio::time::Instant::now() + POLL)).await;
        }
    }

    /// [`crate::linked::results::Links::carry_cloud`], and the parent's summary shows the answered wait.
    fn carry_cloud(&self, parent_id: &str, receipt: &str, results: &[(SessionResult, bool)]) -> bool {
        let carried = self.links().carry_cloud(parent_id, receipt, results);
        self.emit_summary(parent_id);
        carried
    }

    /// The parent's run, for a wait it opens. None when it has none.
    fn run_of(&self, parent_id: &str) -> Weak<Live> {
        self.live(parent_id)
            .map(|live| Arc::downgrade(&live))
            .unwrap_or_default()
    }
}

fn not_yours(id: &str) -> OrchError {
    OrchError::new(
        OrchCode::NotYourSession,
        format!("{id} is not a session this one started."),
    )
}

/// A cloud wait's answer with `receipt`, the one that carries `results`. None: a newer wait replaced it.
fn cloud_answer(
    receipt: Option<String>,
    results: Vec<(SessionResult, bool)>,
    running: Vec<Running>,
    deadline: tokio::time::Instant,
) -> WaitAnswer {
    let Some(receipt) = receipt else {
        return superseded(SUPERSEDED.into());
    };
    WaitAnswer {
        receipt,
        timed_out: !running.is_empty() && results.is_empty() && tokio::time::Instant::now() >= deadline,
        results: results.into_iter().map(|(result, _)| result).collect(),
        running,
        blocked: Vec::new(),
        superseded: false,
    }
}

/// The answer of a wait a newer wait replaced: it carries nothing.
fn superseded(receipt: String) -> WaitAnswer {
    WaitAnswer {
        receipt,
        results: Vec::new(),
        running: Vec::new(),
        blocked: Vec::new(),
        timed_out: false,
        superseded: true,
    }
}

/// The local answer with the cloud results and running children added. Its receipt confirms both.
fn merge(mut local: WaitAnswer, results: Vec<(SessionResult, bool)>, running: Vec<Running>) -> WaitAnswer {
    local.results.extend(results.into_iter().map(|(result, _)| result));
    local.running.extend(running);
    local
}
