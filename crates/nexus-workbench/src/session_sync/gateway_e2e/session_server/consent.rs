//! Consent, upload and the move off sealed sync, then the phone's socket and list.

use serde_json::json;

use super::harness::{outcome, within};
use super::world::{World, last_seq};

/// Nothing is stored before the desktop's yes; the yes is recorded, and the desktop serves its sessions. The sealed copy
/// goes only once Gateway holds every event of it.
pub(super) async fn desktop_serves(w: &World) {
    let stored = w.setup.probe(&w.schema, &w.tenant);
    w.found.check(
        stored.rows == 0,
        "consent: nothing is stored before a yes",
        format!("{stored:?}"),
    );
    let asked = w.phone.op("consent", json!({})).await;
    w.found.check(
        asked["acceptedAt"].is_null() && asked["endToEnd"] == false,
        "consent: GET /v1/computers/consent before a yes",
        &asked,
    );
    w.desktop()
        .api
        .answer_remote_control(true, Some(crate::now_ms()))
        .await
        .expect("the desktop's yes");
    let recorded = within(15, || async {
        let record = w.as_desktop("consent").get("/v1/computers/consent").await.ok()?;
        record["acceptedAt"].as_i64()
    })
    .await;
    w.found.check(
        recorded.is_some(),
        "consent: the desktop's yes is recorded (PUT)",
        "no acceptedAt",
    );

    let sync_id = &w.hello_sync;
    let mut moved = None;
    for _ in 0..900 {
        let head = w.direct.get(&format!("/v1/threads/{sync_id}")).await;
        if matches!(outcome(&head).0, 404 | 410) {
            moved = Some(w.listed().await.and_then(|sessions| last_seq(&sessions, sync_id)));
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    w.found.check(
        moved.is_some(),
        "migration: the sealed copy goes once served",
        "it stayed for 90 s",
    );
    if let Some(held) = moved {
        w.found.check(
            held.is_some_and(|held| held >= w.sealed_last),
            "migration: the sealed copy goes only after Gateway holds all of it",
            format!("Gateway held {held:?} of {}", w.sealed_last),
        );
    }
    let events = w.events(sync_id).await;
    w.found.check(
        events
            .as_ref()
            .is_ok_and(|page| page["events"].to_string().contains("Hello")),
        "serve: the session's events are on Gateway",
        format!("{events:?}"),
    );
}

/// Enable turns on the phone's socket by itself, and the phone lists the sessions Gateway already holds.
pub(super) async fn phone_follows(w: &World) {
    let enabled = w.phone.op("enable", json!({"timeoutMs": 10_000})).await;
    w.found.check(
        enabled["live"] == true,
        "C3: /live connects on its own once Remote control is on",
        &enabled,
    );
    if enabled["live"] != true {
        // The case is recorded; a trip to the background and back opens it, so the rest can run.
        w.phone.op("foreground", json!({})).await;
        w.phone
            .op("waitState", json!({"kind": "live", "timeoutMs": 15_000}))
            .await;
    }
    let consented = w.phone.op("consent", json!({})).await;
    w.found.check(
        consented["acceptedAt"].is_i64(),
        "consent: the phone's yes is recorded (PUT)",
        &consented,
    );
    let shown = w
        .phone
        .op("listed", json!({"sessionId": w.hello_sync, "timeoutMs": 10_000}))
        .await;
    let fetched = w.phone.op("fetches", json!({})).await;
    let read_list = fetched
        .as_array()
        .expect("fetches")
        .iter()
        .any(|entry| entry["method"] == "GET" && entry["path"] == "/v1/computers/sessions");
    w.found.check(
        shown["ok"] == true && read_list,
        "C2: the phone lists existing sessions (GET /v1/computers/sessions)",
        format!("listed {}, read the list {read_list}", shown["ok"]),
    );
}
