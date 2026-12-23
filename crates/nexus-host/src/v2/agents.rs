//! The coding agents of this computer (docs/protocol, "Agents"): what is installed, who is signed in and what is left
//! of each plan. The agents tell it themselves ([`nexus_workbench::usage`]), so a read starts each one and takes
//! seconds. One read serves every app, and what it found stays for the next one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::StreamExt;
use nexus_client::local_agents::{self, LocalAgent, Login};
use nexus_protocol::agents::{
    AccountState, AgentAccount, AgentInstall, AgentStatus, AgentsChanged, CheckAgentsArgs, InstallState, PlanLimit,
    PlanResets, WatchAgentsArgs,
};
use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use nexus_protocol::wire::Time;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::harness::harness;
use nexus_workbench::plans::{NoReading, PlanUsage, tier_name};
use nexus_workbench::process::Shell;
use nexus_workbench::{accounts, usage};
use tokio::sync::watch;
use tokio::time::Instant;

use super::calls::{Answer, Client, args, ok};
use super::watch::{Over, Pushes};
use crate::server::Server;

/// An app that begins to watch gets a new read when the last one is older.
const FRESH: Duration = Duration::from_secs(60);
/// How often the agents are read while an app watches.
const EVERY: Duration = Duration::from_secs(5 * 60);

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
}

/// Reads one agent, off the async threads.
type Read = Arc<dyn Fn(&Server, SessionAgent, Ask) -> Reading + Send + Sync>;

/// What this host knows of its agents.
#[derive(Clone)]
pub(crate) struct Agents {
    read: Read,
    held: Arc<Mutex<HashMap<SessionAgent, Held>>>,
    moved: watch::Sender<()>,
}

#[derive(Default)]
struct Held {
    install: Option<AgentInstall>,
    accounts: Vec<AgentAccount>,
    checked_at: Option<Time>,
    read_at: Option<Instant>,
    reads: bool,
    /// The person asked while a read ran: it began before they did, so another follows.
    again: bool,
}

impl Default for Agents {
    fn default() -> Agents {
        Agents::read_by(Arc::new(read))
    }
}

impl Agents {
    pub(crate) fn read_by(read: Read) -> Agents {
        Agents {
            read,
            held: Arc::default(),
            moved: watch::Sender::new(()),
        }
    }

    /// Something that the apps see of the agents changed.
    pub(crate) fn moved(&self) {
        self.moved.send_replace(());
    }

    fn held(&self) -> MutexGuard<'_, HashMap<SessionAgent, Held>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reads `agents` whose last read is older than `older`. Answers at once.
    fn refresh(&self, server: &Arc<Server>, agents: impl IntoIterator<Item = SessionAgent>, ask: Ask, older: Duration) {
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
            let (read, on) = (self.read.clone(), server.clone());
            // A read that broke counts as one that found nothing new, so it does not start over at once.
            let reading = nexus_task::spawn_blocking(move || read(&on, agent, ask)).await.ok();
            if let Some(Reading { plans, .. }) = &reading
                && !plans.is_empty()
            {
                server.api.workbench().checked_plans(plans);
            }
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
            if !again {
                return;
            }
            ask = Ask::Check;
        }
    }

    /// Every agent that can run here, as an app sees it now.
    fn shown(&self, server: &Server) -> Vec<AgentStatus> {
        let all = self.held();
        let none = Held::default();
        let agents = here(server).into_iter();
        agents
            .map(|agent| all.get(&agent).unwrap_or(&none).shown(server, agent))
            .collect()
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
    fn took(&mut self, reading: &Reading, now: Time) {
        let Reading { local, plans } = reading;
        self.install = Some(AgentInstall {
            state: match local.installed {
                true => InstallState::Installed,
                false => InstallState::Missing,
            },
            version: local.version.clone(),
            command: None,
            problem: local.problem.clone(),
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
        });
        if install.state != InstallState::Installed {
            install.command = entry.map(|entry| entry.install.command.to_owned());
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
            sign_in: None,
        }
    }
}

/// The accounts of a read: each plan login, or the one sign-in of an agent that reports no plan.
fn accounts_of(Reading { local, plans }: &Reading) -> Vec<AgentAccount> {
    let own = match local.login {
        Some(Login::Plan) => Some(AccountState::SignedIn),
        Some(Login::ApiKey) => Some(AccountState::ApiKey),
        Some(Login::SignedOut) => Some(AccountState::SignedOut),
        Some(Login::Unknown) => Some(AccountState::Unknown),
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

/// Asks the agent itself. It gets no prompt, so no model runs.
fn read(server: &Server, agent: SessionAgent, ask: Ask) -> Reading {
    let shell = server
        .tools_host
        .as_ref()
        .map_or(Shell::Login, |host| host.shell().clone());
    let program = crate::gateway::find(agent, &shell);
    let env = crate::gateway::agent_env(&shell);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    // The app's own service lists the logins that the person made outside Nexus, as the app does.
    let own_computer = server.local.is_some();
    let root = server.api.workbench().accounts_root().ok();
    let coding = agent.coding().expect("only coding agents are read");
    let (local, plans) = std::thread::scope(|threads| {
        let plans = threads.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()?;
            let reads = usage::prepare(
                [agent].into_iter().filter(|agent| harness(*agent).reads_plan_usage()),
                |_| program.clone(),
                |root, agent| {
                    if own_computer {
                        adopt(root, agent, &env);
                    }
                },
                |agent| crate::gateway::plan_env(agent, &shell),
                root.as_deref(),
                ask == Ask::Check,
            );
            let (_, reads) = reads.into_parts();
            let mut plans: Vec<(usize, PlanUsage)> = runtime.block_on(reads.collect());
            plans.sort_by_key(|(index, _)| *index);
            Some(plans.into_iter().map(|(_, plan)| plan).collect::<Vec<_>>())
        });
        let local = local_agents::local_with(coding, program.as_deref(), &env, &cwd);
        (local, plans.join().ok().flatten().unwrap_or_default())
    });
    Reading { local, plans }
}

/// Links the agent's logins that the person made outside Nexus (`~/.claude-work` beside `~/.claude`). One that they
/// removed stays removed.
fn adopt(root: &Path, agent: SessionAgent, env: &HashMap<String, String>) {
    let Some(home) = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from) else {
        return;
    };
    let Some(own) = accounts::profile_dir(agent, &home, &|name| env.get(name).cloned()) else {
        return;
    };
    for profile in accounts::discover(agent, &home, &own, &[]) {
        if let Err(error) = accounts::adopt(root, agent, &profile) {
            eprintln!("nexus-host: could not list {}: {error}", profile.display());
        }
    }
}

/// This host has the agents of its own computer only.
fn no_machine(machine: Option<&String>) -> Answer<()> {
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
        let mut agents = here(&self.server);
        if let Some(name) = &agent {
            agents.retain(|agent| agent.as_str() == name);
            if agents.is_empty() {
                let error = ErrorObject::new("invalid_request", format!("This Nexus host has no agent {name}."));
                return Err(error.with_param("agent"));
            }
        }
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
        moves.mark_unchanged();
        if let Err(error) = client.reachable() {
            return Err(pushes.end(error).await);
        }
        let agents = known.shown(server);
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
