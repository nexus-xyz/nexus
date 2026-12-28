use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::api::{AgentInfo, Machine};
use crate::session_sync::{Identity, test_backend::SignedIn};
use crate::store::{Store, ThreadRecord};
use crate::{
    Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench, agent_switch::AgentSwitch, event::Usage,
};

struct Computer {
    backend: Arc<SignedIn>,
    agent: SessionAgent,
    route: RouteChoices,
}

impl Host for Computer {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        panic!("reading settings does not launch an agent")
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("reading settings does not end an agent")
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}

    fn session_sync(&self) -> Option<Arc<dyn Backend>> {
        Some(self.backend.clone())
    }

    fn computer_choices_by_account(
        &self,
        agents: Vec<SessionAgent>,
        _: AccountProfiles,
    ) -> BoxFuture<'static, Result<NativeChoices>> {
        assert_eq!(agents, [self.agent]);
        let agent = self.agent;
        let route = self.route.clone();
        Box::pin(async move {
            Ok(NativeChoices {
                agents: vec![AgentChoices {
                    agent,
                    name: crate::driver::label(agent).into(),
                    routes: vec![route],
                }],
                logins: vec![(agent, nexus_client::local_agents::Login::Plan)],
                installed: agents,
            })
        })
    }
}

impl Machine for Computer {
    fn tool_path(&self) -> String {
        unreachable!()
    }

    fn home(&self) -> Result<PathBuf> {
        unreachable!()
    }

    fn agent(&self, _: SessionAgent) -> AgentInfo {
        unreachable!()
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        unreachable!()
    }
}

async fn existing_session_settings(switch_to: Option<SessionAgent>) -> SessionSettings {
    let root = tempfile::tempdir().expect("test directory");
    let identity = Identity {
        scope: "scope".into(),
        user: "person".into(),
    };
    let backend = Arc::new(SignedIn(identity.clone()));
    let via = if switch_to.is_some() {
        Via::Subscription
    } else {
        Via::Nexus
    };
    let payer = if switch_to.is_some() {
        BillingPayer::Plan
    } else {
        BillingPayer::Gateway
    };
    let computer = Arc::new(Computer {
        backend: backend.clone(),
        agent: switch_to.unwrap_or(SessionAgent::Codex),
        route: RouteChoices {
            via,
            payer,
            label: "Payer".into(),
            detail: None,
            state: Availability::Usable,
            models: vec![ModelChoice {
                id: "model".into(),
                name: "Model".into(),
                efforts: vec![],
            }],
            default_model: Some("model".into()),
        },
    });
    let wb = Workbench::new(
        Store::open(&root.path().join("workbench.sqlite3")).expect("store"),
        computer.clone(),
        Config {
            scope: identity.scope.clone(),
            ..Config::default()
        },
    )
    .expect("workbench");
    let project = wb.store().add_project(root.path(), 1).expect("project");
    let summary = serde_json::from_value(json!({
        "id": "local", "projectId": project.id, "title": "Run it", "agent": "codex", "model": "model",
        "permissionMode": "default", "via": "nexus", "status": "running", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("session summary");
    let record = ThreadRecord {
        summary,
        native_id: "native".into(),
        native_started: true,
        scope: identity.scope.clone().into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    wb.store().insert_thread(&record).expect("store the session");
    wb.store().sync_register("local", &identity).expect("bind the session");
    let synced = wb.store().sync_target("local").expect("sync target").expect("bound");
    if let Some(agent) = switch_to {
        wb.switch_agent(
            "local",
            AgentSwitch {
                expected_agent: SessionAgent::Codex,
                agent,
                model: Some("model".into()),
                effort: None,
                via,
                account: None,
                fast: false,
            },
        )
        .await
        .expect("switch the session's agent");
    }
    let current = wb.record("local").expect("the current session").summary;
    let api = Api::new(wb, computer);
    let target = api
        .owned_session_target(backend.as_ref(), &synced.sync_id)
        .expect("owned session");
    let choices = api
        .execution_choices(Some((current.agent, current.account)))
        .await
        .expect("execution choices");
    api.settings_snapshot(&target, &choices).expect("session settings")
}

#[tokio::test]
async fn a_running_synced_session_keeps_its_execution_choices() {
    let settings = existing_session_settings(None).await;
    assert!(settings.editable);
    assert_eq!(settings.payer.kind, PayerKind::Gateway);
    assert_eq!(settings.models[0].id, "model");
}

#[cfg(feature = "vibe")]
#[tokio::test]
async fn an_existing_session_keeps_its_choices_after_switching_agents() {
    let settings = existing_session_settings(Some(SessionAgent::Vibe)).await;
    assert!(settings.editable);
    assert_eq!(settings.payer.kind, PayerKind::Plan);
    assert_eq!(settings.models[0].id, "model");
}
