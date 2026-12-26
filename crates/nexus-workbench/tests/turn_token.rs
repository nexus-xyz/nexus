//! The turn token of a session Gateway owns (`nexus_workbench::turn_token`): lent to the agent's own open tool call
//! of the turn under way, once, and to nothing else; kept in memory only.

use std::time::Duration;

use nexus_workbench::Workbench;
use nexus_workbench::gateway_owned::Origin;
use serde_json::json;

use crate::bot_turns::{Setup, of_kind, send, wait_for};
use crate::gateway_owned::{answer, create};

pub(crate) const SERVER: &str = "nexus_app";
pub(crate) const TOOL: &str = "bot_memory_save";

/// Gives the fake agent's `relay` turn one line, once it took the last one.
pub(crate) async fn relay(s: &Setup, body: &str) {
    let file = s.root.join("memory").join("relay");
    for _ in 0..200 {
        if !file.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    // Published whole, as the agent may read it at any moment.
    let staged = s.root.join("memory").join("relay.staged");
    std::fs::write(&staged, body).unwrap_or_else(|e| panic!("{e}"));
    std::fs::rename(&staged, &file).unwrap_or_else(|e| panic!("{e}"));
}

pub(crate) async fn token_for(workbench: &Workbench, id: &str, note: i64) -> Option<String> {
    let args = json!({ "note": note });
    workbench
        .turn_token_for(id, SERVER, TOOL, Some(&args))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
}

/// The agent's first tool call of a turn gets the token, also when the call comes before its `Tool` event and before
/// Gateway gave the token; the same call again, a call the agent did not make, and an earlier turn's call get none.
#[tokio::test]
async fn only_the_turns_own_open_tool_call_carries_its_token() {
    let (s, workbench) = Setup::new("turn-token");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "relay", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;

    // The call starts first; its `Tool` event and its token come while it waits.
    let call = {
        let (workbench, id) = (workbench.clone(), id.clone());
        nexus_task::spawn(async move { token_for(&workbench, &id, 1).await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    relay(&s, &format!("OPEN {TOOL} {{\"note\": 1}}")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    workbench.set_turn_token(&id, "m_1", "tok-1").expect("token");
    assert_eq!(call.await.expect("call"), Some("tok-1".into()), "{:#?}", s.rows(&id));

    assert_eq!(token_for(&workbench, &id, 1).await, None, "one call, one loan");
    assert_eq!(
        token_for(&workbench, &id, 2).await,
        None,
        "a call the agent did not make"
    );

    relay(&s, "END").await;
    wait_for(&s, &id, |rows| of_kind(rows, "turnEnd").len() == 2).await;
    workbench.set_turn_token(&id, "m_2", "tok-2").expect("token");
    send(&workbench, &id, "relay", false, "m_2").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 3).await;
    assert_eq!(
        token_for(&workbench, &id, 1).await,
        None,
        "a call left from the turn before"
    );
    relay(&s, &format!("OPEN {TOOL} {{\"note\": 3}}")).await;
    assert_eq!(token_for(&workbench, &id, 3).await, Some("tok-2".into()));

    let stored = s.rows(&id).iter().map(ToString::to_string).collect::<String>();
    assert!(
        !stored.contains("tok-1") && !stored.contains("tok-2"),
        "the log never holds a token"
    );
    relay(&s, "END").await;
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The create's `turnToken` is its first input's: that input's tool call carries it with no `wb_turn_token` call.
#[tokio::test]
async fn a_create_gives_its_first_input_its_token() {
    let (s, workbench) = Setup::new("turn-token-create");
    let api = crate::api::api_for(workbench.clone(), s.root.clone());
    let mut call = create(&s.project, "6f1c2d3e-4a5b-4c6d-8e7f-000000000003", "relay");
    call.args["turnToken"] = json!("tok-0");
    let created = answer(&api, call, Origin::Gateway).await.expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 1).await;

    relay(&s, &format!("OPEN {TOOL} {{\"note\": 1}}")).await;
    assert_eq!(token_for(&workbench, &id, 1).await, Some("tok-0".into()));
    relay(&s, "END").await;
    wait_for(&s, &id, |rows| of_kind(rows, "turnEnd").len() == 1).await;
    let stored = s.rows(&id).iter().map(ToString::to_string).collect::<String>();
    assert!(!stored.contains("tok-0"), "the log never holds a token");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A repeat of a send keeps the token Gateway renewed since: the old one it carries does not come back.
#[tokio::test]
async fn a_repeated_send_keeps_a_renewed_token() {
    let (s, workbench) = Setup::new("turn-token-repeat");
    let api = crate::api::api_for(workbench.clone(), s.root.clone());
    let create = create(&s.project, "6f1c2d3e-4a5b-4c6d-8e7f-000000000004", "Hello");
    let created = answer(&api, create, Origin::Gateway).await.expect("created");
    let id = created["id"].as_str().unwrap_or_default().to_string();
    wait_for(&s, &id, |rows| of_kind(rows, "turnEnd").len() == 1).await;

    let send = || nexus_workbench::api::Request {
        id: 1,
        call: "wb_send".into(),
        args: json!({"threadId": id, "text": "relay", "images": [], "messageId": "m_1", "turnToken": "tok-1"}),
    };
    answer(&api, send(), Origin::Gateway).await.expect("sent");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    workbench.set_turn_token(&id, "m_1", "tok-2").expect("renewed");
    answer(&api, send(), Origin::Gateway).await.expect("repeat");

    relay(&s, &format!("OPEN {TOOL} {{\"note\": 1}}")).await;
    assert_eq!(token_for(&workbench, &id, 1).await, Some("tok-2".into()));
    relay(&s, "END").await;
    wait_for(&s, &id, |rows| of_kind(rows, "turnEnd").len() == 2).await;
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A session Gateway does not own lends no token, and takes none.
#[tokio::test]
async fn a_session_gateway_does_not_own_has_no_token() {
    let (s, workbench) = Setup::new("turn-token-unowned");
    let id = s.session(&workbench).await;
    assert!(workbench.set_turn_token(&id, "m_1", "tok").is_err());
    assert_eq!(token_for(&workbench, &id, 1).await, None);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
