//! Provider sign-in belongs to the account's window. A saved post and its cloud login
//! have separate lifetimes. Retrying a login never asks Board for another turn.
use super::*;
use nexus_board_client::ThreadAgent;

pub enum PlanAction {
    /// Before dispatch. A missing Claude approval must not leave a billable machine waiting.
    Prepare { root: String, agent: ThreadAgent },
    /// Change only model and effort on the verified existing thread, before its next message.
    Configure {
        root: String,
        agent: ThreadAgent,
        id: String,
        choice: nexus_board_client::ThreadChoice,
    },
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

    pub(super) fn prepare_turn(
        &self,
        root: &str,
        message: &str,
        agent: ThreadAgent,
        choice: Option<nexus_board_client::ThreadChoice>,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool, &'static str>> {
        let initial = root == message;
        if choice.is_some() && !self.sessions.target.model_controls {
            return Task::ready(Err("Model selection is unavailable. Reconnect to check again."));
        }
        let ready = self.prepare_plan(root, agent, cx);
        let board = self.board();
        let root = root.to_owned();
        cx.spawn(async move |this, cx| {
            ready.await?;
            let Some(choice) = choice.filter(|_| !initial) else {
                return Ok(false);
            };
            let board = board.ok_or("Sign in again to change this thread’s model.")?;
            let id = root.clone();
            let Some(link) = start(async move { board.thread_session(&id).await })
                .await
                .ok()
                .and_then(Result::ok)
                .ok_or("Couldn’t verify the thread settings.")?
            else {
                return Ok(false);
            };
            if link.root != root || link.id.is_none() {
                return Err("Only the starter can change this thread’s settings.");
            }
            if link.choice.as_ref() == Some(&choice) {
                return Ok(true);
            }
            if link.pending {
                return Err("Wait for the previous answer before changing models.");
            }
            let id = link.id.ok_or("Couldn’t verify the session.")?;
            let task = this
                .update(cx, |v, cx| {
                    let host = v.host.as_ref()?;
                    (v.connected() && v.sessions.target.agent == Some(agent)).then(|| {
                        host.run_plan(
                            PlanAction::Configure {
                                root,
                                agent,
                                id,
                                choice,
                            },
                            cx,
                        )
                    })
                })
                .ok()
                .flatten()
                .ok_or("The account or agent changed.")?;
            task.await?;
            Ok(true)
        })
    }

    fn prepare_plan(&self, root: &str, agent: ThreadAgent, cx: &mut Context<Self>) -> Task<Result<(), &'static str>> {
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
