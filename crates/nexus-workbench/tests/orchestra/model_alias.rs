use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_workbench::agent_models::Model;
use nexus_workbench::api::{AgentInfo, Api, Machine};
use nexus_workbench::schedules::When;
use nexus_workbench::schedules::agents::AgentSchedule;
use nexus_workbench::session_choice::Preference;

use super::support::{bounded, new_root, root, setup_with_workbench, until_stopped};
use super::{
    Config, Lead, SessionAgent, done, endpoint, json, launched, post, result_data, stream_result, thread, timing,
    tool_answer, tool_call,
};

#[derive(Default)]
struct Catalog {
    probes: Mutex<HashMap<SessionAgent, usize>>,
    upgraded: AtomicBool,
}

#[tokio::test]
async fn halted_handoff_refuses_before_probing_models() {
    let machine = Arc::new(Catalog::default());
    let s = setup_with_workbench(
        "halted-model-handoff",
        bounded(),
        true,
        |config| config,
        |store, host, config| {
            Api::open(store, host, config, machine.clone())
                .expect("catalog API")
                .workbench()
                .clone()
        },
    );
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    s.workbench.stop(&lead.id).expect("stop the lead");
    let handoff = nexus_workbench::HandOff {
        agent: SessionAgent::Antigravity,
        prompt: "Continue the release.".into(),
        title: None,
        model: Some("flash".into()),
        effort: None,
    };
    let error = s
        .workbench
        .hand_off(&lead.id, handoff)
        .await
        .expect_err("halted handoff");
    assert_eq!(error.code, nexus_workbench::OrchCode::Halted);
    assert!(machine.probes.lock().expect("probe counts").is_empty());
    assert!(!thread(&s.workbench, &lead.id).archived);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

impl Machine for Catalog {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf, String> {
        Err("no home".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        let upgraded = agent == SessionAgent::Antigravity && self.upgraded.load(Ordering::Relaxed);
        AgentInfo {
            agent,
            path: (agent == SessionAgent::Antigravity).then(|| "/bin/agy".into()),
            version: Some(if upgraded { "1.5.11" } else { "1.5.10" }.into()),
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn discover_models(&self, agent: &AgentInfo, _: &str) -> BoxFuture<'static, Result<Option<Vec<Model>>, String>> {
        *self
            .probes
            .lock()
            .expect("probe counts")
            .entry(agent.agent)
            .or_default() += 1;
        let upgraded = agent.version.as_deref() == Some("1.5.11");
        let rows: &[(&str, &str)] = if upgraded {
            &[("gemini-5-neon", "Gemini 5 Neon")]
        } else if agent.agent == SessionAgent::Antigravity {
            &[
                ("gemini-4-neon", "Gemini 4 Neon"),
                ("gemini-3-flash", "Gemini 3 Flash"),
                ("gemini-4-flash", "Gemini 4 Flash"),
            ]
        } else if agent.agent == SessionAgent::Claude {
            &[("sonnet", "Sonnet"), ("opus", "Opus")]
        } else if agent.agent == SessionAgent::Codex {
            &[("gpt-6.1-sol", "GPT 6.1 Sol"), ("gpt-6.1-terra", "GPT 6.1 Terra")]
        } else {
            &[]
        };
        let models = rows
            .iter()
            .map(|&(id, name)| Model {
                id: id.into(),
                name: name.into(),
                efforts: vec![],
                synthetic_default: false,
                resolved_id: None,
                fast: false,
            })
            .collect();
        Box::pin(async move {
            if upgraded {
                tokio::time::sleep(Duration::from_secs(21)).await;
            }
            Ok(Some(models))
        })
    }
}

#[tokio::test]
async fn a_schedule_never_uses_the_previous_version_model_on_timeout() {
    let machine = Arc::new(Catalog::default());
    let s = setup_with_workbench(
        "schedule-model-timeout",
        bounded(),
        true,
        |config| Config {
            subsession_agents: nexus_workbench::SubsessionAgents::all(),
            ..config
        },
        |store, host, config| {
            Api::open(store, host, config, machine.clone())
                .expect("catalog API")
                .workbench()
                .clone()
        },
    );
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let request = AgentSchedule {
        prompt: "Check the build".into(),
        title: None,
        when: When::Interval { minutes: 30 },
        agent: Some(SessionAgent::Antigravity),
        model: Some("neon".into()),
        permission_mode: None,
        max_runs_per_day: None,
        catch_up: None,
        overlap: None,
        timeout_minutes: None,
        repo: None,
    };
    let schedule = || s.workbench.schedule_for(&lead.id, request.clone());
    let first = schedule().await.expect("initial schedule");
    assert_eq!(first.schedule.model.as_deref(), Some("gemini-4-neon"));

    // Paused time skips ahead only while no blocking task runs. On Windows, tokio reads a live agent's pipes on blocking
    // threads, so the lead's agent must end first, or the discovery's sleep never ends and the test hangs.
    s.workbench.stop(&lead.id).expect("stop the lead");
    until_stopped(&s.workbench, &lead.id).await;
    machine.upgraded.store(true, Ordering::Relaxed);
    tokio::time::pause();
    let pending = schedule().await.expect("schedule during discovery");
    let refreshed = schedule().await.expect("schedule after discovery");
    tokio::time::resume();
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
    assert_eq!(pending.schedule.model.as_deref(), Some("neon"));
    assert_eq!(refreshed.schedule.model.as_deref(), Some("gemini-5-neon"));
    assert_eq!(
        machine.probes.lock().expect("probe counts")[&SessionAgent::Antigravity],
        2
    );
}

#[tokio::test]
async fn linked_tools_resolve_aliases_or_return_the_model_ids() {
    let machine = Arc::new(Catalog::default());
    let mut opened_api = None;
    let s = setup_with_workbench(
        "linked-model-alias",
        bounded(),
        true,
        |config| Config {
            orchestra_timing: timing(),
            subsession_agents: nexus_workbench::SubsessionAgents::all(),
            ..config
        },
        |store, host, config| {
            let api = Api::open(store, host, config, machine.clone()).expect("workbench with a catalog");
            let workbench = api.workbench().clone();
            opened_api = Some(api);
            workbench
        },
    );
    super::record_launches(&s);
    let id = root(&s, new_root(&s.project, "Plan the release")).await.id;
    let at = endpoint(&launched(&s, |l| endpoint(l).is_some()).await).expect("MCP server");
    let lead = Lead { s, id, at };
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
        let retry = format!(r#"Call {tool} with agent "antigravity" and one of these as model."#);
        assert!(
            data["message"].as_str().expect("tool message").contains(&retry),
            "{tool}"
        );
    }

    let unknown = json!({"agent":"antigravity","prompt":"Check the build","model":"gemini-9-pro","every_minutes":30});
    let (error, data) = tool_answer(&post(&lead.at, &tool_call("schedule_session", &unknown)).await);
    assert!(error, "{data}");
    assert_eq!(data["code"], "unknown_model");
    assert_eq!(
        data["candidates"],
        json!(["gemini-3-flash", "gemini-4-flash", "gemini-4-neon"])
    );

    let args = json!({"agent":"antigravity","prompt":"Check the build","model":"neon","key":"linked-model"});
    let started = result_data(&post(&lead.at, &tool_call("start_session", &args)).await);
    let id = started["session_id"].as_str().expect("child session id");
    assert_eq!(thread(&lead.s.workbench, id).model.as_deref(), Some("gemini-4-neon"));
    let retry = json!({"agent":"codex","prompt":"Check the build","model":"gpt-6.1","key":"linked-model"});
    let restarted = result_data(&post(&lead.at, &tool_call("start_session", &retry)).await);
    assert_eq!(restarted["session_id"], id);
    assert!(
        !machine
            .probes
            .lock()
            .expect("probe counts")
            .contains_key(&SessionAgent::Codex)
    );

    for (agent, model, expected) in [
        ("antigravity", "neon", "gemini-4-neon"),
        ("claude", " claude-sonnet-4-6 ", "claude-sonnet-4-6"),
        ("codex", " gpt-6.1 ", "gpt-6.1"),
    ] {
        let args = json!({"agent":agent,"prompt":"Check the build","model":model,"every_minutes":30});
        let (error, data) = tool_answer(&post(&lead.at, &tool_call("schedule_session", &args)).await);
        assert!(!error, "{data}");
        assert_eq!(data["model"], expected);
    }

    let handoff = json!({"agent":"antigravity","prompt":"Check the build","model":"neon"});
    let (error, data) = tool_answer(&post(&lead.at, &tool_call("handoff_session", &handoff)).await);
    assert!(!error, "{data}");
    let id = data["session_id"].as_str().expect("handoff session id");
    assert_eq!(thread(&lead.s.workbench, id).model.as_deref(), Some("gemini-4-neon"));
    let api = opened_api.expect("fixture API");
    api.agent_models().await.expect("API reads the same catalog");
    assert_eq!(
        machine
            .probes
            .lock()
            .expect("probe counts")
            .get(&SessionAgent::Antigravity),
        Some(&1)
    );
    assert_eq!(
        machine.probes.lock().expect("probe counts").get(&SessionAgent::Claude),
        Some(&1)
    );
    done(lead).await;
}
