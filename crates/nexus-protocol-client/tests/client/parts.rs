//! A session that starts with its last turns.

use futures::StreamExt;
use nexus_protocol::parts::Part;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::WatchItem;
use serde_json::{Value, json};

use super::server::{Side, seqs, start, started};

/// Takes the next `watchSession`, and answers it with a part that starts at `first`. Gives its arguments.
async fn watched(side: &mut Side, sub: u32, first: Option<u64>) -> Value {
    let (id, args) = side.call("watchSession").await;
    let mut ok = json!({"sub": sub, "head": 50});
    if let Some(first) = first {
        ok["part"] = json!({"first": first});
    }
    side.send(json!({"id": id, "ok": ok}));
    args
}

/// The connection drops before the first event arrives. The app then still gets the part it was told of.
#[tokio::test(start_paused = true)]
async fn a_watch_goes_on_from_the_start_of_its_part() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_last_part("cs_a", Seq(0), 3);
    let mut side = server.up().await;
    let args = watched(&mut side, 1, Some(41)).await;
    assert_eq!(args, json!({"session": "cs_a", "after": 0, "last": 3}));
    let part = Part {
        first: Seq(41),
        cut: false,
        turns_before: None,
    };
    let told = WatchItem::Started {
        after: Seq(40),
        head: Seq(50),
        part: Some(part),
    };
    assert_eq!(session.next().await, Some(told));

    side.close(1012);
    let mut side = server.up().await;
    assert_eq!(watched(&mut side, 2, None).await["after"], 40);
    side.events(2, [41, 42]);
    assert_eq!(started(&mut session).await, 40);
    assert_eq!(seqs(&mut session).await, [41, 42]);

    // The server lost events: the app gets the last turns again, not the whole session.
    side.close(1012);
    let mut side = server.up().await;
    let (id, args) = side.call("watchSession").await;
    assert_eq!(args["after"], 42);
    side.send(json!({"id": id, "error": {"type": "invalid_request_error", "code": "seq_ahead", "message": "Past."}}));
    let args = watched(&mut side, 3, Some(12)).await;
    assert_eq!(args, json!({"session": "cs_a", "after": 0, "last": 3}));
    assert!(matches!(session.next().await, Some(WatchItem::Restarted(_))));
    assert_eq!(started(&mut session).await, 11);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_knows_no_parts_sends_the_whole_session() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_last_part("cs_a", Seq(0), 3);
    let mut side = server.up().await;
    watched(&mut side, 1, None).await;
    assert_eq!(started(&mut session).await, 0);
}
