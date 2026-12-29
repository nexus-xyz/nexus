//! Finish a Channels start on the starter's computer. Only Gateway can name the
//! machine for sign-in. Never forward a provider token, device code or URL to Board.
use super::{AccountGateway, Workspace};
use crate::cloud::{self, Cloud, codex_sign_in};
use crate::pages::subscriptions::cloud_step::{Approved, StartApproval, Step};
use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_board_client::ThreadAgent;
use nexus_client::sessions::{self, Location, Session};
use nexus_desktop_channels::{Channels, PlanAction, PlanNotice};
use nexus_task::SpawnBoxed as _;
use nexus_workbench::event::SessionAgent;
use std::time::Duration;

type Outcome = Result<(), &'static str>;
const CHANGED: &str = "Your sign-in changed. Return to the original account to continue.";
const OFFLINE: &str = "Couldn’t connect to Cloud. Check your connection and try again.";
const UNVERIFIED: &str = "Couldn’t verify this thread’s cloud session. Sign-in stopped.";
const NOT_READY: &str = "Your session is still starting. Reconnect to finish signing in.";
const APPROVE: &str = "Claude approval didn’t finish. Retry to approve your default Claude plan.";
const ENDED: &str = "This session has ended. Start a new thread to ask Nexus again.";

pub(super) fn run(owner: WeakEntity<Workspace>, action: PlanAction, cx: &mut Context<Channels>) -> Task<Outcome> {
    cx.spawn(async move |view, cx| {
        let account = owner
            .read_with(cx, |ws, _| ws.account_gateway())
            .ok()
            .flatten()
            .ok_or(CHANGED)?;
        if !account.current() || !view.read_with(cx, |v, _| v.connected()).unwrap_or(false) {
            return Err(CHANGED);
        }
        let cloud =
            cloud::get().ok_or("Cloud sessions aren’t available in this window. Open your primary desktop app.")?;
        match action {
            PlanAction::Prepare { root, agent } => {
                if agent == ThreadAgent::Codex {
                    return Ok(());
                }
                // A Gateway-created machine receives the default Claude approval on connect.
                // Check it before creating the session so a cancelled approval costs no machine time.
                let ready = crate::code_run::runtime()
                    .spawn_boxed(async move { cloud.claude_approval(None).is_some() })
                    .await
                    .map_err(|_| OFFLINE)?;
                if !account.current() {
                    return Err(CHANGED);
                }
                if ready {
                    return Ok(());
                }
                let (tx, mut rx) = mpsc::unbounded();
                let _hold = view
                    .update(cx, |view, cx| {
                        if !view.connected() {
                            return Err(CHANGED);
                        }
                        view.plan_notice(&root, PlanNotice::ApproveClaude, cx);
                        let approval = cx.new(|cx| StartApproval::start(None, None, cx));
                        if matches!(approval.read(cx).approving.step, Step::Failed(_)) {
                            return Err(APPROVE);
                        }
                        let ok = tx.clone();
                        let approved = cx.subscribe(&approval, move |_, _, done: &Approved, _| {
                            let _ = ok.unbounded_send(done.0.claude.connected);
                        });
                        let failed = cx.observe(&approval, move |_, status, cx| {
                            if matches!(status.read(cx).approving.step, Step::Failed(_)) {
                                let _ = tx.unbounded_send(false);
                            }
                        });
                        Ok((approval, approved, failed))
                    })
                    .map_err(|_| CHANGED)??;
                if rx.next().await != Some(true) {
                    return Err(APPROVE);
                }
                account.current().then_some(()).ok_or(CHANGED)
            }
            PlanAction::Configure {
                root,
                agent,
                id,
                choice,
            } => {
                let job = crate::code_run::runtime().spawn_boxed(async move {
                    let session = cloud.gateway_session(&id).await.map_err(|_| OFFLINE)?;
                    if !account.current() {
                        return Err(CHANGED);
                    }
                    if !verified(&session, &id, &root, agent) {
                        return Err(UNVERIFIED);
                    }
                    if session.ended() {
                        return Err(ENDED);
                    }
                    let machine = session.machine_id().ok_or(NOT_READY)?;
                    let thread = session
                        .thread_id
                        .as_deref()
                        .filter(|id| !id.is_empty())
                        .ok_or(NOT_READY)?;
                    cloud.sync().await.map_err(|_| OFFLINE)?;
                    let known = crate::machines::get().cloud_view(machine).ok_or(NOT_READY)?;
                    if known.info.provider == "own"
                        || known.info.session_id.as_deref() != Some(&id)
                        || known.info.thread_id.as_deref().is_some_and(|current| current != thread)
                    {
                        return Err(UNVERIFIED);
                    }
                    if !account.current() {
                        return Err(CHANGED);
                    }
                    cloud.remember_channel(machine, &id);
                    cloud
                        .call(machine, "wb_thread_update", settings_args(thread, &choice))
                        .await
                        .map_err(|_| "Couldn’t apply the model and effort. No follow-up was sent to Nexus.")?;
                    account.current().then_some(()).ok_or(CHANGED)
                });
                job.await.map_err(|_| OFFLINE)?
            }
            PlanAction::Connect {
                root,
                agent,
                id,
                interactive,
            } => {
                let (tx, mut rx) = mpsc::unbounded();
                let check = Connection {
                    account: account.clone(),
                    cloud,
                    agent,
                    id,
                    root: root.clone(),
                    notices: tx,
                };
                let job = crate::code_run::runtime().spawn_boxed(async move { check.connect(interactive).await });
                while let Some(update) = rx.next().await {
                    if !account.current() {
                        return Err(CHANGED);
                    }
                    match update {
                        Update::Prompt(notice) => view
                            .update(cx, |v, cx| v.plan_notice(&root, notice, cx))
                            .map_err(|_| CHANGED)?,
                        Update::Verified(session) => owner
                            .update(cx, |ws, cx| ws.learned_channel_session(&session, cx))
                            .map_err(|_| CHANGED)?,
                    }
                }
                job.await.map_err(|_| OFFLINE)?
            }
        }
    })
}

// A blank value returns to Default. Do not send an account, payer or permission update.
fn settings_args(thread: &str, choice: &nexus_board_client::ThreadChoice) -> serde_json::Value {
    serde_json::json!({
        "threadId": thread,
        "model": choice.model.as_deref().unwrap_or_default(),
        "effort": choice.effort.as_deref().unwrap_or_default(),
    })
}

/// A receipt supplies an opaque session ID. Every other part of the association
/// is checked against the person's own cloud service, even when retrying.
fn verified(session: &Session, id: &str, root: &str, agent: ThreadAgent) -> bool {
    let expected = match agent {
        ThreadAgent::Codex => SessionAgent::Codex,
        ThreadAgent::Claude => SessionAgent::Claude,
    };
    sessions::valid_id(id)
        && session.id == id
        && session.location == Some(Location::Cloud)
        && session.payer.as_deref() == Some("plan")
        && session.agent.as_deref().and_then(SessionAgent::parse) == Some(expected)
        && session
            .started_by
            .as_ref()
            .is_some_and(|by| by.kind == "room" && by.id == root)
}

enum Update {
    Prompt(PlanNotice),
    Verified(Box<Session>),
}

struct Connection {
    account: AccountGateway,
    cloud: Cloud,
    agent: ThreadAgent,
    id: String,
    root: String,
    notices: mpsc::UnboundedSender<Update>,
}

impl Connection {
    fn cancelled(&self) -> bool {
        self.notices.is_closed() || !self.account.current()
    }

    async fn read(&self) -> Result<Session, &'static str> {
        if self.cancelled() {
            return Err(CHANGED);
        }
        let session = self.cloud.gateway_session(&self.id).await.map_err(|_| OFFLINE)?;
        if self.cancelled() {
            return Err(CHANGED);
        }
        if !verified(&session, &self.id, &self.root, self.agent) {
            return Err(UNVERIFIED);
        }
        self.notices
            .unbounded_send(Update::Verified(Box::new(session.clone())))
            .map_err(|_| CHANGED)?;
        Ok(session)
    }

    fn prompt(&self, notice: PlanNotice) {
        let _ = self.notices.unbounded_send(Update::Prompt(notice));
    }

    async fn connect(&self, interactive: bool) -> Outcome {
        let mut session = self.read().await?;
        if !interactive {
            // Opening a thread must never wake a machine or initiate a provider sign-in.
            return if session.thread_id.is_some() || session.ended() {
                Ok(())
            } else {
                Err(NOT_READY)
            };
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
        loop {
            if session.ended() {
                return Err(ENDED);
            }
            if self.cancelled() {
                return Err(CHANGED);
            }
            if let Some(machine) = session.machine_id() {
                self.cloud.sync().await.map_err(|_| OFFLINE)?;
                if self.cancelled() {
                    return Err(CHANGED);
                }
                // Require a second match in the signed-in machine list. A personal server or
                // an unrelated user's machine is never eligible for a credential.
                let known = crate::machines::get().cloud_view(machine);
                if let Some(known) = known {
                    if known.info.provider == "own" || known.info.session_id.as_deref() != Some(&self.id) {
                        return Err(UNVERIFIED);
                    }
                    self.cloud.remember_channel(machine, &self.id);
                    if let Some(thread) = &session.thread_id {
                        self.cloud.remember_thread(machine, thread);
                        return Ok(());
                    }
                    if self.agent == ThreadAgent::Codex {
                        self.sign_in(machine).await?;
                    }
                    return self.wait_for_thread(machine).await;
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(NOT_READY);
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
            session = self.read().await?;
        }
    }

    async fn sign_in(&self, machine: &str) -> Outcome {
        // The machine retains its last event. A reconnect needs a fresh event for this login.
        crate::machines::get().forget_codex_login(machine);
        let stopped = std::sync::atomic::AtomicBool::new(false);
        let ended = || self.cancelled() || stopped.load(std::sync::atomic::Ordering::Relaxed);
        let login = self.cloud.codex_sign_in(machine, &ended);
        tokio::pin!(login);
        let mut lines = tokio::time::interval(Duration::from_secs(1));
        let mut poll = tokio::time::interval(Duration::from_secs(8));
        poll.tick().await;
        let mut shown = None;
        loop {
            tokio::select! {
                result = &mut login => {
                    result.map_err(|_| "ChatGPT sign-in didn’t finish. Reconnect to get a new code.")?;
                    self.prompt(PlanNotice::Connecting);
                    return Ok(());
                }
                _ = lines.tick() => {
                    if ended() { continue; }
                    let login = crate::machines::get().codex_login(machine);
                    let next = live_code(login.as_ref(), crate::code::now_ms());
                    if shown != next {
                        let notice = match next.clone() {
                            Some((code, link, expires)) => PlanNotice::ChatGpt { code, link, expires },
                            None => PlanNotice::Connecting,
                        };
                        shown = next;
                        self.prompt(notice);
                    }
                }
                _ = poll.tick() => {
                    let why = match self.read().await {
                        Err(OFFLINE) => continue,
                        Err(why) => why,
                        Ok(session) if session.ended() => ENDED,
                        Ok(session) if session.machine_id() != Some(machine) => UNVERIFIED,
                        Ok(_) => continue,
                    };
                    // Remove the code before waiting for the normal helper to reap its process.
                    self.prompt(PlanNotice::Connecting);
                    stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                    let _ = login.await;
                    crate::machines::get().forget_codex_login(machine);
                    return Err(why);
                }
            }
        }
    }

    async fn wait_for_thread(&self, machine: &str) -> Outcome {
        for _ in 0..60 {
            let session = self.read().await?;
            if session.ended() {
                return Err(ENDED);
            }
            if session.machine_id() != Some(machine) {
                return Err(UNVERIFIED);
            }
            if let Some(thread) = &session.thread_id {
                self.cloud.remember_thread(machine, thread);
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        Err(NOT_READY)
    }
}

fn live_code(login: Option<&serde_json::Value>, now: i64) -> Option<(String, String, String)> {
    let code = codex_sign_in::waiting_code(login)?;
    if code.expires_at <= now || !openai_page(&code.link) {
        return None;
    }
    Some((code.code, code.link, codex_sign_in::expires_line(code.expires_at, now)))
}

fn openai_page(link: &str) -> bool {
    url::Url::parse(link).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url
                .domain()
                .is_some_and(|name| name == "openai.com" || name.ends_with(".openai.com"))
    })
}

#[cfg(test)]
mod tests {
    use super::{ThreadAgent, live_code, openai_page, verified};
    use serde_json::json;

    #[test]
    fn model_changes_keep_the_same_thread_and_only_update_model_and_effort() {
        use nexus_board_client::ThreadChoice;
        let choice = ThreadChoice {
            model: Some("test-model".into()),
            effort: Some("high".into()),
        };
        assert_eq!(
            super::settings_args("thread", &choice),
            json!({"threadId": "thread", "model": "test-model", "effort": "high"})
        );
        assert_eq!(
            super::settings_args("thread", &ThreadChoice::default()),
            json!({"threadId": "thread", "model": "", "effort": ""})
        );
    }

    #[test]
    fn only_the_same_plan_session_can_request_sign_in() {
        let id = format!("cs_{}", "a".repeat(40));
        let session = json!({
            "id": id, "payer": "plan", "location": "cloud", "agent": "codex",
            "startedBy": {"kind":"room","id":"431"}, "state": "starting"
        });
        let check = |v| verified(&serde_json::from_value(v).unwrap(), &id, "431", ThreadAgent::Codex);
        assert!(check(session.clone()));
        for (key, wrong) in [
            ("id", json!(format!("cs_{}", "b".repeat(40)))),
            ("payer", json!("nexus")),
            ("payer", json!(null)),
            ("agent", json!("claude")),
            ("location", json!("local")),
            ("startedBy", json!({"kind":"person","id":"431"})),
            ("startedBy", json!({"kind":"room","id":"another"})),
            ("startedBy", json!(null)),
        ] {
            let mut other = session.clone();
            other[key] = wrong;
            assert!(!check(other), "{key}");
        }
    }

    #[test]
    fn expired_codes_and_finished_logins_leave_the_private_prompt() {
        let mut event = json!({"state":"code","link":"https://auth.openai.com/codex/device",
            "code":"TEST-CODE","expiresAt":60000});
        assert_eq!(live_code(Some(&event), 0).unwrap().0, "TEST-CODE");
        assert!(live_code(Some(&event), 60000).is_none());
        event["state"] = json!("done");
        assert!(live_code(Some(&event), 0).is_none());
        event["state"] = json!("failed");
        assert!(live_code(Some(&event), 0).is_none());
    }

    #[test]
    fn only_provider_pages_are_shown_for_a_device_code() {
        assert!(openai_page("https://auth.openai.com/codex/device"));
        for link in [
            "https://openai.com.example.org",
            "https://user@openai.com",
            "http://openai.com",
            "file:///tmp/page",
            "https://notopenai.com",
        ] {
            assert!(!openai_page(link));
        }
    }
}
