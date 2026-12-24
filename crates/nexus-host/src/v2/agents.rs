//! The coding agents of this computer (docs/protocol, "Agents"): what is installed, who is signed in and what is left
//! of each plan. The agents tell it themselves ([`nexus_workbench::usage`]), so a read starts each one and takes
//! seconds. One read serves every app, and what it found stays for the next one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::channel::mpsc::UnboundedReceiver;
use futures::future::BoxFuture;
use nexus_client::local_agents::install::Failure;
use nexus_client::local_agents::{self, LocalAgent};
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::agent_installs::InstallKind;
use nexus_protocol::agents::{
    AccountState, AgentAbility, AgentAccount, AgentInstall, AgentStatus, AgentsChanged, CheckAgentsArgs, InstallState,
    PlanLimit, PlanResets, WatchAgentsArgs,
};
use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use nexus_protocol::wire::Time;
use nexus_workbench::accounts::moves_sessions;
use nexus_workbench::agent_login::{Event, Runner};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::harness::harness;
use nexus_workbench::plans::{NoReading, PlanUsage, ResetOutcome, tier_name};
use tokio::sync::watch;
use tokio::time::Instant;

use super::calls::{Answer, Client, args, ok};
use super::watch::{Over, Pushes};
use crate::server::Server;

mod installs;
mod machine;
mod sign_in;
pub(super) use installs::{COMMANDS as INSTALLS, offered as installs_offered};
pub(crate) use installs::{Replacing, Update};
use sign_in::SignIn;
pub(super) use sign_in::{COMMANDS, Login, offered};

/// An app that begins to watch gets a new read when the last one is older.
const FRESH: Duration = Duration::from_secs(60);
/// How often the agents are read while an app watches.
const EVERY: Duration = Duration::from_secs(5 * 60);
/// The longest that a watch waits for the answer to a call. A sign-out or a reset can take longer.
const HOLD: Duration = Duration::from_secs(5);

/// Why the agents are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// An app watches.
    Watch,
    /// The person asked. Only then is an agent asked that reads its plan on demand
    /// ([`nexus_workbench::harness::Harness::reads_plan_on_demand`]).
    Check,
}

/// What a read of one agent found.
pub(crate) struct Reading {
    pub(crate) local: LocalAgent,
    /// Its own login first, then each extra account. Empty when it reports no plan.
    pub(crate) plans: Vec<PlanUsage>,
    /// How a newer version gets here. None: there is no way, or this is not the person's own computer.
    pub(crate) update: Option<Update>,
}

/// What this host asks of the agents themselves. [`machine::Machine`] starts them; a test plays them. `sign_in`,
/// `latest` and `install` do not block, and the others do.
pub(super) trait Programs: Send + Sync {
    fn read(&self, server: &Server, agent: SessionAgent, ask: Ask) -> Reading;
    /// The folder of the agent's own login, which an extra account shares what it can of.
    fn own_folder(&self, server: &Server, agent: SessionAgent) -> Option<PathBuf>;
    /// Starts the agent's own login. Its events end with one `Exited`.
    fn sign_in(&self, server: &Arc<Server>, login: Login) -> (Runner, UnboundedReceiver<Event>);
    /// Whether the login that signs in is signed in now. None: the agent did not say.
    fn read_login(&self, server: &Server, login: &Login) -> Option<PlanUsage>;
    /// Signs `account` out. An extra one goes away with its folder.
    fn sign_out(&self, server: &Server, agent: SessionAgent, account: Option<&str>) -> Result<(), String>;
    /// Clears the limits of a login, with one of its resets. `attempt` names the try.
    fn use_reset(
        &self,
        server: &Server,
        agent: SessionAgent,
        account: Option<&str>,
        attempt: &str,
    ) -> Result<ResetOutcome, String>;
    /// The newest version, as the agent's maker lists it. None: nobody said.
    fn latest(&self, server: &Server, agent: SessionAgent, ask: Ask) -> BoxFuture<'static, Option<String>>;
    /// Runs the maker's installer, or the agent's own updater. Dropped, it ends. `said` hears each line of it.
    fn install(
        &self,
        server: &Arc<Server>,
        agent: SessionAgent,
        kind: InstallKind,
        said: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> BoxFuture<'static, Result<(), Failure>>;
    /// The person's settings, when this host may change them.
    fn settings(&self) -> Option<SettingsFile>;
    /// Whether a login that starts here can open the person's browser.
    fn has_browser(&self, server: &Server) -> bool;
}

/// What this host knows of its agents.
#[derive(Clone)]
pub(crate) struct Agents {
    pub(super) programs: Arc<dyn Programs>,
    held: Arc<Mutex<HashMap<SessionAgent, Held>>>,
    moved: watch::Sender<()>,
}

#[derive(Default)]
pub(super) struct Held {
    install: Option<AgentInstall>,
    pub(super) accounts: Vec<AgentAccount>,
    /// The sign-in that runs, or the last one.
    pub(super) sign_in: Option<SignIn>,
    update: Option<Update>,
    /// The newest version that the agent's maker lists.
    latest: Option<String>,
    /// The version that the agent's own updater did not take.
    declined: Option<String>,
    /// The install or update that runs, or the last one.
    run: Option<installs::Run>,
    checked_at: Option<Time>,
    read_at: Option<Instant>,
    reads: bool,
    /// The person asked while a read ran: it began before they did, so another follows.
    again: bool,
}

impl Default for Agents {
    fn default() -> Agents {
        Agents::of(Arc::new(machine::Machine))
    }
}

impl Agents {
    pub(super) fn of(programs: Arc<dyn Programs>) -> Agents {
        Agents {
            programs,
            held: Arc::default(),
            moved: watch::Sender::new(()),
        }
    }

    /// Something that the apps see of the agents changed.
    pub(crate) fn moved(&self) {
        self.moved.send_replace(());
    }

    pub(super) fn held(&self) -> MutexGuard<'_, HashMap<SessionAgent, Held>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reads `agents` whose last read is older than `older`. Answers at once.
    pub(super) fn refresh(
        &self,
        server: &Arc<Server>,
        agents: impl IntoIterator<Item = SessionAgent>,
        ask: Ask,
        older: Duration,
    ) {
        let mut starts = Vec::new();
        {
            let mut all = self.held();
            for agent in agents {
                let held = all.entry(agent).or_default();
                if held.reads {
                    held.again |= ask == Ask::Check;
                } else if held.read_at.is_none_or(|at| at.elapsed() >= older) {
                    held.reads = true;
                    starts.push(agent);
                }
            }
        }
        if starts.is_empty() {
            return;
        }
        self.moved();
        for agent in starts {
            nexus_task::spawn(self.clone().reads(server.clone(), agent, ask));
        }
    }

    async fn reads(self, server: Arc<Server>, agent: SessionAgent, mut ask: Ask) {
        loop {
            let (programs, on) = (self.programs.clone(), server.clone());
            // A read that broke counts as one that found nothing new, so it does not start over at once.
            let reading = nexus_task::spawn_blocking(move || programs.read(&on, agent, ask))
                .await
                .ok();
            if let Some(Reading { plans, .. }) = &reading
                && !plans.is_empty()
            {
                server.api.workbench().checked_plans(plans);
            }
            let looks = server.local.is_some() && reading.as_ref().is_some_and(|reading| reading.update.is_some());
            let again = {
                let mut all = self.held();
                let held = all.entry(agent).or_default();
                if let Some(reading) = reading {
                    held.took(&reading, super::now());
                }
                held.read_at = Some(Instant::now());
                held.reads = held.again;
                std::mem::take(&mut held.again)
            };
            self.moved();
            if looks {
                nexus_task::spawn(self.clone().looks_for_update(server.clone(), agent, ask));
            }
            if !again {
                return;
            }
            ask = Ask::Check;
        }
    }

    /// Every agent that can run here, as an app sees it now.
    fn shown(&self, client: &Client) -> Vec<AgentStatus> {
        let server = &client.server;
        let settings = self.programs.settings().is_some();
        let all = self.held();
        let none = Held::default();
        let installs = installs_offered(server, client.peer);
        let one_installs = all.values().any(Held::installs);
        let shown = |agent: SessionAgent| {
            let held = all.get(&agent).unwrap_or(&none);
            let mut shown = held.shown(server, agent);
            if offered(server, client.peer) {
                shown.can = held.can(server, agent, settings);
            }
            if installs {
                shown.install.update = held.newer(agent);
                shown.install.run = held.run.as_ref().map(|run| run.shown.clone());
                shown.can.extend(held.installs_with(agent).filter(|_| !one_installs));
            }
            if held.installed() && !shown.can.contains(&AgentAbility::SignIn) {
                shown.sign_in_command = agent.coding().map(|coding| coding.entry().sign_in.login.to_owned());
            }
            // The session's own call moves it, so this needs no say over the accounts.
            if held.installed() && moves_sessions(agent) {
                shown.can.push(AgentAbility::MoveSession);
            }
            shown
        };
        here(server).into_iter().map(shown).collect()
    }

    /// Whether a sign-in runs. The service stays up for it: the person can be in the browser, with the app closed.
    pub(crate) fn signs_in(&self) -> bool {
        self.held()
            .values()
            .any(|held| held.sign_in.as_ref().is_some_and(SignIn::runs))
    }
}

/// The agents that sessions here can run on.
fn here(server: &Server) -> Vec<SessionAgent> {
    let host = server.tools_host.as_ref();
    let mut agents = SessionAgent::ALL.to_vec();
    agents.retain(|agent| {
        agent.coding().is_some_and(local_agents::sets_up_here) && host.is_none_or(|host| host.runs(*agent))
    });
    agents
}

impl Held {
    pub(super) fn took(&mut self, reading: &Reading, now: Time) {
        let Reading { local, plans, update } = reading;
        self.update = update.clone();
        self.install = Some(AgentInstall {
            state: match local.installed {
                true => InstallState::Installed,
                false => InstallState::Missing,
            },
            version: local.version.clone(),
            command: None,
            problem: local.problem.clone(),
            update: None,
            run: None,
        });
        let before = std::mem::take(&mut self.accounts);
        self.accounts = accounts_of(reading);
        for account in &mut self.accounts {
            // An agent that could not say what is left (Claude Code during a turn) did not say that nothing is used.
            let silent = plans
                .iter()
                .find(|plan| plan.account.as_deref().unwrap_or_default() == account.id)
                .is_some_and(|plan| plan.unavailable || plan.no_reading == Some(NoReading::Failed));
            let last = before
                .iter()
                .find(|last| last.id == account.id && (account.email.is_none() || last.email == account.email));
            if silent
                && account.limits.is_empty()
                && let Some(last) = last
            {
                account.limits = last.limits.clone();
                account.limits_at = last.limits_at.clone().or_else(|| self.checked_at.clone());
            }
        }
        self.checked_at = Some(now);
    }

    fn shown(&self, server: &Server, agent: SessionAgent) -> AgentStatus {
        let entry = agent.coding().map(|coding| coding.entry());
        let choice = server.api.workbench().account_choice_of(agent);
        let mut accounts = self.accounts.clone();
        // An account that the person adds is there once it is signed in.
        let hidden = self.sign_in.as_ref().and_then(SignIn::adds);
        accounts.retain(|account| Some(account.id.as_str()) != hidden);
        for account in &mut accounts {
            let id = (!account.id.is_empty()).then(|| account.id.clone());
            match &choice {
                Some(choice) => {
                    account.starts = choice.account == id;
                    account.skipped = choice.skip.contains(&id);
                }
                None => account.starts = id.is_none(),
            }
        }
        let mut install = self.install.clone().unwrap_or(AgentInstall {
            state: InstallState::Unknown,
            version: None,
            command: None,
            problem: None,
            update: None,
            run: None,
        });
        if install.state != InstallState::Installed {
            install.command = agent.coding().map(|coding| match &server.local {
                Some(_) => coding.copy_install_command().to_owned(),
                None => coding.entry().install.command.to_owned(),
            });
        }
        AgentStatus {
            agent: agent.as_str().to_owned(),
            name: entry.map_or(agent.as_str(), |entry| entry.identity.name).to_owned(),
            plan: harness(agent)
                .plan_payer()
                .and(entry)
                .map(|entry| entry.identity.plan.to_owned()),
            install,
            checking: self.reads,
            checked_at: self.checked_at.clone(),
            accounts,
            switches_accounts: choice.map(|choice| choice.rotate),
            can: Vec::new(),
            sign_in: self.sign_in.as_ref().map(|sign_in| sign_in.shown.clone()),
            sign_in_command: None,
        }
    }
}

/// The accounts of a read: each plan login, or the one sign-in of an agent that reports no plan.
fn accounts_of(Reading { local, plans, .. }: &Reading) -> Vec<AgentAccount> {
    let own = match local.login {
        Some(local_agents::Login::Plan) => Some(AccountState::SignedIn),
        Some(local_agents::Login::ApiKey) => Some(AccountState::ApiKey),
        Some(local_agents::Login::SignedOut) => Some(AccountState::SignedOut),
        Some(local_agents::Login::Unknown) => Some(AccountState::Unknown),
        None => None,
    };
    if plans.is_empty() {
        let account = own.map(|state| AgentAccount {
            id: String::new(),
            state,
            email: None,
            plan: local.plan.clone(),
            starts: false,
            skipped: false,
            limits: Vec::new(),
            limits_at: None,
            resets: None,
            problem: None,
            ends_at: None,
        });
        return account.into_iter().collect();
    }
    let account = |plan: &PlanUsage| AgentAccount {
        id: plan.account.clone().unwrap_or_default(),
        state: match plan.no_reading {
            _ if plan.signed_in => AccountState::SignedIn,
            Some(NoReading::SignedOut) => AccountState::SignedOut,
            Some(NoReading::ApiKey) => AccountState::ApiKey,
            // The limits did not come. The agent's own check still says who is signed in.
            _ => match &own {
                Some(own) if plan.account.is_none() => own.clone(),
                _ => AccountState::Unknown,
            },
        },
        email: plan.email.clone(),
        plan: plan.plan.as_deref().filter(|name| !name.is_empty()).map(|name| {
            if plan.agent == SessionAgent::Codex {
                format!("ChatGPT {}", tier_name(name))
            } else {
                name.to_owned()
            }
        }),
        starts: false,
        skipped: false,
        limits: plan.limits.iter().map(limit).collect(),
        limits_at: plan.fetched_at.and_then(at),
        resets: plan.resets.as_ref().map(|resets| PlanResets {
            available: resets.available,
            expires_at: resets.expires_at.and_then(at),
        }),
        problem: plan.error.clone(),
        ends_at: None,
    };
    plans.iter().map(account).collect()
}

fn limit(limit: &nexus_workbench::plans::Limit) -> PlanLimit {
    let used = limit.used_percent.clamp(0.0, 100.0);
    PlanLimit {
        label: limit.label.clone(),
        models: limit.models.clone(),
        // 100 says that nothing is left, so no lesser share rounds up to it.
        used_percent: if used < 100.0 { used.round().min(99.0) } else { used } as u8,
        resets_at: limit.resets_at.and_then(at),
    }
}

fn at(ms: i64) -> Option<Time> {
    let at = chrono::DateTime::from_timestamp_millis(ms)?;
    Some(Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
}

pub(super) fn named(server: &Server, name: &str) -> Answer<SessionAgent> {
    let agent = here(server).into_iter().find(|agent| agent.as_str() == name);
    agent.ok_or_else(|| {
        ErrorObject::new("invalid_request", format!("This Nexus host has no agent {name}.")).with_param("agent")
    })
}

/// This host has the agents of its own computer only.
pub(super) fn no_machine(machine: Option<&String>) -> Answer<()> {
    match machine {
        Some(_) => Err(
            ErrorObject::new("invalid_request", "A Nexus host has only its own computer's agents.")
                .with_param("machine"),
        ),
        None => Ok(()),
    }
}

impl Client {
    pub(super) fn check_agents(&self, call: Call) -> Answer {
        let CheckAgentsArgs { machine, agent } = args::<ops::CheckAgents>(call.args)?;
        no_machine(machine.as_ref())?;
        let agents = match &agent {
            Some(name) => vec![named(&self.server, name)?],
            None => here(&self.server),
        };
        let known = &self.server.hub.agents;
        known.refresh(&self.server, agents, Ask::Check, Duration::ZERO);
        ok::<ops::CheckAgents>(&Empty {})
    }
}

pub(super) async fn watch(client: &Client, call: Call, pushes: &Pushes) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let opened = || {
        client.reachable()?;
        let WatchAgentsArgs { machine } = args::<ops::WatchAgents>(given)?;
        no_machine(machine.as_ref())
    };
    if let Err(error) = opened() {
        return pushes.answer(id, Err(error)).await;
    }
    let answer = ok::<ops::WatchAgents>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let server = &client.server;
    let known = server.hub.agents.clone();
    let mut moves = known.moved.subscribe();
    known.refresh(server, here(server), Ask::Watch, FRESH);
    let mut sent: Option<Vec<AgentStatus>> = None;
    loop {
        // An app gets the answer to its call before what the call did.
        let _ = tokio::time::timeout(HOLD, client.running.answered_on_agents()).await;
        moves.mark_unchanged();
        if let Err(error) = client.reachable() {
            return Err(pushes.end(error).await);
        }
        let agents = known.shown(client);
        if sent.as_ref() != Some(&agents) {
            pushes
                .send("agentsChanged", &AgentsChanged { agents: agents.clone() })
                .await?;
            sent = Some(agents);
        }
        tokio::select! {
            _ = moves.changed() => {}
            () = tokio::time::sleep(EVERY) => known.refresh(server, here(server), Ask::Watch, EVERY),
        }
    }
}
