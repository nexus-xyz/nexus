use super::*;
use nexus_workbench::event::Via;
use nexus_workbench::plans::{Limit, NoReading, PlanUsage};
use nexus_workbench::session_choice::{Preference, StartPlace};

const FIRST: &str = "a_101";
const SECOND: &str = "a_102";

fn account_call(agent: SessionAgent, key: &str, account: Option<&str>) -> Value {
    let mut call = start_call(key);
    let args = &mut call["params"]["arguments"];
    args["agent"] = json!(agent.as_str());
    if let Some(account) = account {
        args["account"] = json!(account);
    }
    call
}

async fn account_lead(name: &str, via: Via) -> Lead {
    let s = setup_with(name, bounded(), true, |config| Config {
        accounts: config
            .worktrees
            .as_ref()
            .and_then(|path| path.parent())
            .map(|path| path.join("accounts")),
        subsessions_first_start: Preference::New,
        ..config
    });
    record_launches(&s);
    s.workbench.checked_plans(&[]);
    let mut new = new_root(&s.project, "Lead");
    new.via = via;
    let id = root(&s, new).await.id;
    let at = endpoint(&launched(&s, |l| endpoint(l).is_some()).await).expect("crew endpoint");
    Lead { s, id, at }
}

fn fixture_account(lead: &Lead, agent: SessionAgent, id: &str) -> std::path::PathBuf {
    let path = lead.s.root.join("accounts").join(agent.as_str()).join(id);
    std::fs::create_dir_all(&path).expect("fixture account folder");
    path
}

fn plan(agent: SessionAgent, id: &str, used_percent: f64) -> PlanUsage {
    PlanUsage {
        signed_in: true,
        limits: vec![Limit {
            label: "Session".into(),
            models: vec![],
            used_percent,
            resets_at: None,
        }],
        ..PlanUsage::signed_out(agent, Some(id.into()))
    }
}

async fn usage_accounts(lead: &Lead, agent: SessionAgent) -> Vec<String> {
    let answer = rpc(&post(
        &lead.at,
        &json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": "check_usage", "arguments": {"agent": agent.as_str()}}
        }),
    )
    .await);
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let data: Value =
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().expect("usage text")).expect("usage data");
    data["agents"]
        .as_array()
        .expect("usage rows")
        .iter()
        .map(|row| row["account"].as_str().expect("account identifier").to_owned())
        .collect()
}

async fn assert_launch(lead: &Lead, answer: &Value, agent: SessionAgent, account_dir: Option<&std::path::Path>) {
    let child = answer["session_id"].as_str().expect("child id");
    wait_for(&lead.s.workbench, child, |events| turn_ends(events).len() == 1).await;
    let launches = lead.s.host.launches.lock().expect("launches");
    let launch = launches
        .iter()
        .find(|launch| launch.thread_id == child)
        .expect("child launch");
    assert_eq!(launch.agent, agent);
    assert_eq!(launch.via, Via::Subscription);
    assert_eq!(launch.account_dir.as_deref(), account_dir);
}

async fn refusal(lead: &Lead, call: &Value, code: &str) {
    let answer = stream_result(&post(&lead.at, call).await);
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let data: Value =
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().expect("error text")).expect("error data");
    assert_eq!(data["code"], code, "{data}");
    assert!(
        data["message"]
            .as_str()
            .is_some_and(|message| message.contains("account"))
    );
}

#[tokio::test]
async fn each_multi_account_harness_starts_on_the_selected_check_usage_account() {
    let lead = account_lead("selected-plan-accounts", Via::Subscription).await;
    let wb = &lead.s.workbench;
    wb.set_orchestration_limits(Limits::default());
    let agents = [SessionAgent::Claude, SessionAgent::Codex];
    let plans: Vec<_> = agents
        .into_iter()
        .flat_map(|agent| [plan(agent, FIRST, 99.0), plan(agent, SECOND, 10.0)])
        .collect();
    *lead.s.host.plan_usage.lock().expect("fixture plans") = plans.clone();
    wb.checked_plans(&plans);

    for agent in agents {
        let accounts = usage_accounts(&lead, agent).await;
        assert_eq!(accounts, [FIRST, SECOND]);
        for account in accounts {
            let dir = fixture_account(&lead, agent, &account);
            let call = account_call(
                agent,
                &format!("{agent}-{account}", agent = agent.as_str()),
                Some(&account),
            );
            let answer = result_data(&post(&lead.at, &call).await);
            assert_eq!(answer["account"], account);
            assert!(!answer.to_string().contains(dir.to_string_lossy().as_ref()));
            assert_launch(&lead, &answer, agent, Some(&dir)).await;
            let retry = result_data(&post(&lead.at, &call).await);
            assert_eq!(retry["session_id"], answer["session_id"]);
            assert_eq!(retry["account"], account);
        }
    }
    let mut call = account_call(SessionAgent::Claude, "claude-a_101", Some(SECOND));
    refusal(&lead, &call, "bad_input").await;

    call["params"]["arguments"]["key"] = json!("own");
    call["params"]["arguments"]["account"] = json!("own");
    let answer = result_data(&post(&lead.at, &call).await);
    assert_eq!(answer["account"], "own");
    assert_launch(&lead, &answer, SessionAgent::Claude, None).await;
    done(lead).await;
}

#[tokio::test]
async fn omitted_selector_uses_and_reports_the_configured_codex_account() {
    let lead = account_lead("default-plan-account", Via::Subscription).await;
    let dir = fixture_account(&lead, SessionAgent::Codex, SECOND);
    lead.s
        .workbench
        .use_account_of(SessionAgent::Codex, Some(SECOND.into()));
    let call = account_call(SessionAgent::Codex, "default", None);
    let answer = result_data(&post(&lead.at, &call).await);
    assert_eq!(answer["account"], SECOND);
    assert_launch(&lead, &answer, SessionAgent::Codex, Some(&dir)).await;
    done(lead).await;
}

#[tokio::test]
async fn unknown_and_unavailable_accounts_start_no_child() {
    let lead = account_lead("unavailable-plan-accounts", Via::Subscription).await;
    fixture_account(&lead, SessionAgent::Codex, FIRST);
    fixture_account(&lead, SessionAgent::Claude, SECOND);
    let signed_out = PlanUsage {
        no_reading: Some(NoReading::SignedOut),
        ..PlanUsage::signed_out(SessionAgent::Codex, Some(FIRST.into()))
    };
    *lead.s.host.plan_usage.lock().expect("fixture plans") = vec![signed_out];
    assert_eq!(usage_accounts(&lead, SessionAgent::Codex).await, [FIRST]);
    for account in [FIRST, SECOND, "/fixture/private/path"] {
        let call = account_call(SessionAgent::Codex, "refuse", Some(account));
        refusal(&lead, &call, "account_unavailable").await;
    }
    assert!(
        lead.s
            .workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    assert_eq!(lead.s.host.launches.lock().expect("launches").len(), 1);
    done(lead).await;
}

#[tokio::test]
async fn unsupported_harness_and_routes_start_no_child() {
    let lead = account_lead("unsupported-account-routes", Via::Nexus).await;
    let wb = &lead.s.workbench;
    fixture_account(&lead, SessionAgent::Codex, FIRST);

    let call = account_call(SessionAgent::Nexus, "unsupported", Some("own"));
    refusal(&lead, &call, "account_selection_unsupported").await;

    let call = account_call(SessionAgent::Codex, "gateway", Some(FIRST));
    refusal(&lead, &call, "account_route_unsupported").await;

    let mut call = account_call(SessionAgent::Codex, "cloud", Some(FIRST));
    call["params"]["arguments"]["location"] = json!("cloud");
    refusal(&lead, &call, "account_route_unsupported").await;

    wb.set_session_start_place(&lead.s.project, StartPlace::Cloud)
        .expect("saved place");
    call["params"]["arguments"]
        .as_object_mut()
        .expect("arguments")
        .remove("location");
    refusal(&lead, &call, "account_route_unsupported").await;

    assert!(wb.list_children(&lead.id).expect("children").sessions.is_empty());
    assert_eq!(lead.s.host.launches.lock().expect("launches").len(), 1);
    done(lead).await;
}

#[tokio::test]
async fn a_selected_account_removed_before_consent_starts_no_child() {
    let lead = account_lead("account-removed-during-consent", Via::Subscription).await;
    let wb = &lead.s.workbench;
    fixture_account(&lead, SessionAgent::Codex, FIRST);
    fixture_account(&lead, SessionAgent::Codex, SECOND);
    wb.use_account_of(SessionAgent::Codex, Some(SECOND.into()));
    wb.set_session_start_preference(&lead.s.project, Preference::Ask)
        .expect("ask");
    let call = account_call(SessionAgent::Codex, "account-removed", Some(FIRST));
    let mut stream = open_call(&lead.at, &call).await;
    let card = pending_choice(&lead).await;
    wb.remove_account(SessionAgent::Codex, FIRST)
        .expect("remove fixture account");
    wb.answer_session_start(&lead.id, &card.id, Preference::New, false)
        .expect("start");
    let answer = stream_result(&read_answer(&mut stream).await);
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let data: Value =
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().expect("error text")).expect("error data");
    assert_eq!(data["code"], "account_unavailable", "{data}");
    assert!(wb.list_children(&lead.id).expect("children").sessions.is_empty());
    assert_eq!(lead.s.host.launches.lock().expect("launches").len(), 1);
    done(lead).await;
}
