//! Reads what the start resolver needs from this machine, the project and Gateway, for `wb_start_resolve`.

use std::path::Path;
use std::time::Duration;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::rows::{Place, PlaceKind};
use nexus_protocol::start::{ResolveSessionStartAnswer, StartIntent, StartSource};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::DEFAULT;
use super::{AgentFacts, PlanAccount, ProjectFacts, SavedProvider, StartFacts, resolve, starting_agent};
use crate::Result;
use crate::agent_models::Model;
use crate::api::{AgentInfo, Api};
use crate::event::{Effort, SessionAgent, Via};
use crate::provider::InstanceId;
use crate::session_scope::SessionScope;

/// How long a preview waits for one answer of Gateway's. Without it, the start resolves as if Gateway gave none.
const PREVIEW_WAIT: Duration = Duration::from_secs(5);
/// The same for a session that starts: the person waits for it.
const START_WAIT: Duration = Duration::from_secs(2);

/// What a start asks Gateway and the agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ask {
    /// Who may pay: the organization's rule for plans.
    plans: bool,
    /// The routes Gateway keeps for the person.
    access: bool,
    /// The organization's models.
    models: bool,
    /// Only this agent. None: each agent, to choose from.
    agent: Option<SessionAgent>,
    /// Also the models of the agent that starts. That can take many seconds, so no other agent is asked for its own.
    own_models: bool,
    wait: Duration,
}

impl Ask {
    /// For a preview: its choices need it all.
    pub const ALL: Ask = Ask {
        plans: true,
        access: true,
        models: true,
        agent: None,
        own_models: true,
        wait: PREVIEW_WAIT,
    };

    /// For a session that starts: only what decides a value the intent leaves open, or could refuse one it asks for.
    /// So a start that names its values waits for no answer that changes nothing.
    pub fn to_start(intent: &StartIntent) -> Ask {
        let agent = intent.agent.as_deref().and_then(SessionAgent::parse);
        // The other agents bring their own models.
        let gateways = agent.is_none_or(|agent| matches!(agent.as_str(), "nexus" | "opencode"));
        let names_none = [&intent.model, &intent.effort]
            .into_iter()
            .all(|asked| asked.as_deref() == Some(DEFAULT));
        Ask {
            plans: intent.provider.as_deref() != Some(InstanceId::nexus().as_str()),
            access: intent.provider.is_none() && intent.plan_account.is_none(),
            models: gateways && !names_none,
            agent,
            own_models: false,
            wait: START_WAIT,
        }
    }

    #[cfg(test)]
    pub fn asks(self) -> bool {
        self.plans || self.access || self.models
    }
}

/// `wb_start_resolve`'s arguments.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ResolveArgs {
    pub intent: StartIntent,
    #[serde(default)]
    pub person: PersonPicks,
}

/// What the app keeps of the person's own, until the engine keeps it itself.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PersonPicks {
    /// What they picked last, in the shape of the desktop's `newSession` settings.
    #[serde(default)]
    pub picks: Value,
    /// The place they keep for this project's new sessions.
    #[serde(default, rename = "where")]
    pub place: Option<Place>,
    /// False: the app knows that they can start no cloud machine now.
    #[serde(default)]
    pub cloud: Option<bool>,
}

/// `wb_start_resolve`'s answer. This socket's errors are text only, so a refused start is an answer that names the
/// field at fault.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum ResolveAnswer {
    Resolved(Box<ResolveSessionStartAnswer>),
    Refused { refused: ErrorObject },
}

impl Api {
    pub(crate) async fn start_resolve(&self, args: ResolveArgs) -> Result<ResolveAnswer> {
        let facts = self.start_facts(&args.intent, args.person, Ask::ALL).await?;
        Ok(match resolve(&args.intent, &facts) {
            Ok(answer) => ResolveAnswer::Resolved(Box::new(answer)),
            Err(refused) => ResolveAnswer::Refused { refused },
        })
    }

    pub(super) async fn start_facts(&self, intent: &StartIntent, person: PersonPicks, ask: Ask) -> Result<StartFacts> {
        let wb = self.workbench().clone();
        let scope = wb.config().scope;
        let (id, named) = (intent.project.clone(), intent.plan_account.clone());
        // Its git commands take as long as the look at the agent, so the two run side by side.
        let project = async {
            let read = nexus_task::spawn_blocking(move || {
                let project = id.map(|id| project_facts(&wb, &id, &scope)).transpose()?;
                let accounts = plan_accounts(&wb, named.as_deref());
                Ok::<_, String>((project.unwrap_or_default(), saved_providers(&wb, &scope), accounts))
            });
            read.await.map_err(|error| error.to_string())?
        };
        let host = &self.workbench().inner.host;
        let client = host.bots_gateway();
        let fetch = |wanted: bool, path: &'static str| {
            let client = client.clone().filter(|_| wanted);
            async move { tokio::time::timeout(ask.wait, client?.get(path)).await.ok()?.ok() }
        };
        let plans = async {
            if !ask.plans {
                return Some(false);
            }
            let check = self.machine().subscriptions_check();
            tokio::time::timeout(ask.wait, check).await.ok()?.ok()
        };
        let agents = async {
            match ask.agent {
                Some(agent) => self.agent_known(agent).await.map(|known| vec![agent_facts(known)]),
                None => Ok(self.agents_installed().await.into_iter().map(looked_at).collect()),
            }
        };
        let (project, agents, plans, access, catalog) = tokio::join!(
            project,
            agents,
            plans,
            fetch(ask.access, "/v1/agents/access"),
            fetch(ask.models, "/v1/models?status=all"),
        );
        let (project, providers, accounts) = project?;
        let mut facts = StartFacts {
            agents: agents?,
            gateway_models: catalog.as_ref().map(gateway_models).unwrap_or_default(),
            plans_allowed: plans.unwrap_or(false),
            plans_unheard: plans.is_none(),
            access: access.filter(|answer| answer.get("agents").is_some()),
            accounts,
            signed_in: Vec::new(),
            signed_out: SessionScope::decode(&self.workbench().config().scope).is_local(),
            providers,
            on_cloud_machine: host.on_cloud_machine(),
            cloud: self.workbench().offers_cloud() && person.cloud != Some(false),
            project,
            picks: person.picks,
            kept_place: person.place,
        };
        if ask.own_models {
            self.read_own_models(intent, &mut facts).await;
        }
        facts.signed_in = self.own_plans(intent, &facts).await;
        Ok(facts)
    }

    /// Reads the models of the agent that `intent` starts. An agent can turn out not to run, and then another one
    /// starts: that one is read too.
    async fn read_own_models(&self, intent: &StartIntent, facts: &mut StartFacts) {
        let mut read = Vec::new();
        while let Some(agent) = starting_agent(intent, facts).filter(|agent| !read.contains(agent)) {
            read.push(agent);
            let Some(info) = self.agent_with_models(agent).await else {
                break;
            };
            let known = facts.agents.iter_mut().find(|known| known.agent == agent);
            let Some(known) = known else { break };
            *known = agent_facts(info);
        }
        self.warm_agent_models();
    }

    /// The agents with a plan here, of those whose payer hangs on it: the ones that sign in on a cloud machine
    /// themselves, or the one that starts here while nobody picked who pays. It runs their sign-in checks, so any other
    /// start skips it.
    async fn own_plans(&self, intent: &StartIntent, facts: &StartFacts) -> Vec<SessionAgent> {
        let to_cloud = match &intent.place {
            Some(place) => place.kind == PlaceKind::Cloud,
            None => facts.project.in_gateway,
        };
        let agents: Vec<_> = if !to_cloud {
            starting_agent(intent, facts)
                .filter(|agent| facts.installed(*agent) && asks_for_plan(intent, facts, *agent))
                .into_iter()
                .collect()
        } else if facts.cloud && facts.plans_allowed {
            SessionAgent::ALL
                .into_iter()
                .filter(|agent| crate::cloud_agent::cloud_agent(*agent).device_sign_in() && facts.installed(*agent))
                .collect()
        } else {
            Vec::new()
        };
        if agents.is_empty() {
            return Vec::new();
        }
        let profiles = self.workbench().available_choice_profiles(&agents);
        let read = self
            .workbench()
            .inner
            .host
            .computer_choices_by_account(agents, profiles);
        let logins = read.await.map(|choices| choices.logins).unwrap_or_default();
        use nexus_client::local_agents::Login;
        // An agent that does not say starts on the plan here: its launch then asks to sign in, and nobody pays.
        let on_plan = |login| login == Login::Plan || (!to_cloud && login == Login::Unknown);
        logins
            .into_iter()
            .filter_map(|(agent, login)| on_plan(login).then_some(agent))
            .collect()
    }
}

/// Whether a start of `agent` on this computer would be paid for only because nobody said who pays.
fn asks_for_plan(intent: &StartIntent, facts: &StartFacts, agent: SessionAgent) -> bool {
    intent.provider.is_none()
        && !facts.signed_out
        && (facts.plans_allowed || facts.plans_unheard)
        && agent.coding().is_some()
        && facts.pick(&["via", agent.as_str()]).is_none()
        && super::rules::gateways_route(facts.access.as_ref(), agent) == (Via::Nexus, StartSource::Default)
}

/// The accounts of each agent. `named` is one that a list can leave out: an account that a cloud machine got for one
/// session.
fn plan_accounts(wb: &crate::Workbench, named: Option<&str>) -> Vec<PlanAccount> {
    let agents = SessionAgent::ALL.into_iter().filter(|agent| agent.coding().is_some());
    let of = |agent| {
        let (mut accounts, starts) = (wb.accounts(agent), wb.starting_account(agent));
        if let Some(named) = named.filter(|id| !accounts.iter().any(|known| known == id))
            && wb.account_dir(agent, named).is_ok()
        {
            accounts.push(named.to_owned());
        }
        let extra = accounts.into_iter().map(Some);
        let each = std::iter::once(None).chain(extra).map(move |account| PlanAccount {
            agent,
            signed_out: !wb.may_start_on(agent, &account),
            starts: account == starts,
            id: account.unwrap_or_default(),
        });
        each.collect::<Vec<_>>()
    };
    agents.flat_map(of).collect()
}

/// None can run while someone is signed in, or when this computer has them off.
fn saved_providers(wb: &crate::Workbench, scope: &str) -> Vec<SavedProvider> {
    let host = &wb.inner.host;
    if !SessionScope::decode(scope).is_local() || !host.local_providers_opt_in().enabled() {
        return Vec::new();
    }
    match host.saved_providers() {
        Ok(settings) => SavedProvider::list(&settings),
        Err(error) => {
            eprintln!("nexus-workbench: saved providers: {error}");
            Vec::new()
        }
    }
}

fn project_facts(wb: &crate::Workbench, id: &str, scope: &str) -> Result<ProjectFacts> {
    let project = wb.project(id)?;
    let path = Path::new(&project.path);
    let git = crate::git::project_branch(path).is_some();
    // Its own statement: inside the struct below, the store would stay locked while `project_defaults` waits for it.
    let in_gateway = wb.store().in_gateway_project(id, scope)?;
    Ok(ProjectFacts {
        git,
        bases: if git {
            crate::git::worktree_bases(path)?
        } else {
            Vec::new()
        },
        remotes: crate::git::remotes(path),
        in_gateway,
        defaults: wb.project_defaults(id)?,
    })
}

/// An agent that was not asked for anything yet.
fn looked_at((agent, installed): (SessionAgent, bool)) -> AgentFacts {
    AgentFacts {
        agent,
        installed,
        models: Vec::new(),
        complete: false,
    }
}

fn agent_facts(info: AgentInfo) -> AgentFacts {
    let complete = info
        .agent
        .coding()
        .is_some_and(|coding| nexus_local_agents::agents::local(coding).models_are_complete(info.version.as_deref()));
    AgentFacts {
        agent: info.agent,
        installed: info.path.is_some(),
        models: info.models.unwrap_or_default(),
        complete,
    }
}

/// The chat models the organization can use now, as the desktop's catalog reads them.
fn gateway_models(catalog: &Value) -> Vec<Model> {
    let models = catalog["data"].as_array().into_iter().flatten();
    models
        .filter(|model| {
            let mut surfaces = model["surfaces"].as_array().into_iter().flatten();
            surfaces.any(|surface| surface == "chat") && model["status"] == "supported" && model["allowed"] != false
        })
        .filter_map(|model| {
            let id = model["id"]
                .as_str()
                .filter(|id| !id.is_empty() && *id != "nexus/auto")?;
            let efforts = model.pointer("/reasoning/efforts").and_then(Value::as_array);
            let efforts = efforts.into_iter().flatten();
            Some(Model {
                id: id.into(),
                name: model["name"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(id)
                    .into(),
                efforts: efforts.filter_map(|level| Effort::parse(level.as_str()?)).collect(),
                synthetic_default: false,
                resolved_id: None,
                fast: false,
            })
        })
        .collect()
}
