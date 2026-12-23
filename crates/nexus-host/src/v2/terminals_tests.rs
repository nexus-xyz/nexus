//! What terminals do beyond the shared scenarios.

use nexus_protocol::conformance::AsyncTarget;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, host};

async fn open(host: &mut Host, session: &str) -> Value {
    let args = json!({"session": session, "cols": 80, "rows": 24, "idempotencyKey": format!("open-{session}")});
    call(host, "openTerminal", args).await["ok"]["terminal"]["id"].clone()
}

#[test]
fn a_deleted_session_closes_its_shells_only() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let (mine, other) = (open(&mut host, "a").await, open(&mut host, "b").await);
        let watched = call(&mut host, "watchTerminal", json!({"session": "a", "terminal": mine})).await;
        assert_eq!(watched["ok"]["head"], 0, "{watched}");
        host.send(json!({"id": 2, "call": "deleteSession", "args": {"session": "a", "idempotencyKey": "k"}}))
            .await;
        let mut seen = [frame(&mut host).await, frame(&mut host).await];
        seen.sort_by_key(|frame| frame["id"].is_null());
        assert_eq!(seen[0]["ok"], json!({}), "{seen:?}");
        assert_eq!(seen[1]["event"], "subscriptionEnded", "{seen:?}");
        assert_eq!(seen[1]["payload"]["error"]["code"], "session_deleted");
        let left = host.server.shells.as_ref().expect("shells");
        assert_eq!(left.len(), 1);
        assert_eq!(left.terminals("b")[0].id, other);
    });
}

#[test]
fn a_shell_is_not_reached_through_another_session() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let id = open(&mut host, "a").await;
        let args = json!({"session": "b", "terminal": id, "data": "eA==", "idempotencyKey": "k"});
        let refused = call(&mut host, "writeTerminal", args).await;
        assert_eq!(refused["error"]["code"], "terminal_not_found", "{refused}");
    });
}
