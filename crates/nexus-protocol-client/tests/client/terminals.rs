//! A terminal's bytes: none lost, none twice, whatever happens to the connection.

use futures::StreamExt;
use nexus_protocol::terminals::TerminalPush;
use nexus_protocol::wire::Bytes;
use nexus_protocol_client::{Watch, WatchItem};
use serde_json::{Value, json};

use super::server::{Side, start};

impl Side {
    /// Takes the next `watchTerminal` and answers it. Gives the cursor it asked from.
    async fn terminal(&mut self, sub: u32) -> u64 {
        let (id, args) = self.call("watchTerminal").await;
        self.send(json!({"id": id, "ok": {"sub": sub, "head": 99}}));
        args["after"].as_u64().expect("a cursor")
    }

    fn output(&self, sub: u32, at: u64, data: &str, truncated: bool) {
        let payload = json!({"terminal": "tm_1", "at": at, "data": data, "truncated": truncated});
        self.push("terminalOutput", sub, payload);
    }

    fn push(&self, event: &str, sub: u32, payload: Value) {
        self.send(json!({"event": event, "sub": sub, "payload": payload}));
    }
}

/// The next item: `start 4`, `4 oSBv` for output at 4, `restart`, `lagged` or `exit`.
async fn next(watch: &mut Watch<TerminalPush>) -> Option<String> {
    Some(match watch.next().await? {
        WatchItem::Started { after, .. } => format!("start {}", after.0),
        WatchItem::Push(TerminalPush::Output(output)) => format!("{} {}", output.at.0, output.data),
        WatchItem::Push(TerminalPush::Exit(_)) => "exit".into(),
        WatchItem::Push(TerminalPush::Lagged(_)) => "lagged".into(),
        WatchItem::Restarted(_) => "restart".into(),
        other => panic!("not expected: {other:?}"),
    })
}

async fn all(watch: &mut Watch<TerminalPush>, count: usize) -> Vec<String> {
    let mut items = Vec::new();
    for _ in 0..count {
        items.push(next(watch).await.expect("an item"));
    }
    items
}

#[tokio::test(start_paused = true)]
async fn a_terminal_goes_on_from_its_last_byte_after_a_drop_a_lag_and_a_hole() {
    let (client, mut server) = start("t".to_owned());
    let mut watch = client.watch_terminal("cs_a", "tm_1", Bytes(0));
    let mut side = server.up().await;
    assert_eq!(side.terminal(1).await, 0);
    // "abc", then the first byte of "á": three, two and one bytes have other paddings.
    side.output(1, 0, "YWJj", false);
    side.output(1, 3, "ww==", false);
    assert_eq!(all(&mut watch, 3).await, ["start 0", "0 YWJj", "3 ww=="]);

    side.close(1012);
    let mut side = server.up().await;
    assert_eq!(side.terminal(2).await, 4, "from the byte after the last one");
    side.output(2, 4, "oSBvaw==", false);
    assert_eq!(all(&mut watch, 2).await, ["start 4", "4 oSBvaw=="]);

    side.push("lagged", 2, json!({"session": "cs_a", "terminal": "tm_1"}));
    assert_eq!(side.terminal(3).await, 8);
    // A hole that the server does not name: the app never sees what comes after it.
    side.output(3, 10, "eA==", false);
    assert_eq!(side.call("unwatch").await.1, json!({"sub": 3}));
    assert_eq!(side.terminal(4).await, 8);
    // The server says that it no longer keeps bytes 8 and 9.
    side.output(4, 10, "eA==", true);
    side.output(4, 11, "eQ==", false);
    assert_eq!(
        all(&mut watch, 5).await,
        ["lagged", "start 8", "start 8", "10 eA==", "11 eQ=="]
    );
}

#[tokio::test(start_paused = true)]
async fn a_terminal_that_started_over_is_read_from_its_first_byte_and_its_exit_is_the_end() {
    let (client, mut server) = start("t".to_owned());
    let mut watch = client.watch_terminal("cs_a", "tm_1", Bytes(50));
    let mut side = server.up().await;
    let (id, args) = side.call("watchTerminal").await;
    assert_eq!(args["after"], 50);
    let past = json!({"type": "invalid_request_error", "code": "invalid_request", "message": "Past the last byte.", "param": "after"});
    side.send(json!({"id": id, "error": past}));
    assert_eq!(side.terminal(1).await, 0);
    side.output(1, 0, "YQ==", false);
    side.push("terminalExit", 1, json!({"terminal": "tm_1", "exitCode": 0}));
    assert_eq!(all(&mut watch, 4).await, ["restart", "start 0", "0 YQ==", "exit"]);
    assert_eq!(next(&mut watch).await, None);
}
