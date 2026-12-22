//! A session Gateway owns, created and driven through `Api::answer_as` as Gateway's own stream: owned from its first
//! input, each input its own turn, and closed to every other writer.

use std::time::Duration;

use nexus_workbench::api::{Answer, Api, Request};
use nexus_workbench::gateway_owned::Origin;
use serde_json::{Value, json};

use crate::api::api_for;
use crate::bot_turns::{Setup, ends, mark, marks, of_kind, wait_for};

/// Creation ids (UUIDs, as Gateway and the app send them): one the app's stream tries, one Gateway's.
const APP_REQUEST: &str = "6f1c2d3e-4a5b-4c6d-8e7f-000000000001";
const BOT_REQUEST: &str = "6f1c2d3e-4a5b-4c6d-8e7f-000000000002";

fn request(call: &str, args: Value) -> Request {
    Request {
        id: 1,
        call: call.into(),
        args,
    }
}

pub(crate) fn create(project: &str, request_id: &str, text: &str) -> Request {
    request(
        "wb_thread_create",
        json!({
            "projectId": project, "agent": "codex", "model": null, "permissionMode": "default", "effort": null,
            "via": "nexus", "text": text, "images": [], "worktree": null, "requestId": request_id,
            "owner": "gateway", "messageId": "m_0"
        }),
    )
}

pub(crate) async fn answer(api: &Api, call: Request, origin: Origin) -> Result<Value, String> {
    match api.answer_as(call, origin, false).await.answer {
        Answer::Ok(value) => Ok(value),
        Answer::Error(error) => Err(error),
    }
}

fn gateway_owned(answer: Result<Value, String>) -> bool {
    answer.is_err_and(|error| error.starts_with("gateway_owned:"))
}

/// Only Gateway's own stream creates it; its first message is its first input, marked; nothing else writes to it.
#[tokio::test]
async fn a_session_gateway_creates_is_owned_from_its_first_input() {
    let (s, workbench) = Setup::new("gateway-create");
    let api = api_for(workbench.clone(), s.root.clone());
    assert!(gateway_owned(
        answer(&api, create(&s.project, APP_REQUEST, "Hello"), Origin::Client).await
    ));

    let created = answer(&api, create(&s.project, BOT_REQUEST, "Hello"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    // The summary names `orchestration` only when it is on; this host's switch is on by default.
    assert_ne!(
        created["orchestration"], true,
        "a bot's conversation starts no subsessions"
    );
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 1).await;
    assert_eq!(
        marks(&rows),
        [
            mark("user", "m_0", None, None),
            mark("turnStart", "m_0", None, None),
            mark("turnEnd", "m_0", Some(false), None),
        ]
    );

    let send = request("wb_send", json!({"threadId": id, "text": "Hi", "images": []}));
    assert!(gateway_owned(answer(&api, send, Origin::Client).await));
    // In-host work, as a linked session's message: refused too.
    let in_host = workbench.send_message(&id, "Hi", vec![]).await;
    assert!(gateway_owned(in_host.map(|()| Value::Null)));
    // A client's create that names its creation id does not reach it either.
    let mut again = create(&s.project, BOT_REQUEST, "Hello");
    again.args.as_object_mut().map(|args| args.remove("owner"));
    assert!(gateway_owned(answer(&api, again, Origin::Client).await));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(of_kind(&s.rows(&id), "user").len(), 1);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

fn send(id: &str, message_id: &str, text: &str) -> Request {
    request(
        "wb_send",
        json!({"threadId": id, "text": text, "images": [], "messageId": message_id}),
    )
}

/// A halt since the last input cancels the next one: it never runs, its receipt says why, and it has its last end. The
/// input after it runs.
#[tokio::test]
async fn a_halt_cancels_the_next_input_with_its_receipt() {
    let (s, workbench) = Setup::new("gateway-halt");
    let api = api_for(workbench.clone(), s.root.clone());
    let created = answer(&api, create(&s.project, BOT_REQUEST, "Hello"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| ends(rows).len() == 1).await;
    // An Interrupt that names no input halts the session.
    let _ = answer(&api, request("wb_interrupt", json!({"threadId": id})), Origin::Gateway).await;

    let refused = answer(&api, send(&id, "m_1", "Go on"), Origin::Gateway).await;
    assert!(refused.is_err_and(|error| error.starts_with("cancelled:")));
    let status = json!({"threadId": id, "messageId": "m_1"});
    let status = answer(&api, request("wb_message_status", status), Origin::Gateway)
        .await
        .expect("status");
    assert_eq!(
        (&status["state"], &status["reason"]),
        (&json!("cancelled"), &json!("halted"))
    );

    answer(&api, send(&id, "m_2", "Again"), Origin::Gateway)
        .await
        .expect("sent");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    let inputs: Vec<_> = marks(&rows)
        .into_iter()
        .filter(|(_, input, ..)| *input != "m_0")
        .collect();
    assert_eq!(
        inputs,
        [
            mark("turnEnd", "m_1", Some(false), Some("halted")),
            mark("user", "m_2", None, None),
            mark("turnStart", "m_2", None, None),
            mark("turnEnd", "m_2", Some(false), None),
        ]
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A spend trip since the last input cancels the next one, as a halt does, with `spend` as its reason. The trip is
/// taken with it, so the input after it runs.
#[tokio::test]
async fn a_spend_trip_cancels_the_next_input_with_its_receipt() {
    let (s, workbench) = Setup::new("gateway-spend");
    let api = api_for(workbench.clone(), s.root.clone());
    let created = answer(&api, create(&s.project, BOT_REQUEST, "Hello"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| ends(rows).len() == 1).await;
    workbench.trip_tree_now(&id).expect("tripped");

    let refused = answer(&api, send(&id, "m_1", "Go on"), Origin::Gateway).await;
    assert!(refused.is_err_and(|error| error.starts_with("cancelled:")));
    let status = json!({"threadId": id, "messageId": "m_1"});
    let status = answer(&api, request("wb_message_status", status), Origin::Gateway)
        .await
        .expect("status");
    assert_eq!(
        (&status["state"], &status["reason"]),
        (&json!("cancelled"), &json!("spend"))
    );

    answer(&api, send(&id, "m_2", "Again"), Origin::Gateway)
        .await
        .expect("sent");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    let inputs: Vec<_> = marks(&rows)
        .into_iter()
        .filter(|(_, input, ..)| *input != "m_0")
        .collect();
    assert_eq!(
        inputs,
        [
            mark("turnEnd", "m_1", Some(false), Some("spend")),
            mark("user", "m_2", None, None),
            mark("turnStart", "m_2", None, None),
            mark("turnEnd", "m_2", Some(false), None),
        ]
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A turn that fails on the agent's sign-in ends with `reason: agent_auth`, in its mark and its receipt. The input
/// before it, which ran, has none, and so has the next one, which fails for another reason.
#[tokio::test]
async fn a_turn_the_agents_sign_in_failed_ends_with_agent_auth() {
    let (s, workbench) = Setup::new("gateway-agent-auth");
    let api = api_for(workbench.clone(), s.root.clone());
    let created = answer(&api, create(&s.project, BOT_REQUEST, "Hello"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| ends(rows).len() == 1).await;

    answer(&api, send(&id, "m_1", "signedout"), Origin::Gateway)
        .await
        .expect("sent");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 2).await;
    let ended: Vec<_> = marks(&rows)
        .into_iter()
        .filter(|(kind, ..)| kind.as_str() == "turnEnd")
        .collect();
    assert_eq!(
        ended,
        [
            mark("turnEnd", "m_0", Some(false), None),
            mark("turnEnd", "m_1", Some(false), Some("agent_auth")),
        ]
    );
    let status = json!({"threadId": id, "messageId": "m_1"});
    let status = answer(&api, request("wb_message_status", status), Origin::Gateway)
        .await
        .expect("status");
    assert_eq!(
        (&status["state"], &status["reason"]),
        (&json!("ended"), &json!("agent_auth"))
    );

    answer(&api, send(&id, "m_2", "failturn"), Origin::Gateway)
        .await
        .expect("sent");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    assert_eq!(
        marks(&rows).last(),
        Some(&mark("turnEnd", "m_2", Some(false), None)),
        "a later failure is not the sign-in"
    );
    let status = json!({"threadId": id, "messageId": "m_2"});
    let status = answer(&api, request("wb_message_status", status), Origin::Gateway)
        .await
        .expect("status");
    assert_eq!(status["reason"], Value::Null);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A held notice goes with the next input that is logged: a send that logs nothing leaves it held.
#[tokio::test]
async fn a_held_notice_waits_for_an_input_that_is_logged() {
    let (s, workbench) = Setup::new("gateway-notice");
    let api = api_for(workbench.clone(), s.root.clone());
    let created = answer(&api, create(&s.project, BOT_REQUEST, "Hello"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| ends(rows).len() == 1).await;
    // The fake agent says which model it runs when its input names one: this notice's text, once it reaches it.
    workbench.steer_notice(&id, "Say the model.").expect("notice");

    answer(&api, send(&id, "m_1", ""), Origin::Gateway)
        .await
        .expect("an empty input logs nothing");
    answer(&api, send(&id, "m_2", "Go on"), Origin::Gateway)
        .await
        .expect("sent");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 2).await;
    let said = serde_json::to_string(&rows).unwrap_or_default();
    assert!(
        said.contains("Running"),
        "the notice did not reach the agent: {rows:#?}"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The agent of a bot's conversation cannot watch a command: its exit would start a turn that no input asked for. Any
/// other session's agent can.
#[tokio::test]
async fn a_bots_agent_cannot_watch_a_command() {
    let (s, workbench) = Setup::new("gateway-watch");
    let owned = s.owned(&workbench).await;
    let other = s.session(&workbench).await;
    let watched = |id: String| {
        let workbench = workbench.clone();
        async move {
            let run = json!({"command": "true", "request_id": format!("w-{id}"), "watch": true});
            workbench.terminal(&id, "run", run, false).await
        }
    };
    let refused = watched(owned).await;
    assert_eq!(
        refused.err().as_deref(),
        Some(nexus_workbench::gateway_owned::WATCH_REFUSAL)
    );
    let ran = watched(other).await;
    assert!(ran.is_ok(), "{ran:?}");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// An input Gateway sends while a turn runs waits for it instead of joining it: two inputs, two turns.
#[tokio::test]
async fn each_gateway_input_is_its_own_turn() {
    let (s, workbench) = Setup::new("gateway-turns");
    let api = api_for(workbench.clone(), s.root.clone());
    let created = answer(&api, create(&s.project, BOT_REQUEST, "slow"), Origin::Gateway)
        .await
        .expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 1).await;

    let send = json!({"threadId": id, "text": "Go on", "images": [], "messageId": "m_1"});
    answer(&api, request("wb_send", send), Origin::Gateway)
        .await
        .expect("sent");
    // Nexus's notice neither joins the turn nor ends it: it waits for the next input.
    workbench.steer_notice(&id, "Heads up").expect("notice");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rows = s.rows(&id);
    assert_eq!(of_kind(&rows, "turnStart").len(), 1, "the input waits for the turn");
    assert_eq!(ends(&rows).len(), 0, "the notice ended no turn");
    assert!(
        of_kind(&rows, "notice").iter().any(|row| row["text"] == "Heads up"),
        "{rows:#?}"
    );

    answer(&api, request("wb_interrupt", json!({"threadId": id})), Origin::Gateway)
        .await
        .expect("interrupted");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 2).await;
    let turns: Vec<_> = marks(&rows).into_iter().filter(|(kind, ..)| kind != "user").collect();
    assert_eq!(
        turns,
        [
            mark("turnStart", "m_0", None, None),
            mark("turnEnd", "m_0", Some(false), None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(false), None),
        ]
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
