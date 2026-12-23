use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::api::{AgentInfo, Machine};
use crate::session_sync::{Identity, test_backend::SignedIn};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench, event::Usage};

struct Computer(Arc<SignedIn>);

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
        Some(self.0.clone())
    }

    fn computer_choices_by_account(
        &self,
        agents: Vec<SessionAgent>,
        _: AccountProfiles,
    ) -> BoxFuture<'static, Result<NativeChoices>> {
        assert_eq!(agents, [SessionAgent::Codex]);
        Box::pin(async move {
            Ok(NativeChoices {
                agents: vec![AgentChoices {
                    agent: SessionAgent::Codex,
                    name: "Codex".into(),
                    routes: vec![RouteChoices {
                        via: Via::Nexus,
                        payer: BillingPayer::Gateway,
                        label: "Team API".into(),
                        detail: None,
                        state: Availability::Usable,
                        models: vec![ModelChoice {
                            id: "model".into(),
                            name: "Model".into(),
                            efforts: vec![],
                        }],
                        default_model: Some("model".into()),
                    }],
                }],
                logins: vec![],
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

#[tokio::test]
async fn a_running_synced_session_keeps_its_execution_choices() {
    let root = tempfile::tempdir().expect("test directory");
    let identity = Identity {
        scope: "scope".into(),
        user: "person".into(),
    };
    let backend = Arc::new(SignedIn(identity.clone()));
    let computer = Arc::new(Computer(backend.clone()));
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
        scope: identity.scope.clone(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    wb.store().insert_thread(&record).expect("store the session");
    wb.store().sync_register("local", &identity).expect("bind the session");
    let synced = wb.store().sync_target("local").expect("sync target").expect("bound");
    let api = Api::new(wb, computer);
    let target = api
        .owned_session_target(backend.as_ref(), &synced.sync_id)
        .expect("owned session");
    let choices = api
        .execution_choices(Some((record.summary.agent, record.summary.account)))
        .await
        .expect("execution choices");
    let settings = api.settings_snapshot(&target, &choices).expect("session settings");
    assert!(settings.editable);
    assert_eq!(settings.payer.kind, PayerKind::Gateway);
    assert_eq!(settings.models[0].id, "model");
}
