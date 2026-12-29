//! Provider sign-in belongs to the account's window. A saved post and its cloud login
//! have separate lifetimes. Retrying a login never asks Board for another turn.
use super::*;
use nexus_board_client::ThreadAgent;

pub enum PlanAction {
    /// Before dispatch. A missing Claude approval must not leave a billable machine waiting.
    Prepare { root: String, agent: ThreadAgent },
    /// Once the owner has a session. A lookup alone may check readiness but cannot start sign-in.
    Connect {
        root: String,
        agent: ThreadAgent,
        id: String,
        interactive: bool,
    },
}

/// Local UI only. No message, draft, storage or service response carries a provider code.
pub enum PlanNotice {
    ApproveClaude,
    Connecting,
    ChatGpt {
        code: String,
        link: String,
        expires: String,
    },
    Reconnect(&'static str),
}

impl Channels {
    pub(super) fn incompatible_plan(&self) -> bool {
        self.destination
            .root
            .as_ref()
            .is_some_and(|root| self.sessions.incompatible.contains(root))
    }

    pub(super) fn prepare_plan(
        &self,
        root: &str,
        agent: ThreadAgent,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), &'static str>> {
        if !self.sessions.target.sample
            && let Some(host) = &self.host
        {
            return host.run_plan(
                PlanAction::Prepare {
                    root: root.to_owned(),
                    agent,
                },
                cx,
            );
        }
        Task::ready(Ok(()))
    }

    pub fn plan_notice(&mut self, root: &str, notice: PlanNotice, cx: &mut Context<Self>) {
        if self.connected() && (self.sessions.connecting.contains_key(root) || self.sessions.pending.contains_key(root))
        {
            self.sessions.notices.insert(root.to_owned(), notice);
            cx.notify();
        }
    }

    pub(super) fn connect_plan(&mut self, root: &str, interactive: bool, cx: &mut Context<Self>) {
        if self.sessions.target.sample || !self.connected() || self.sessions.connecting.contains_key(root) {
            return;
        }
        let Some(host) = &self.host else { return };
        let Some(agent) = self.sessions.target.agent else {
            return;
        };
        let Some(id) = self
            .sessions
            .links
            .get(root)
            .and_then(|link| link.id.as_ref())
            .filter(|id| nexus_client_core::url::valid_session_id(id))
        else {
            return;
        };
        let root = root.to_owned();
        let job = host.run_plan(
            PlanAction::Connect {
                root: root.clone(),
                id: id.clone(),
                agent,
                interactive,
            },
            cx,
        );
        if interactive {
            self.sessions.notices.insert(root.clone(), PlanNotice::Connecting);
        }
        let key = root.clone();

        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.sessions.connecting.remove(&root);
                this.sessions.notices.remove(&root);
                if this.connected() {
                    match result {
                        Ok(()) => this.follow_answers(&root, cx),
                        Err(note) => {
                            this.sessions.notices.insert(root, PlanNotice::Reconnect(note));
                        }
                    }
                }
                cx.notify();
            });
        });
        self.sessions.connecting.insert(key, task);
        cx.notify();
    }
}
