use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use nexus_workbench::agent_models::Model;
use nexus_workbench::api::{AgentInfo, Api, Machine};
use nexus_workbench::session_choice::Preference;

use super::{SessionAgent, done, json, lead, post, result_data, stream_result, thread, tool_answer, tool_call};

struct Catalog;

impl Machine for Catalog {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf, String> {
        Err("no home".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: None,
            version: None,
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn discover_models(&self, agent: &AgentInfo, _: &str) -> BoxFuture<'static, Option<Vec<Model>>> {
        let listed = (agent.agent == SessionAgent::Antigravity).then(|| {
            [
                ("gemini-4-neon", "Gemini 4 Neon"),
                ("gemini-3-flash", "Gemini 3 Flash"),
                ("gemini-4-flash", "Gemini 4 Flash"),
            ]
            .into_iter()
            .map(|(id, name)| Model {
                id: id.into(),
                name: name.into(),
                efforts: vec![],
                effort_in_id: false,
                resolved_id: None,
                fast: false,
            })
            .collect()
        });
        Box::pin(async move { listed })
    }
}

#[tokio::test]
async fn linked_tools_resolve_aliases_or_return_the_model_ids() {
    let lead = lead("linked-model-alias").await;
    let _api = Api::new(lead.s.workbench.clone(), Arc::new(Catalog));
    lead.s
        .workbench
        .set_session_start_preference(&lead.s.project, Preference::New)
        .expect("valid project");

    for tool in ["start_session", "handoff_session", "schedule_session"] {
        let mut args = json!({"agent":"antigravity","prompt":"Check the build","model":"flash"});
        if tool == "schedule_session" {
            args["every_minutes"] = json!(30);
        }
        let answer = post(&lead.at, &tool_call(tool, &args)).await;
        let (error, data) = if tool == "start_session" {
            let result = &stream_result(&answer)["result"];
            let data =
                serde_json::from_str(result["content"][0]["text"].as_str().expect("JSON text")).expect("tool refusal");
            (result["isError"] == true, data)
        } else {
            tool_answer(&answer)
        };
        assert!(error, "{tool}: {data}");
        assert_eq!(data["code"], "unknown_model", "{tool}");
        assert_eq!(
            data["candidates"],
            json!(["gemini-3-flash", "gemini-4-flash"]),
            "{tool}"
        );
    }

    let args = json!({"agent":"antigravity","prompt":"Check the build","model":"neon"});
    let started = result_data(&post(&lead.at, &tool_call("start_session", &args)).await);
    let id = started["session_id"].as_str().expect("child session id");
    assert_eq!(thread(&lead.s.workbench, id).model.as_deref(), Some("gemini-4-neon"));

    for (agent, model, expected) in [
        ("antigravity", "neon", "gemini-4-neon"),
        ("codex", "unlisted", "unlisted"),
    ] {
        let args = json!({"agent":agent,"prompt":"Check the build","model":model,"every_minutes":30});
        let (error, data) = tool_answer(&post(&lead.at, &tool_call("schedule_session", &args)).await);
        assert!(!error, "{data}");
        assert_eq!(data["schedule"]["model"], expected);
    }

    let (error, data) = tool_answer(&post(&lead.at, &tool_call("handoff_session", &args)).await);
    assert!(!error, "{data}");
    let id = data["session_id"].as_str().expect("handoff session id");
    assert_eq!(thread(&lead.s.workbench, id).model.as_deref(), Some("gemini-4-neon"));
    done(lead).await;
}
