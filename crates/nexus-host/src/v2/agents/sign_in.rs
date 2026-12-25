//! `agentAccounts`: the person signs an agent in and out, and picks the account of new sessions (docs/protocol,
//! "Agents"). The agent's own login does the work ([`nexus_workbench::agent_login`]), so this host sees no password and
//! keeps no code.
//!
//! A sign-in is a task of its own: it goes on when the app leaves. It ends when the login ends, or when a read every
//! [`POLL`] finds the account signed in, whichever comes first.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use futures::stream::FuturesUnordered;
use nexus_desktop_core::settings::Settings;
use nexus_protocol::agents::{
    AccountState, AgentAbility, AgentChange, AgentSignIn, ChangeAgentArgs, ContinueAgentSignInArgs, InstallState,
    SignInAgentAnswer, SignInAgentArgs, SignInMode, SignInState, SignInStep,
};
use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::wire::Time;
use nexus_workbench::agent_login::{self, Event, Exit, Finish, Mode, Runner, Unsuccessful, way};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::plans::{PlanUsage, ResetOutcome};
use tokio::sync::Notify;

use super::super::calls::{Answer, Client, args, failed, ok};
use super::{Agents, Ask, Held, Reading, named, no_machine};
use crate::server::{Peer, Server};

/// How often a sign-in that waits looks whether the account is signed in.
const POLL: Duration = Duration::from_secs(3);

pub(in super::super) const COMMANDS: &[&str] = &[
    ops::SignInAgent::INFO.name,
    ops::ContinueAgentSignIn::INFO.name,
    ops::ChangeAgent::INFO.name,
];

/// Whether an app at `peer` changes the accounts here. One that Gateway relays to the person's own computer does not:
/// their plans are theirs to sign in at that computer. A cloud machine has no other way in.
pub(in super::super) fn offered(server: &Server, peer: Peer) -> bool {
    peer == Peer::Local || server.on_cloud()
}

/// One login to run.
#[derive(Debug, Clone)]
pub(in super::super) struct Login {
    pub(in super::super) agent: SessionAgent,
    /// None: the agent's own.
    pub(in super::super) account: Option<String>,
    pub(in super::super) dir: Option<PathBuf>,
    /// A known email, which the agent can fill in.
    pub(super) email: Option<String>,
    pub(in super::super) mode: Mode,
}

/// A sign-in, and its login while that runs.
pub(in super::super) struct SignIn {
    pub(super) shown: AgentSignIn,
    /// The folder of the account that it adds, until that is signed in.
    adds: Option<String>,
    runner: Option<Runner>,
    cancel: Arc<Notify>,
}

impl SignIn {
    pub(super) fn runs(&self) -> bool {
        matches!(
            self.shown.state,
            SignInState::Starting | SignInState::Waiting | SignInState::Reading
        )
    }

    /// The account that is not there yet for the apps.
    pub(super) fn adds(&self) -> Option<&str> {
        self.adds.as_deref()
    }

    fn starts_over(&mut self, mode: SignInMode, opened: bool, takes_code: bool) {
        self.shown = AgentSignIn {
            id: std::mem::take(&mut self.shown.id),
            account: self.shown.account.take(),
            opened,
            takes_code,
            ..waits(mode)
        };
    }
}

fn waits(mode: SignInMode) -> AgentSignIn {
    AgentSignIn {
        id: String::new(),
        account: None,
        mode,
        state: SignInState::Starting,
        link: None,
        opened: false,
        code: None,
        code_ends_at: None,
        takes_code: false,
        message: None,
    }
}

fn wire(mode: Mode) -> SignInMode {
    match mode {
        Mode::Browser => SignInMode::Browser,
        Mode::DeviceCode => SignInMode::DeviceCode,
    }
}

/// How a sign-in ended.
struct End {
    state: SignInState,
    message: Option<String>,
    /// The account that it is about, when that is not the one it began with.
    account: Option<String>,
}

impl End {
    fn new(state: SignInState, message: Option<String>) -> End {
        End {
            state,
            message,
            account: None,
        }
    }

    /// Whether the account that the sign-in added stays.
    fn keeps(&self) -> bool {
        matches!(self.state, SignInState::Done | SignInState::NoPlan)
    }
}

fn wrong(param: &str, message: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

impl Held {
    pub(super) fn installed(&self) -> bool {
        self.install
            .as_ref()
            .is_some_and(|install| install.state == InstallState::Installed)
    }

    /// What this host can do for `agent` now. `settings`: it may change the person's settings.
    pub(super) fn can(&self, server: &Server, agent: SessionAgent, settings: bool) -> Vec<AgentAbility> {
        let Some(way) = way(agent).filter(|_| self.installed()) else {
            return Vec::new();
        };
        let mut can = vec![AgentAbility::SignIn, AgentAbility::SignOut];
        if way.device_code {
            can.push(AgentAbility::DeviceCode);
        }
        // Accounts beside the agent's own need the person's settings, which say where sessions start.
        if settings && server.api.workbench().accounts_root().is_ok() {
            can.extend([
                AgentAbility::AddAccount,
                AgentAbility::StartOn,
                AgentAbility::SwitchAccounts,
            ]);
        }
        if way.banks_resets {
            can.push(AgentAbility::UseReset);
        }
        can
    }
}

impl Agents {
    fn sign_in_of<T>(&self, agent: SessionAgent, change: impl FnOnce(&mut SignIn) -> T) -> Option<T> {
        let changed = self.held().get_mut(&agent)?.sign_in.as_mut().map(change);
        self.moved();
        changed
    }

    /// Follows a login to its end. The caller put the [`SignIn`] in its place.
    async fn runs(self, server: Arc<Server>, login: Login, cancel: Arc<Notify>) {
        let agent = login.agent;
        let (runner, events) = self.programs.sign_in(&server, login.clone());
        self.sign_in_of(agent, |sign_in| sign_in.runner = Some(runner));
        let end = tokio::select! {
            end = self.follow(&server, &login, events) => end,
            () = cancel.notified() => End::new(SignInState::Cancelled, None),
        };
        let added = self.sign_in_of(agent, |sign_in| {
            // Dropped, it ends a login that still waits.
            sign_in.runner = None;
            sign_in.adds.take()
        });
        if let Some(added) = added.flatten().filter(|_| !end.keeps()) {
            self.forget(&server, agent, added).await;
        }
        self.sign_in_of(agent, |sign_in| {
            let AgentSignIn { id, account, mode, .. } = sign_in.shown.clone();
            sign_in.shown = AgentSignIn {
                id,
                account: match end.keeps() {
                    true => Some(login.account.clone().unwrap_or_default()),
                    false => end.account.or(account),
                },
                state: end.state,
                message: end.message,
                ..waits(mode)
            };
        });
    }

    /// Takes back a sign-in whose login never started, with the account that it added.
    pub(in super::super) async fn gives_up(&self, server: &Arc<Server>, agent: SessionAgent) {
        if let Some(added) = self.sign_in_of(agent, |sign_in| sign_in.adds.clone()).flatten() {
            self.forget(server, agent, added).await;
        }
        if let Some(held) = self.held().get_mut(&agent) {
            held.sign_in = None;
        }
        self.moved();
    }

    /// Deletes an account that never signed in.
    async fn forget(&self, server: &Arc<Server>, agent: SessionAgent, account: String) {
        if let Some(held) = self.held().get_mut(&agent) {
            held.accounts.retain(|each| each.id != account);
        }
        let workbench = server.api.workbench().clone();
        let removed = nexus_task::spawn_blocking(move || workbench.remove_account(agent, &account)).await;
        if let Ok(Err(error)) = removed {
            eprintln!("nexus-host: could not delete an unused account: {error}");
        }
    }

    async fn follow(&self, server: &Arc<Server>, login: &Login, mut events: UnboundedReceiver<Event>) -> End {
        let agent = login.agent;
        let has_browser = self.programs.has_browser(server);
        let mut said = None;
        let mut reads = FuturesUnordered::new();
        let mut poll = tokio::time::interval_at(tokio::time::Instant::now() + POLL, POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let event = tokio::select! {
                event = events.next() => event.unwrap_or(Event::Exited(Exit::Cancelled)),
                Some(read) = reads.next() => {
                    let read: Option<PlanUsage> = read;
                    match read {
                        Some(plan) if plan.signed_in => return self.signed_in(server, login, Some(plan)).await,
                        _ => continue,
                    }
                }
                _ = poll.tick(), if reads.is_empty() => {
                    let (programs, server, login) = (self.programs.clone(), server.clone(), login.clone());
                    reads.push(async move {
                        let read = nexus_task::spawn_blocking(move || programs.read_login(&server, &login));
                        read.await.ok().flatten()
                    });
                    continue;
                }
            };
            match event {
                Event::Started(mode) => {
                    said = None;
                    let browser = mode == Mode::Browser;
                    let takes = browser && way(agent).is_some_and(|way| way.pastes_code);
                    self.sign_in_of(agent, |sign_in| {
                        sign_in.starts_over(wire(mode), browser && has_browser, takes);
                    });
                }
                Event::Link(link) => {
                    self.sign_in_of(agent, |sign_in| {
                        sign_in.shown.link = Some(link);
                        sign_in.shown.state = SignInState::Waiting;
                    });
                }
                Event::Code { code, expires_at } => {
                    let left = expires_at.saturating_duration_since(std::time::Instant::now());
                    let ends = chrono::Utc::now() + left;
                    self.sign_in_of(agent, |sign_in| {
                        sign_in.shown.code = Some(code);
                        sign_in.shown.code_ends_at =
                            Some(Time(ends.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)));
                        sign_in.shown.state = SignInState::Waiting;
                    });
                }
                Event::Line(line) => {
                    said = Some(line.clone());
                    self.sign_in_of(agent, |sign_in| sign_in.shown.message = Some(line));
                }
                Event::Exited(Exit::Status(Some(0))) => return self.signed_in(server, login, None).await,
                Event::Exited(exit) => return ended(exit, said),
            }
        }
    }

    /// The login is done: reads every account of the agent, and says what this one is. `seen`: a read that found it
    /// signed in, before the login ended.
    async fn signed_in(&self, server: &Arc<Server>, login: &Login, seen: Option<PlanUsage>) -> End {
        let agent = login.agent;
        self.sign_in_of(agent, |sign_in| {
            sign_in.shown.state = SignInState::Reading;
            sign_in.runner = None;
        });
        let (programs, on) = (self.programs.clone(), server.clone());
        let reading = nexus_task::spawn_blocking(move || programs.read(&on, agent, Ask::Check));
        let Ok(reading) = reading.await else {
            return End::new(SignInState::Failed, Some("Nexus could not read the account.".into()));
        };
        let Reading { plans, .. } = &reading;
        let (own, others): (Vec<_>, Vec<_>) = plans.iter().cloned().partition(|plan| plan.account == login.account);
        let own = own.into_iter().next().filter(|own| own.signed_in).or(seen).or_else(|| {
            let mut plans = plans.iter();
            plans.find(|plan| plan.account == login.account).cloned()
        });
        let Some(own) = own else {
            return End::new(SignInState::Failed, Some("Nexus could not read the account.".into()));
        };
        let new = self
            .held()
            .get(&agent)
            .and_then(|held| held.sign_in.as_ref())
            .is_some_and(|sign_in| sign_in.adds.is_some());
        let end = match agent_login::finish(&own, &others, new, true) {
            Finish::Duplicate(_) => {
                let first = others.iter().find(|other| agent_login::same_login(other, &own));
                return End {
                    account: first.map(|first| first.account.clone().unwrap_or_default()),
                    ..End::new(SignInState::Duplicate, None)
                };
            }
            Finish::NoPlan(_) => End::new(SignInState::NoPlan, None),
            // Signed in, as its login said. The account says why its limits are not there.
            Finish::Done | Finish::Unread(_) | Finish::NotYet => End::new(SignInState::Done, None),
        };
        server.api.workbench().checked_plans(plans);
        if let Some(held) = self.held().get_mut(&agent) {
            held.took(&reading, super::super::now());
            // A read that runs now can have begun before the login ended.
            held.again |= held.reads;
        }
        // The only account that can pay is the one that sessions start on.
        let only = own.signed_in && !others.iter().any(|other| other.signed_in);
        if only && end.state == SignInState::Done {
            self.starts_on(server, agent, login.account.clone()).await;
        }
        end
    }

    /// New sessions start on `account`, when this host may change the person's settings.
    async fn starts_on(&self, server: &Arc<Server>, agent: SessionAgent, account: Option<String>) {
        let org = org(server);
        let chosen = self
            .settle(server, move |settings| {
                start_on(settings, org.as_deref(), agent, account.clone())
            })
            .await;
        if let Err(error) = chosen {
            eprintln!(
                "nexus-host: the settings did not take the account of new sessions: {}",
                error.message
            );
        }
    }

    /// Changes the person's settings, and the running sessions' workbench with them. Nothing on a host without them.
    async fn settle(&self, server: &Arc<Server>, change: impl FnOnce(&mut Settings) + Send + 'static) -> Answer<()> {
        let Some(settings) = self.programs.settings() else {
            return Ok(());
        };
        let workbench = server.api.workbench().clone();
        let org = org(server);
        let saved = nexus_task::spawn_blocking(move || {
            let (saved, ()) = settings.change(|settings| {
                change(settings);
                Ok(())
            })?;
            let choices = match org {
                Some(org) => saved.account_choices_in(&org),
                None => saved.account_choices(),
            };
            workbench.apply_account_choices(&choices);
            Ok::<_, String>(())
        });
        saved
            .await
            .map_err(|error| failed(error.to_string()))?
            .map_err(failed)?;
        self.moved();
        Ok(())
    }
}

fn ended(exit: Exit, said: Option<String>) -> End {
    match exit {
        Exit::Cancelled => End::new(SignInState::Cancelled, None),
        Exit::TimedOut => End::new(SignInState::TimedOut, None),
        Exit::NotStarted(error) => End::new(SignInState::Failed, Some(error)),
        Exit::Status(status) => match agent_login::unsuccessful(status, said) {
            Unsuccessful::Cancelled => End::new(SignInState::Cancelled, None),
            Unsuccessful::TimedOut => End::new(SignInState::TimedOut, None),
            Unsuccessful::Failed(reason) => End::new(SignInState::Failed, reason),
        },
    }
}

/// The organization that this host is signed in to, as the settings key its account choices.
fn org(server: &Server) -> Option<String> {
    let scope = server.local.as_ref()?.scope();
    let (_, org) = scope.rsplit_once('|')?;
    (!org.is_empty()).then(|| org.to_owned())
}

fn start_on(settings: &mut Settings, org: Option<&str>, agent: SessionAgent, account: Option<String>) {
    match agent {
        SessionAgent::Claude => settings.claude_account.clone_from(&account),
        SessionAgent::Codex => settings.codex_account.clone_from(&account),
        _ => return,
    }
    if !settings.chosen_accounts.iter().any(|name| name == agent.as_str()) {
        settings.chosen_accounts.push(agent.as_str().into());
    }
    if let Some(org) = org {
        settings.remember_org_account(org, agent.as_str(), account.as_deref());
    }
}

impl Client {
    pub(in super::super) async fn change_agents(&self, call: Call) -> Answer {
        match call.call.as_str() {
            name if name == ops::SignInAgent::INFO.name => self.sign_in_agent(call).await,
            name if name == ops::ContinueAgentSignIn::INFO.name => self.continue_sign_in(call),
            _ => self.change_agent(call).await,
        }
    }

    fn known(&self) -> &Agents {
        &self.server.hub.agents
    }

    /// The agent, when this host can do `ability` for it now.
    fn able(&self, name: &str, ability: AgentAbility, param: &str) -> Answer<SessionAgent> {
        let agent = named(&self.server, name)?;
        let settings = self.known().programs.settings().is_some();
        let can = match self.known().held().get(&agent) {
            Some(held) => held.can(&self.server, agent, settings),
            None => Vec::new(),
        };
        match can.contains(&ability) {
            true => Ok(agent),
            false => Err(wrong(param, format!("This Nexus host can not do that for {name} now."))),
        }
    }

    /// An account in a call: empty is the agent's own.
    fn account(&self, agent: SessionAgent, account: String) -> Answer<Option<String>> {
        if account.is_empty() {
            return Ok(None);
        }
        let there = self.workbench().account_dir(agent, &account);
        there.map_err(|error| wrong("account", error))?;
        Ok(Some(account))
    }

    async fn sign_in_agent(&self, call: Call) -> Answer {
        let args = args::<ops::SignInAgent>(call.args)?;
        let SignInAgentArgs {
            machine,
            agent,
            account,
            new,
            mode,
            ..
        } = args;
        no_machine(machine.as_ref())?;
        let agent = match new {
            true => self.able(&agent, AgentAbility::AddAccount, "new")?,
            false => self.able(&agent, AgentAbility::SignIn, "agent")?,
        };
        let account = self.account(agent, account.unwrap_or_default())?;
        if new && account.is_some() {
            return Err(wrong("account", "A new account takes no account."));
        }
        let known = self.known();
        let code = way(agent).is_some_and(|way| way.device_code);
        let mode = match mode {
            // Its page calls back to this computer, so a browser on another one never gets through.
            None | Some(SignInMode::Browser) if code && !known.programs.has_browser(&self.server) => Mode::DeviceCode,
            None | Some(SignInMode::Browser) => Mode::Browser,
            Some(SignInMode::DeviceCode) if code => Mode::DeviceCode,
            Some(_) => return Err(wrong("mode", "This agent does not sign in that way here.")),
        };
        let id = format!("si_{}", uuid::Uuid::now_v7().simple());
        let cancel = Arc::new(Notify::new());
        let email = {
            let mut all = known.held();
            let held = all.entry(agent).or_default();
            if held.sign_in.as_ref().is_some_and(SignIn::runs) {
                return Err(running());
            }
            held.sign_in = Some(SignIn {
                shown: AgentSignIn {
                    id: id.clone(),
                    account: (!new).then(|| account.clone().unwrap_or_default()),
                    ..waits(wire(mode))
                },
                adds: None,
                runner: None,
                cancel: cancel.clone(),
            });
            let own = account.as_deref().unwrap_or_default();
            let mut accounts = held.accounts.iter().filter(|_| !new);
            accounts.find(|each| each.id == own).and_then(|each| each.email.clone())
        };
        known.moved();
        let mut login = Login {
            agent,
            account,
            dir: None,
            email,
            mode,
        };
        // From the mark to the task that follows the login, this is all that can fail.
        if let Err(error) = self.finds_folder(&mut login, new).await {
            known.gives_up(&self.server, agent).await;
            return Err(failed(error));
        }
        nexus_task::spawn(known.clone().runs(self.server.clone(), login, cancel));
        ok::<ops::SignInAgent>(&SignInAgentAnswer { sign_in: id })
    }

    /// The folder that `login` signs in to. `new`: of an account that it makes.
    async fn finds_folder(&self, login: &mut Login, new: bool) -> Result<(), String> {
        if new {
            let added = self.adds_account(login.agent).await?;
            let adds = |sign_in: &mut SignIn| sign_in.adds = Some(added.clone());
            self.known().sign_in_of(login.agent, adds);
            login.account = Some(added);
        }
        let dir = login.account.as_deref();
        let dir = dir.map(|id| self.workbench().account_dir(login.agent, id));
        login.dir = dir.transpose()?;
        Ok(())
    }

    /// A folder for one more account, which shares what the agent's own has.
    async fn adds_account(&self, agent: SessionAgent) -> Result<String, String> {
        let (programs, server) = (self.known().programs.clone(), self.server.clone());
        let added = nexus_task::spawn_blocking(move || {
            let own = programs.own_folder(&server, agent);
            let own = own.ok_or("This agent manages its own accounts.")?;
            server.api.workbench().add_account(agent, &own)
        });
        added.await.map_err(|error| error.to_string())?
    }

    fn continue_sign_in(&self, call: Call) -> Answer {
        let args = args::<ops::ContinueAgentSignIn>(call.args)?;
        let ContinueAgentSignInArgs {
            machine,
            sign_in: id,
            step,
            ..
        } = args;
        no_machine(machine.as_ref())?;
        let known = self.known();
        {
            let mut all = known.held();
            let mut open = all
                .iter_mut()
                .filter_map(|(agent, held)| Some((*agent, held.sign_in.as_mut()?)));
            let Some((agent, sign_in)) = open.find(|(_, each)| each.shown.id == id && each.runs()) else {
                let error = ErrorObject::new("sign_in_not_open", "This sign-in is over.");
                return Err(error.with_param("signIn"));
            };
            match step {
                SignInStep::Cancel => sign_in.cancel.notify_one(),
                SignInStep::Code { code } => {
                    let runner = sign_in.runner.as_ref().filter(|_| sign_in.shown.takes_code);
                    let code = code.expose().trim();
                    let runner = runner.filter(|_| !code.is_empty() && !code.contains(['\n', '\r']));
                    let runner = runner.ok_or_else(|| wrong("step", "This sign-in takes no such code now."))?;
                    runner.submit_code(code.to_owned());
                    sign_in.shown.message = None;
                }
                SignInStep::DeviceCode => {
                    let runner = sign_in.runner.as_ref();
                    let runner = runner.filter(|_| way(agent).is_some_and(|way| way.device_code));
                    let runner = runner.ok_or_else(|| wrong("step", "This agent does not sign in that way here."))?;
                    runner.device_code();
                    sign_in.starts_over(SignInMode::DeviceCode, false, false);
                }
            }
        }
        known.moved();
        ok::<ops::ContinueAgentSignIn>(&Empty {})
    }

    async fn change_agent(&self, call: Call) -> Answer {
        let args = args::<ops::ChangeAgent>(call.args)?;
        let ChangeAgentArgs {
            machine,
            agent,
            change,
            idempotency_key,
        } = args;
        no_machine(machine.as_ref())?;
        let ability = match &change {
            AgentChange::StartOn { .. } => AgentAbility::StartOn,
            AgentChange::SwitchAccounts { .. } | AgentChange::SkipAccount { .. } => AgentAbility::SwitchAccounts,
            AgentChange::SignOut { .. } => AgentAbility::SignOut,
            AgentChange::UseReset { .. } => AgentAbility::UseReset,
        };
        let agent = self.able(&agent, ability, "change")?;
        let (known, server) = (self.known(), &self.server);
        match change {
            AgentChange::StartOn { account } => {
                let (account, org) = (self.account(agent, account)?, org(server));
                let change = move |settings: &mut Settings| start_on(settings, org.as_deref(), agent, account.clone());
                known.settle(server, change).await?;
            }
            AgentChange::SwitchAccounts { on } => {
                let change = move |settings: &mut Settings| match agent {
                    SessionAgent::Codex => settings.rotate_codex_accounts = Some(on),
                    _ => settings.rotate_accounts = Some(on),
                };
                known.settle(server, change).await?;
            }
            AgentChange::SkipAccount { account, skip } => {
                let account = self.account(agent, account)?;
                let change = move |settings: &mut Settings| {
                    settings.set_rotation_skip(agent.as_str(), account.as_deref(), skip);
                };
                known.settle(server, change).await?;
            }
            AgentChange::SignOut { account } => {
                let account = self.account(agent, account)?;
                self.sign_out(agent, account).await?;
            }
            AgentChange::UseReset { account } => {
                let account = self.account(agent, account)?;
                self.use_reset(agent, account, &idempotency_key).await?;
            }
        }
        ok::<ops::ChangeAgent>(&Empty {})
    }

    async fn sign_out(&self, agent: SessionAgent, account: Option<String>) -> Answer<()> {
        let (known, server) = (self.known(), &self.server);
        let held = known
            .held()
            .get(&agent)
            .is_some_and(|held| held.sign_in.as_ref().is_some_and(SignIn::runs));
        if held {
            return Err(running());
        }
        let (programs, on, id) = (known.programs.clone(), server.clone(), account.clone());
        let out = nexus_task::spawn_blocking(move || programs.sign_out(&on, agent, id.as_deref()));
        out.await.map_err(|error| failed(error.to_string()))?.map_err(failed)?;
        let chosen = self.workbench().account_choice_of(agent);
        let own = account.clone().unwrap_or_default();
        let next = {
            let mut all = known.held();
            let held = all.entry(agent).or_default();
            held.accounts.retain(|each| each.id != own || account.is_none());
            for each in held.accounts.iter_mut().filter(|each| each.id == own) {
                each.state = AccountState::SignedOut;
                (each.email, each.plan, each.limits_at, each.resets, each.problem) = (None, None, None, None, None);
                each.limits.clear();
            }
            let mut signed_in = held.accounts.iter().filter(|each| each.state == AccountState::SignedIn);
            signed_in
                .next()
                .map(|each| (!each.id.is_empty()).then(|| each.id.clone()))
        };
        // New sessions go on where the person is signed in.
        let moves = chosen.is_some_and(|choice| choice.account == account) && (next.is_some() || account.is_some());
        if moves {
            self.known().starts_on(server, agent, next.flatten()).await;
        }
        known.moved();
        known.refresh(server, [agent], Ask::Check, Duration::ZERO);
        Ok(())
    }

    async fn use_reset(&self, agent: SessionAgent, account: Option<String>, key: &str) -> Answer<()> {
        let none_left = || ErrorObject::new("no_reset_left", "The account has no reset to use.").with_param("account");
        let known = self.known();
        // The same key names the same try, so a retry after a lost answer uses no second reset.
        let attempt = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.as_bytes()).to_string();
        let (programs, on) = (known.programs.clone(), self.server.clone());
        let used = nexus_task::spawn_blocking(move || {
            let workbench = on.api.workbench();
            let since = workbench.begin_plan_usage_reset(agent, &account);
            let used = programs.use_reset(&on, agent, account.as_deref(), &attempt);
            match used {
                Ok(_) => workbench.forget_plan_usage_before(agent, account, since),
                Err(_) => workbench.cancel_plan_usage_reset(agent, &account, since),
            }
            used
        });
        let used = used.await.map_err(|error| failed(error.to_string()))?.map_err(failed)?;
        known.refresh(&self.server, [agent], Ask::Check, Duration::ZERO);
        match used {
            ResetOutcome::NoneLeft => Err(none_left()),
            ResetOutcome::Reset | ResetOutcome::NothingToReset | ResetOutcome::AlreadyUsed => Ok(()),
        }
    }
}

fn running() -> ErrorObject {
    ErrorObject::new(
        "sign_in_running",
        "A sign-in of this agent runs already. Cancel it first.",
    )
    .with_param("agent")
}
