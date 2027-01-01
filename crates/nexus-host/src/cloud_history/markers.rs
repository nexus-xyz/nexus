//! What a session Gateway owns sends while the organization's `cloudHistory` is off: each event's place, and the keys
//! that say how its turns go, with none of the session's content.
//!
//! Gateway runs such a session's turns from these keys: the input a turn is for, its start, its end and outcome, and
//! the waits that stop it. It stores no event. Every other key is left out, and so is the body of every other kind. An
//! event goes as `omittedBytes: 0`, so not even its size leaves the machine. Each event still goes, so Gateway sees
//! that a long turn moves.

use nexus_workbench::store::EventText;
use serde_json::{Map, Value, json};

/// The hello's feature of a host that sends these markers ([`wire`]) for a session Gateway owns while the
/// organization's `cloudHistory` is off.
pub const FEATURE: &str = "history-off-markers";

/// The keys an event of `kind` keeps. Each value is an id, a flag or a word from a fixed set.
fn kept(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "user" => &["inputId"],
        "turnStart" => &["turnId", "inputId"],
        "turnEnd" => &["turnId", "inputId", "status", "reason", "cut"],
        "approval" => &["requestId"],
        "approvalResolved" => &["requestId", "decision"],
        "error" | "notice" => &[],
        _ => return None,
    })
}

/// One event as a marker: its kind and the keys [`kept`] names, else its place alone.
pub(super) fn wire(event: &EventText) -> Value {
    match marker(&event.body) {
        Some(body) => json!({ "seq": event.seq, "at": event.at, "body": body.to_string() }),
        None => json!({ "seq": event.seq, "at": event.at, "omittedBytes": 0 }),
    }
}

fn marker(body: &str) -> Option<Value> {
    let event: Value = serde_json::from_str(body).ok()?;
    let kind = event["kind"].as_str()?;
    let keys = kept(kind)?;
    let mut out = Map::new();
    out.insert("kind".into(), kind.into());
    for key in keys {
        if let Some(value) = event.get(*key).filter(|value| plain(value)) {
            out.insert((*key).into(), value.clone());
        }
    }
    // A notice's kind, never its words: its type, and the prompt a sign-in wait opens.
    if kind == "notice" {
        let notice = &event["noticeKind"];
        if let Some(kind) = notice["type"].as_str() {
            let mut only = Map::new();
            only.insert("type".into(), kind.into());
            if let Some(id) = notice["requestId"].as_str() {
                only.insert("requestId".into(), id.into());
            }
            out.insert("noticeKind".into(), only.into());
        }
    }
    Some(out.into())
}

/// Whether a kept key's value is a word, a number or a flag: an object or a list may hold content.
fn plain(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(body: Value) -> Value {
        let event = EventText {
            seq: 4,
            at: 9,
            body: body.to_string(),
        };
        wire(&event)
    }

    fn body(value: &Value) -> Value {
        serde_json::from_str(value["body"].as_str().expect("a body")).expect("JSON")
    }

    #[test]
    fn a_marker_keeps_its_turn_keys_and_drops_the_content() {
        let user = sent(json!({ "kind": "user", "text": "secret plan", "inputId": "in_1", "images": ["x"] }));
        assert_eq!(body(&user), json!({ "kind": "user", "inputId": "in_1" }));
        let end = sent(json!({
            "kind": "turnEnd", "turnId": "t_1", "status": "error", "error": "the file secret.txt", "costUsd": 0.2,
            "durationMs": 7, "inputId": "in_1", "cut": false, "reason": "dropped",
        }));
        assert_eq!(
            body(&end),
            json!({ "kind": "turnEnd", "turnId": "t_1", "status": "error", "inputId": "in_1", "cut": false, "reason": "dropped" })
        );
        let wait = sent(json!({
            "kind": "notice", "text": "Sign in to Claude", "noticeKind": { "type": "signInWait", "requestId": "r_1", "agent": "claude" },
        }));
        assert_eq!(
            body(&wait),
            json!({ "kind": "notice", "noticeKind": { "type": "signInWait", "requestId": "r_1" } })
        );
        // A key that should be a word but holds an object is left out.
        let odd = sent(json!({ "kind": "turnStart", "turnId": { "text": "secret" }, "inputId": "in_2" }));
        assert_eq!(body(&odd), json!({ "kind": "turnStart", "inputId": "in_2" }));
    }

    #[test]
    fn any_other_event_goes_as_its_place_alone() {
        for other in [
            json!({ "kind": "assistant", "text": "secret answer" }),
            json!({ "kind": "tool", "input": { "command": "cat secret" } }),
            json!("not an object"),
        ] {
            assert_eq!(sent(other), json!({ "seq": 4, "at": 9, "omittedBytes": 0 }));
        }
        let broken = wire(&EventText {
            seq: 5,
            at: 9,
            body: "{".into(),
        });
        assert_eq!(broken, json!({ "seq": 5, "at": 9, "omittedBytes": 0 }));
    }
}
