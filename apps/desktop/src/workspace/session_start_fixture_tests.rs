//! How a new session starts, by the shared cases in `crates/nexus-workbench/contract/session-start.json`. The engine's
//! start resolver runs the same cases, so the form and the engine cannot drift apart.
use std::sync::Arc;

use gpui_kit::{Entity, TestAppContext};
use nexus_workbench::agent_models::Model;
use nexus_workbench::api::AgentInfo;
use nexus_workbench::event::{Effort, PermissionMode, SessionAgent, Via};
use nexus_workbench::plans::PlanUsage;
use nexus_workbench::project_defaults::ProjectDefaults;
use nexus_workbench::provider::InstanceId;
use nexus_workbench::pull_link::{pull_number, repo_of_remote};
use nexus_workbench::start_resolver::rules::usual_base;
use serde_json::{Value, json};

use super::{CodeForm, LaunchRow, LocalProviderChoice};
use crate::code::CodeProject;
use crate::code_run::{AgentAccess, NewSession};
use crate::model::ModelChoice;
use crate::models::projects_mode::ProjectsMode;
use crate::project_groups::{Groups, RunAt};
use crate::workspace::cloud_default::{Follow, InProject};
use crate::workspace::machine_source::MachineSource;
use crate::workspace::{Auth, View, Workspace};

const PROJECT: &str = "web";
const GATEWAY_PROJECT: &str = "prj_web";
const CLOUD_MACHINE: &str = "cm_1";

fn read<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_else(|error| panic!("{value}: {error}"))
}

fn agent_of(value: &Value) -> SessionAgent {
    value.as_str().and_then(SessionAgent::parse).expect("a known agent")
}

fn infos(facts: &Value) -> Vec<AgentInfo> {
    let agents = facts["agents"].as_array().expect("agents");
    agents
        .iter()
        .filter_map(|entry| {
            let models: Vec<Model> = read(&entry["models"]);
            Some(AgentInfo {
                agent: SessionAgent::parse(entry["agent"].as_str()?)?,
                path: (entry["installed"] == true).then(|| "/fixture/agent".into()),
                version: None,
                models: (!models.is_empty()).then_some(models),
                problem: None,
            })
        })
        .collect()
}

fn plan(agent: SessionAgent) -> PlanUsage {
    PlanUsage {
        signed_in: true,
        ..PlanUsage::signed_out(agent, None)
    }
}

/// The form as New session opens it for a case: this computer's facts, then the last picks and the project's defaults.
fn open_form(workspace: &mut Workspace, case: &Value, facts: &Value) {
    let project = &facts["project"];
    let remotes: Vec<String> = read(&project["remotes"]);
    let on_cloud_machine = facts["onCloudMachine"] == true;
    workspace.view = View::NewCode;
    workspace.auth = Auth::SignedIn;
    workspace.code_agents = infos(facts);
    workspace.models = read::<Vec<Model>>(&facts["gatewayModels"])
        .into_iter()
        .map(|model| ModelChoice {
            id: model.id,
            name: model.name,
            maker: String::new(),
            hint: None,
            usable: true,
            off: false,
            output_usd: None,
        })
        .collect();
    let signed_in: Vec<Value> = read(&facts["signedIn"]);
    let plans = signed_in.iter().map(|agent| plan(agent_of(agent))).collect();
    workspace.plan_probe.set_reading(Some(Ok(plans)));
    if on_cloud_machine {
        let ready = crate::cloud::CloudState::Ready;
        workspace.set_cloud_machines(vec![crate::code::cloud_children::tests::machine(
            CLOUD_MACHINE,
            "cs_1",
            ready,
        )]);
    }
    workspace.projects = vec![CodeProject {
        id: PROJECT.into(),
        name: PROJECT.into(),
        branch: (project["git"] == true).then(|| "main".into()),
        pinned: false,
        remotes,
        sessions: Vec::new(),
        machine: on_cloud_machine.then(|| CLOUD_MACHINE.into()),
        added_at: 1,
        empty_workspace: false,
    }];

    let mut form = CodeForm {
        project: Some(PROJECT.into()),
        local_subscription: facts["signedOut"] == true,
        remembered: case["picks"].clone(),
        auto_any: case["picks"]["autoAny"] == true,
        access: Some(AgentAccess {
            subscriptions: facts["plansAllowed"] == true,
            answer: Some(facts["access"].clone()).filter(|answer| !answer.is_null()),
        }),
        ..CodeForm::default()
    };
    form.base.project = Some(PROJECT.into());
    form.base.bases = Some(Ok(read(&project["bases"])));
    form.apply_defaults(match &case["defaults"] {
        Value::Null => ProjectDefaults::default(),
        defaults => read(defaults),
    });
    workspace.code_form = form;
    let installed = |agent| {
        let info = workspace.code_agents.iter().find(|info| info.agent == agent)?;
        Some(info.path.is_some())
    };
    workspace.code_form.take_installed_default(installed);
    follow_the_projects_place(workspace, case, facts);
}

/// New session runs where its Gateway project's default says, until the person picks another place.
fn follow_the_projects_place(workspace: &mut Workspace, case: &Value, facts: &Value) {
    let remote = facts["project"]["remotes"][0].as_str();
    // New session opens on this computer, whatever the last one ran on.
    workspace.cloud_ui.on = false;
    if facts["cloud"] == false {
        let refused = super::runs_on_cloud_tests::cloud_account(Some("not_enabled"));
        workspace.cloud_ui.account = Some(Ok(refused));
    }
    let in_gateway = facts["project"]["inGateway"] == true;
    workspace.cloud_ui.enter_project(in_gateway.then(|| InProject {
        id: GATEWAY_PROJECT.into(),
        name: PROJECT.into(),
        repo: remote.and_then(|remote| crate::workspace::cloud_default::cloud_repo(remote.strip_prefix("https://")?)),
        keys: Vec::new(),
    }));
    let mut groups = Groups::default();
    if case["keptPlace"]["kind"] == "local" {
        groups.set_run_at(GATEWAY_PROJECT, RunAt::Here);
    }
    let follow = workspace.cloud_ui.default_move(&ProjectsMode::default(), &groups, None);
    workspace.cloud_ui.on = matches!(follow, Some((_, Follow::Cloud)));
}

/// What the person picks on the open form.
fn pick(workspace: &mut Workspace, intent: &Value, facts: &Value) {
    if intent["where"]["kind"] == "cloud" {
        workspace.cloud_ui.on = true;
    }
    if !intent["agent"].is_null() {
        workspace.code_form.pick_builtin_agent(agent_of(&intent["agent"]));
    }
    match intent["provider"].as_str() {
        None => {}
        Some("nexus") => workspace.code_form.set_via(Some(Via::Nexus)),
        Some(own) if own.starts_with("subscription:") => workspace.code_form.set_via(Some(Via::Subscription)),
        Some(saved) => {
            let choices = facts["providers"].as_array().expect("providers");
            let choices = choices.iter().map(|provider| LocalProviderChoice {
                id: InstanceId::new(read(&provider["id"])),
                name: read(&provider["name"]),
                agents: read::<Vec<Value>>(&provider["agents"]).iter().map(agent_of).collect(),
                server_models: read(&provider["models"]),
            });
            workspace.code_form.update_provider_choices(choices.collect());
            workspace.code_form.pick_local_provider(InstanceId::new(saved.into()));
        }
    }
    if let Some(model) = intent["model"].as_str() {
        let row = LaunchRow {
            agent: workspace.code_form.agent,
            model: Some(model.into()),
        };
        assert!(workspace.select_launch_row(row), "the menu lists {model}");
    }
    let form = &mut workspace.code_form;
    if let Some(effort) = intent["effort"].as_str() {
        form.effort = Effort::parse(effort);
    }
    if let Some(mode) = intent["mode"].as_str() {
        form.mode = PermissionMode::parse(mode).expect("a known mode");
    }
    if let Some(worktree) = intent["worktree"].as_bool() {
        form.worktree = worktree;
    }
    form.base.picked = intent["base"].as_str().map(String::from);
    if let Some(review) = intent["review"].as_str() {
        let repo = facts["project"]["remotes"][0].as_str().and_then(repo_of_remote);
        form.review.on = true;
        form.review.number = pull_number(review, repo.as_deref());
    }
}

/// The session the form starts, in the fixture's words.
fn starts(workspace: &Workspace, facts: &Value) -> Value {
    let on_cloud = workspace.cloud_ui.on;
    let mut new: NewSession = if on_cloud {
        workspace.new_cloud_session(String::new(), Default::default())
    } else {
        workspace.new_session(PROJECT.into(), String::new(), Default::default())
    };
    // The runner settles these two as it sends the start (`CodeRunner::create_with_profile`): a saved provider works
    // in the project's folder, and a worktree with no base picked takes the usual one.
    new.worktree &= new.provider.is_none();
    if new.worktree && new.review.is_none() && new.base.is_none() {
        new.base = usual_base(&read::<Vec<String>>(&facts["project"]["bases"])).cloned();
    }
    let provider = match (&new.provider, new.via) {
        (Some(saved), _) => saved.clone(),
        (None, Via::Nexus) => InstanceId::nexus(),
        (None, Via::Subscription) => InstanceId::subscription_own(new.agent.coding().expect("a plan has an agent")),
    };
    json!({
        "where": if on_cloud || facts["onCloudMachine"] == true { "cloud" } else { "local" },
        "agent": new.agent.as_str(),
        "model": new.model,
        "effort": new.effort.map(Effort::as_str),
        "mode": new.permission_mode,
        "provider": provider.as_str(),
        "worktree": new.worktree,
        "base": new.base,
        "review": new.review,
    })
}

fn window(cx: &mut TestAppContext) -> Entity<Workspace> {
    cx.update(gpui_kit::init);
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, _) = cx.add_window_view(|window, cx| {
        let source = MachineSource::isolated();
        let mut workspace =
            Workspace::with_machine_source(Arc::new(gateway), events, arrivals, false, source, window, cx);
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace._subscriptions.clear();
        workspace
    });
    workspace
}

#[gpui_kit::test]
fn the_form_starts_each_shared_case(cx: &mut TestAppContext) {
    let shared = include_str!("../../../../crates/nexus-workbench/contract/session-start.json");
    let shared: Value = serde_json::from_str(shared).expect("the shared cases");
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let workspace = window(cx);
    let mut wrong = Vec::new();
    for case in shared["cases"].as_array().expect("cases") {
        // A build has no Grok without its feature, and no OpenCode on Windows.
        let needs = case["feature"].as_str().map(SessionAgent::parse);
        if needs.is_some_and(|agent| !agent.is_some_and(SessionAgent::supported_on_current_platform)) {
            continue;
        }
        let mut facts = shared["facts"].clone();
        for (name, fact) in case["facts"].as_object().into_iter().flatten() {
            facts[name] = fact.clone();
        }
        let started = workspace.update(cx, |workspace, _| {
            open_form(workspace, case, &facts);
            pick(workspace, &case["intent"], &facts);
            let started = starts(workspace, &facts);
            // The next case has its own place and account.
            workspace.cloud_ui.account = None;
            workspace.set_cloud_machines(Vec::new());
            started
        });
        if started != case["starts"] {
            wrong.push(format!(
                "{}\n  form: {started}\n  case: {}",
                case["name"], case["starts"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
