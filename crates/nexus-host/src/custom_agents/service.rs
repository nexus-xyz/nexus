//! The custom agents of the engine on the person's own computer (`nexus-host local`), for an app that speaks version 2
//! of the core protocol (docs/protocol, "Agents of the person's own").
//!
//! The app shows the person the whole review, so nothing here wakes up before an app that says it can do so
//! (`customAgents` in its hello) connects from this computer. Until then no agent can propose anything, and no approved
//! agent starts. The approvals are those of the desktop app: the same list, for the same person and organization.
//!
//! Whose they are comes from Gateway and never from the app: this engine asks it with its own sign-in.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockWriteGuard, Weak};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc;
use nexus_client::account::TENANT;
use nexus_desktop_core::local_acp::{Registry, person_id};
use nexus_protocol::custom_agents::{CustomAgent, CustomAgentFolder, ProposedAgent, ReviewCustomAgentAnswer};
use nexus_workbench::acp_profile::{Declaration, LocalScope, ProfileId, REVIEW_WARNING, ToolGroup};
use nexus_workbench::app_actions::acp_setup::{NOT_APPROVED, Review, Unavailable};
use nexus_workbench::session_feed::Moved;
use nexus_workbench::session_rows::Names;
use nexus_workbench::{Workbench, session_scope::SessionScope};
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::AbortHandle;
use uuid::Uuid;

use super::{
    Access, AccountBinding, AcpProposalSave, AcpProposalSaveError, AcpProposalSurface, AcpRunner, Adapter, NewSession,
    Setup,
};
use crate::gateway::HeadlessHost;
use crate::server::Hub;

/// How often a proposal that waits is looked at again, beside each move of its session.
const LOOKS_AGAIN: Duration = Duration::from_secs(5);

/// How often an app that shows reviews makes the engine try again to learn whose the agents are.
const TRIES_AGAIN: Duration = Duration::from_secs(30);

/// The longest title that a first message gives a session.
const TITLE: usize = 60;

/// The scope and the identity of a sign-in ([`HeadlessHost::signed_in`]).
type SignedIn = (String, String);

/// Why a call did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The person's own agents cannot run now, and why.
    Unavailable(String),
    /// No proposal with this id waits any more.
    NotOpen,
    /// The person approved no such agent.
    NotFound,
    /// The review that the person saw is not the last one, or the proposal changed after it.
    Changed,
    /// An approved agent has this name or this command, as the message says.
    Exists(String),
    /// Something else went wrong, and why.
    Failed(String),
}

fn unavailable(why: impl Into<String>) -> Refused {
    Refused::Unavailable(why.into())
}

fn any(apps: &AtomicUsize) -> bool {
    apps.load(Ordering::SeqCst) > 0
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The engine's own sign-in, while it is still the one that the agents were bound under.
pub(crate) struct ServiceAccess {
    host: Weak<HeadlessHost>,
    /// The connected apps that show reviews.
    apps: Arc<AtomicUsize>,
    signed_in: SignedIn,
    /// Names the input that the person types in a connected app under this sign-in.
    typed: String,
}

impl Access for ServiceAccess {
    fn current(&self) -> bool {
        self.host
            .upgrade()
            .is_some_and(|host| host.signed_in() == self.signed_in)
    }

    fn held(&self) -> bool {
        let host = self.host.upgrade();
        host.is_some_and(|host| host.holds_sign_in(&self.signed_in.0, &self.signed_in.1))
    }

    fn renew(&mut self, next: &Self) -> bool {
        self.signed_in == next.signed_in && self.current()
    }

    fn with_composer_authority<T>(&self, scope: &str, action: impl FnOnce(&str) -> T) -> Option<T> {
        let here = self.signed_in.0 == scope && any(&self.apps) && self.current();
        here.then(|| action(&self.typed))
    }
}

type Surface = AcpProposalSurface<ServiceAccess>;

/// The proposals as the connected apps show them.
struct Shown {
    surface: Arc<Surface>,
    follows: AbortHandle,
}

/// The proposal that waits for the person: its session, and its id.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    session: String,
    request: String,
}

/// The last review an app got.
struct Reviewed {
    id: String,
    request: String,
    save: AcpProposalSave,
}

pub(crate) struct ServiceAgents {
    adapter: Arc<Adapter<ServiceAccess>>,
    host: Weak<HeadlessHost>,
    hub: Hub,
    allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Held for writing while the engine takes another sign-in.
    switch: &'static RwLock<()>,
    /// Names this run of the engine.
    run: Uuid,
    /// The sign-in that the agents run under.
    bound: tokio::sync::Mutex<Option<SignedIn>>,
    /// The names of that person's agents, for the rows of their sessions. None: nobody's agents run here now.
    named: Mutex<Option<(SignedIn, Names)>>,
    /// The connected apps that show reviews. It changes under `shown` alone.
    apps: Arc<AtomicUsize>,
    shown: Mutex<Option<Shown>>,
    /// The request of the proposal that waits. It changes under `shown` alone, so none outlives the last app.
    asked: Mutex<Option<Asked>>,
    reviewed: tokio::sync::Mutex<Option<Reviewed>>,
    signs_in: Notify,
    decided: Notify,
}

/// An app that shows reviews is connected, until this is dropped.
pub(crate) struct AppShows(Arc<ServiceAgents>);

impl Drop for AppShows {
    fn drop(&mut self) {
        self.0.app_leaves();
    }
}

fn request_id(proposal: Uuid) -> String {
    format!("ca_{}", proposal.simple())
}

impl ServiceAgents {
    /// The agents that the person approved in `home`, for the engine whose sessions are in `data`. `allowed`: whether
    /// the managed policy allows them now.
    pub(crate) fn new(
        host: &Arc<HeadlessHost>,
        hub: Hub,
        data: PathBuf,
        home: PathBuf,
        allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<ServiceAgents> {
        // Each call leaks this one lock. That is fine: an engine calls it once in its process.
        let switch: &'static RwLock<()> = Box::leak(Box::default());
        let setup = Setup {
            data,
            registry: Registry::at(Some(home)),
            allowed: allowed.clone(),
            account_switch: switch,
        };
        Arc::new(ServiceAgents {
            adapter: Arc::new(Adapter::new(setup)),
            host: Arc::downgrade(host),
            hub,
            allowed,
            switch,
            run: Uuid::new_v4(),
            bound: Default::default(),
            named: Default::default(),
            apps: Default::default(),
            shown: Default::default(),
            asked: Default::default(),
            reviewed: Default::default(),
            signs_in: Notify::new(),
            decided: Notify::new(),
        })
    }

    /// Ends the agents of a sign-in when the engine takes another one, until the engine stops.
    pub(crate) async fn follow_sign_in(self: Arc<Self>, workbench: Workbench) {
        loop {
            self.signs_in.notified().await;
            if any(&self.apps) {
                if let Err(why) = self.bind(&workbench).await {
                    log::debug!("custom agents after a sign-in: {why:?}");
                }
                continue;
            }
            let mut bound = self.bound.lock().await;
            let now = self.host.upgrade().map(|host| host.signed_in());
            // Also with none bound: the agents kept for a sign-in before end once it no longer holds.
            if *bound != now {
                self.release(&workbench, &mut bound).await;
            }
        }
    }

    /// Hold while the engine takes another sign-in: no proposal and no start is accepted meanwhile.
    pub(crate) fn switches(&self) -> RwLockWriteGuard<'_, ()> {
        self.switch.write().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn signed_in(&self) {
        self.signs_in.notify_one();
    }

    /// An app that shows the person a review connected.
    pub(crate) fn app_joins(self: &Arc<Self>, workbench: &Workbench) -> AppShows {
        // Before an agent can run: an update and a sleep wait for its turn.
        workbench.local_acp_holds_machine();
        let mut shown = lock(&self.shown);
        self.apps.fetch_add(1, Ordering::SeqCst);
        if shown.is_none()
            && let Some((surface, signal)) = Surface::mount(&self.adapter, &Handle::current(), workbench)
        {
            let surface = Arc::new(surface);
            let follow = self.clone().follow(surface.clone(), signal, workbench.clone());
            *shown = Some(Shown {
                surface,
                follows: nexus_task::spawn(follow).abort_handle(),
            });
        }
        drop(shown);
        AppShows(self.clone())
    }

    fn app_leaves(&self) {
        let mut shown = lock(&self.shown);
        if self.apps.fetch_sub(1, Ordering::SeqCst) > 1 {
            return;
        }
        if let Some(Shown { surface, follows }) = shown.take() {
            follows.abort();
            surface.deactivate();
            self.set_asked(None);
        }
    }

    /// Keeps the session's request as its proposal is: there while the run of the agent that made it lives.
    async fn follow(self: Arc<Self>, surface: Arc<Surface>, mut signal: mpsc::Receiver<()>, workbench: Workbench) {
        let mut moves = self.hub.moves();
        let bind = || async {
            if let Err(why) = self.bind(&workbench).await {
                log::debug!("custom agents for an app: {why:?}");
            }
        };
        bind().await;
        // The person's sessions are in no list before this, so an app is not left to ask again.
        let mut tries = tokio::time::interval_at(tokio::time::Instant::now() + TRIES_AGAIN, TRIES_AGAIN);
        tries.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let waits = self.look(&surface).await;
            let session = waits.as_ref().map(|asked| asked.session.clone());
            self.asks(&surface, waits);
            loop {
                tokio::select! {
                    signal = signal.next() => match signal {
                        Some(()) => break,
                        None => return,
                    },
                    () = self.decided.notified() => break,
                    moved = moves.recv() => match moved {
                        Ok(Moved::Session(id)) if session.as_ref() == Some(&id) => break,
                        Ok(Moved::Every) | Err(RecvError::Lagged(_)) => break,
                        Ok(_) => {}
                        Err(RecvError::Closed) => return,
                    },
                    () = tokio::time::sleep(LOOKS_AGAIN), if session.is_some() => break,
                    _ = tries.tick() => bind().await,
                }
            }
        }
    }

    async fn look(&self, surface: &Surface) -> Option<Asked> {
        // A decision of the person is never refused because this look holds the queue.
        let _decides = self.reviewed.lock().await;
        let (session, proposal) = surface.waiting().await?;
        Some(Asked {
            session,
            request: request_id(proposal),
        })
    }

    /// Takes what a look at `surface` found. The last app can leave between the two, and an abort does not stop a task
    /// before its next wait: what such a look found is of no use any more.
    fn asks(&self, surface: &Arc<Surface>, now: Option<Asked>) {
        let shown = lock(&self.shown);
        if shown.as_ref().is_some_and(|shown| Arc::ptr_eq(&shown.surface, surface)) {
            self.set_asked(now);
        }
    }

    /// Call with `shown` locked.
    fn set_asked(&self, now: Option<Asked>) {
        let before = {
            let mut asked = lock(&self.asked);
            if *asked == now {
                return;
            }
            std::mem::replace(&mut *asked, now.clone())
        };
        for asked in [before, now].into_iter().flatten() {
            self.hub.moved(Moved::Session(asked.session));
        }
    }

    /// The request of `session` for the person, as its watch shows it.
    pub(crate) fn request_of(&self, session: &str) -> Option<String> {
        let asked = lock(&self.asked);
        let asked = asked.as_ref().filter(|asked| asked.session == session)?;
        Some(asked.request.clone())
    }

    /// What marks input as typed by the person in an app that shows reviews. An agent may propose only in a turn that
    /// such input started. It gives that app no right it lacks: the same app could approve.
    pub(crate) fn typed(&self) -> Option<String> {
        Some(self.typed_under(&self.host.upgrade()?.signed_in()))
    }

    fn typed_under(&self, signed_in: &SignedIn) -> String {
        format!("{}\n{}", self.run, signed_in.1)
    }

    /// Unbinds the agents of the sign-in before. The same person's go on while the engine keeps that sign-in for them
    /// ([`HeadlessHost::sign_in_keeping`]); all others end.
    async fn release(&self, workbench: &Workbench, bound: &mut Option<SignedIn>) {
        *bound = None;
        let had = lock(&self.named).take().is_some();
        let left = self
            .adapter
            .set_account_keeping(None, |live| workbench.request_stop_local_acp_but(live));
        if let Some(epoch) = left
            && let Err(error) = self.adapter.clone().transition(workbench.clone(), epoch).await
        {
            log::debug!("custom agents of an account that left: {error}");
        }
        if had {
            self.hub.moved(Moved::Every);
        }
        self.decided.notify_one();
    }

    /// Runs the agents of whoever is signed in now. Quick while that is who they run for already.
    async fn bind(&self, workbench: &Workbench) -> Result<(), Refused> {
        let mut bound = self.bound.lock().await;
        let host = self
            .host
            .upgrade()
            .ok_or_else(|| unavailable("The engine is stopping."))?;
        let now = host.signed_in();
        if bound.as_ref() == Some(&now) {
            return Ok(());
        }
        self.release(workbench, &mut bound).await;
        if now.1.is_empty() || SessionScope::decode(&now.0).is_local() {
            return Err(unavailable("Sign in to Nexus first."));
        }
        if !(self.allowed)() {
            return Err(unavailable(
                "Agents of your own are off in this organization-managed install.",
            ));
        }
        let client = host.client().ok_or_else(|| unavailable("Sign in to Nexus first."))?;
        let me = client.get(TENANT).await.map_err(|error| {
            log::debug!("custom agents: who is signed in: {error}");
            unavailable("Nexus could not check who is signed in. Try again.")
        })?;
        let (person, organization) =
            who(&me, &now.0).ok_or_else(|| unavailable("Nexus could not tell who is signed in."))?;
        let access = ServiceAccess {
            host: self.host.clone(),
            apps: self.apps.clone(),
            typed: self.typed_under(&now),
            signed_in: now.clone(),
        };
        let account = AccountBinding::new(now.0.clone(), person_id(&person), organization, access);
        if let Some(epoch) = self
            .adapter
            .set_account_keeping(Some(account), |live| workbench.request_stop_local_acp_but(live))
        {
            let ready = self.adapter.clone().transition(workbench.clone(), epoch).await;
            ready.map_err(Refused::Unavailable)?;
        }
        *bound = Some(now);
        self.learn_names().await;
        // Their sessions are in the lists from now on.
        self.hub.moved(Moved::Every);
        Ok(())
    }

    /// Reads the names again. The person's sessions are shown without a name when they cannot be read.
    async fn learn_names(&self) {
        let Some(host) = self.host.upgrade() else { return };
        let (now, adapter) = (host.signed_in(), self.adapter.clone());
        let names = nexus_task::spawn_blocking(move || adapter.names()).await;
        let names = names.map_err(|error| error.to_string()).and_then(|names| names);
        let names = names.unwrap_or_else(|error| {
            log::debug!("the names of custom agents: {error}");
            Names::new()
        });
        *lock(&self.named) = Some((now, names));
    }

    /// The names of the agents of whoever is signed in now. None: none of their sessions can be read now.
    pub(crate) fn names(&self) -> Option<Names> {
        let now = self.host.upgrade()?.signed_in();
        let named = lock(&self.named);
        named
            .as_ref()
            .filter(|(who, _)| *who == now)
            .map(|(_, names)| names.clone())
    }

    /// Runs and stops the person's agents, once it is known whose they are.
    pub(crate) async fn runner(&self, workbench: &Workbench) -> Result<AcpRunner<ServiceAccess>, Refused> {
        self.bind(workbench).await?;
        Ok(AcpRunner::new(
            self.adapter.clone(),
            workbench.clone(),
            Handle::current(),
        ))
    }

    fn surface(&self) -> Result<Arc<Surface>, Refused> {
        let shown = lock(&self.shown);
        let shown = shown.as_ref();
        shown
            .map(|shown| shown.surface.clone())
            .ok_or_else(|| unavailable("No connected app can show the review."))
    }

    async fn waits(&self, surface: &Surface, request: &str) -> bool {
        let waits = surface.waiting().await;
        waits.is_some_and(|(_, proposal)| request_id(proposal) == request)
    }

    pub(crate) async fn list(&self, workbench: &Workbench) -> Result<Vec<CustomAgent>, Refused> {
        self.bind(workbench).await?;
        let adapter = self.adapter.clone();
        let approved = nexus_task::spawn_blocking(move || adapter.approved())
            .await
            .map_err(|error| Refused::Failed(error.to_string()))?
            .map_err(Refused::Unavailable)?;
        Ok(approved
            .into_iter()
            .map(|agent| CustomAgent {
                id: agent.id.to_string(),
                name: agent.name,
                command: agent.command_label,
                problem: agent.reason.map(str::to_owned),
            })
            .collect())
    }

    /// All of a proposal, as it is now. Only what this answers can be approved, and only until the next review.
    pub(crate) async fn review(
        &self,
        workbench: &Workbench,
        request: &str,
    ) -> Result<ReviewCustomAgentAnswer, Refused> {
        self.bind(workbench).await?;
        let surface = self.surface()?;
        let mut reviewed = self.reviewed.lock().await;
        if !self.waits(&surface, request).await {
            return Err(Refused::NotOpen);
        }
        *reviewed = None;
        let review = match surface.review_pending().await {
            Ok(review) if request_id(review.proposal()) == request => review,
            Ok(_) => return Err(Refused::NotOpen),
            Err(why) if self.waits(&surface, request).await => return Err(Refused::Failed(why)),
            Err(_) => return Err(Refused::NotOpen),
        };
        let preview = review.preview();
        let answer = |review, problem, declaration: Option<&Declaration>| ReviewCustomAgentAnswer {
            review,
            problem,
            proposed: ProposedAgent {
                name: preview.name().to_owned(),
                command: declaration.map(|declared| declared.command.clone()),
                program: declaration.map(|declared| declared.resolved.to_string_lossy().into_owned()),
                args: declaration.map(|declared| declared.args.clone()).unwrap_or_default(),
                folder: CustomAgentFolder::Project,
                environment: preview.environment_names().to_vec(),
                tools: declaration.map(tools).unwrap_or_default(),
                profile: preview.submitted_json().to_owned(),
            },
            warning: REVIEW_WARNING.to_owned(),
        };
        let declared = match preview.declaration() {
            Ok(declared) => declared,
            Err(why) => return Ok(answer(None, Some(why.to_owned()), None)),
        };
        // It checks the program again, so the person never approves another than the one shown.
        let save = match surface.prepare_save(&review, Default::default()).await {
            Ok(save) => save,
            Err(why) if self.waits(&surface, request).await => return Ok(answer(None, Some(why), Some(declared))),
            Err(_) => return Err(Refused::NotOpen),
        };
        let id = format!("cr_{}", Uuid::new_v4().simple());
        let answer = answer(Some(id.clone()), None, Some(save.preview().declaration()));
        *reviewed = Some(Reviewed {
            id,
            request: request.to_owned(),
            save,
        });
        Ok(answer)
    }

    /// Approves what the review with `id` showed. Answers the agent's id.
    pub(crate) async fn approve(&self, workbench: &Workbench, id: &str) -> Result<String, Refused> {
        self.bind(workbench).await?;
        let surface = self.surface()?;
        let mut reviewed = self.reviewed.lock().await;
        let Some(Reviewed { request, save, .. }) = reviewed.as_ref().filter(|last| last.id == id) else {
            return Err(Refused::Changed);
        };
        let approved = surface.approve(save.clone()).await;
        let error = match approved {
            Ok(agent) => {
                *reviewed = None;
                self.learn_names().await;
                self.decided.notify_one();
                return Ok(agent.to_string());
            }
            Err(error) => error,
        };
        let refused = match error {
            AcpProposalSaveError::Retryable => {
                return Err(Refused::Failed("Nexus could not save the approval. Try again.".into()));
            }
            AcpProposalSaveError::PreviewChanged => Refused::Changed,
            AcpProposalSaveError::Conflict(conflict) => Refused::Exists(conflict.to_string()),
            AcpProposalSaveError::Stale if self.waits(&surface, request).await => Refused::Changed,
            AcpProposalSaveError::Stale => Refused::NotOpen,
        };
        *reviewed = None;
        self.decided.notify_one();
        Err(refused)
    }

    pub(crate) async fn decline(&self, workbench: &Workbench, request: &str) -> Result<(), Refused> {
        self.bind(workbench).await?;
        let surface = self.surface()?;
        let mut reviewed = self.reviewed.lock().await;
        let pending = surface.pending_decline().await;
        let Some((_, pending)) = pending.filter(|(_, pending)| request_id(pending.proposal()) == request) else {
            return Err(Refused::NotOpen);
        };
        let declined = surface.decline_pending(pending).await;
        self.decided.notify_one();
        match declined {
            Ok(()) => {
                *reviewed = None;
                Ok(())
            }
            Err(why) if self.waits(&surface, request).await => Err(Refused::Failed(why)),
            Err(_) => Err(Refused::NotOpen),
        }
    }

    /// Takes the approval of `agent` back, and stops its sessions. No start is under way when it answers.
    pub(crate) async fn revoke(&self, workbench: &Workbench, agent: &str) -> Result<(), Refused> {
        self.bind(workbench).await?;
        let id = ProfileId::parse(agent).ok_or(Refused::NotFound)?;
        let (adapter, workbench) = (self.adapter.clone(), workbench.clone());
        nexus_task::spawn_blocking(move || {
            let authority = adapter
                .authority()
                .map_err(|_| unavailable("Agents of your own are not available now. Try again."))?;
            let target = adapter
                .revoke_target(&authority, id)
                .map_err(|why| match why.as_str() {
                    NOT_APPROVED => Refused::NotFound,
                    _ => Refused::Failed(why),
                })?
                .ok_or(Refused::NotFound)?;
            adapter
                .revoke_profile(&workbench, &authority, &target)
                .map_err(Refused::Failed)
        })
        .await
        .map_err(|error| Refused::Failed(error.to_string()))?
    }

    /// Starts a session on an approved agent with its first message. Answers the session's id.
    pub(crate) async fn start(
        &self,
        workbench: &Workbench,
        agent: &str,
        project: String,
        text: String,
    ) -> Result<String, Refused> {
        let agents = self.list(workbench).await?;
        let approved = agents.into_iter().find(|approved| approved.id == agent);
        let profile = ProfileId::parse(agent).ok_or(Refused::NotFound)?;
        if let Some(problem) = approved.ok_or(Refused::NotFound)?.problem {
            return Err(Refused::Unavailable(problem));
        }
        let new = NewSession {
            profile,
            project,
            title: title(&text),
            prompt: text,
        };
        // It checks the approval again, under the lock that a revoke takes.
        let runner = self.runner(workbench).await?;
        let _sending = workbench.admit_local_acp().map_err(Refused::Unavailable)?;
        let started = runner.start(new, None, None).await.map_err(Refused::Failed)?;
        Ok(started.id)
    }

    /// Ends every agent, and starts no more.
    pub(crate) async fn shutdown(&self, workbench: &Workbench, within: Duration) {
        let ends = self.adapter.shutdown(workbench, false);
        if tokio::time::timeout(within, ends).await.is_err() {
            workbench.force_stop_local_acp();
        }
    }

    /// The review that an agent's proposal goes to, or None while no connected app can show one.
    pub(crate) fn proposals(&self) -> Option<Result<Arc<dyn Review>, Unavailable>> {
        lock(&self.shown).is_some().then(|| self.adapter.review())
    }

    /// The approved agents for an agent's own list: their names, and whether each can start.
    pub(crate) fn profiles(&self) -> Result<Value, String> {
        let agents = self.adapter.approved()?.into_iter();
        Ok(serde_json::json!({"profiles": agents.map(|agent| serde_json::json!({
            "id": agent.id.to_string(), "name": agent.name, "launchable": agent.launchable(), "reason": agent.reason,
        })).collect::<Vec<_>>()}))
    }

    pub(crate) fn with_owner(&self, action: &mut dyn FnMut(&str, LocalScope)) -> Result<(), String> {
        self.adapter.with_owner(action)
    }

    pub(crate) fn with_kept_owner(&self, scope: &str, action: &mut dyn FnMut(LocalScope)) -> Result<(), String> {
        self.adapter.with_kept_owner(scope, action)
    }

    pub(crate) fn with_publication(&self, publish: &mut dyn FnMut(&str, LocalScope)) -> Result<(), String> {
        self.adapter.with_publication(publish)
    }
}

/// The person and the organization's lasting id in Gateway's answer, when the answer is about the organization of
/// `scope`.
fn who(me: &Value, scope: &str) -> Option<(String, String)> {
    let field = |of: &str, name: &str| {
        let value = me.get(of)?.get(name)?.as_str()?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    let person = field("user", "id").or_else(|| field("user", "email"))?;
    let organization = field("tenant", "id")?;
    let (_, signed_in_to) = scope.rsplit_once('|')?;
    let same = signed_in_to == organization || field("tenant", "slug").is_some_and(|slug| slug == signed_in_to);
    same.then_some((person, organization))
}

/// The groups of Nexus tools that an agent gets, by their names in a proposal.
fn tools(declared: &Declaration) -> Vec<String> {
    if !declared.tools_enabled {
        return Vec::new();
    }
    let named = |group: &ToolGroup| Some(serde_json::to_value(group).ok()?.as_str()?.to_owned());
    declared.tools.iter().filter_map(named).collect()
}

fn title(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    line.chars().take(TITLE).collect()
}

/// What the test plays as the agents: a proposal from a run that lives while `lives` is true. For
/// `v2::custom_agents_tests`, which run on Linux only.
#[cfg(all(test, target_os = "linux"))]
impl ServiceAgents {
    pub(crate) fn proposes(
        &self,
        session: &str,
        profile: &str,
        lives: Arc<std::sync::atomic::AtomicBool>,
    ) -> nexus_workbench::app_actions::acp_setup::Outcome {
        self.adapter.test_proposes(session, profile, lives)
    }

    pub(crate) async fn bound(&self) -> bool {
        self.bound.lock().await.is_some()
    }

    /// A look at the queue that ends after `meanwhile`: the order that an abort of `follow` cannot rule out.
    pub(crate) async fn looks_during(&self, meanwhile: impl Future<Output = ()>) {
        let surface = self.surface().expect("an app that shows reviews");
        let found = self.look(&surface).await;
        assert!(found.is_some(), "a proposal waits");
        meanwhile.await;
        self.asks(&surface, found);
    }
}

/// Lets approved agents start in this process, under the managed policy. The desktop app's own binary did it already
/// where its switch is on, and then this changes nothing.
#[cfg(target_os = "linux")]
pub(crate) fn install_launch(data: &std::path::Path) {
    use nexus_workbench::agent_cli_config::{DIR, EmptyConfig, enabled};
    static EMPTY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let _ = EMPTY.set(data.join(DIR));
    nexus_workbench::local_acp::install_launch_setup(nexus_desktop_core::local_acp::check_launch_policy, || {
        let dir = std::sync::OnceLock::get(&EMPTY).filter(|_| enabled())?;
        EmptyConfig::prepare(dir)
    });
}
