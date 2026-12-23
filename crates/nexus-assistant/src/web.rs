//! A call to the agent API as nexus.inc's own server takes it. A browser never talks to the agent API itself: nexus.inc
//! adds the person's sign-in and passes the answer on as it came. Its addresses differ from the agent API's: the
//! organization is in each request, and an id is a parameter.
//!
//! Only the calls the browser app makes are here. Any other has no request, so it is never made by mistake.

use nexus_client_core::Method;
use serde_json::{Value, json};

use crate::agent::{CONVERSATIONS_PATH, WRITES_PREFIX};
use crate::pane::Call;

/// A request to nexus.inc: its method, its address, and its JSON.
pub type Request = (Method, String, Option<String>);

/// `call` as a request below `base`, where nexus.inc serves the Assistant, for the organization `org` (its slug).
pub fn request(base: &str, org: &str, call: &Call) -> Option<Request> {
    let at = |place: &str, pairs: &[(&str, &str)]| {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("org", org)
            .extend_pairs(pairs)
            .finish();
        format!("{base}{place}?{query}")
    };
    let post = |place: &str, body: Value| Some((Method::POST, format!("{base}{place}"), Some(body.to_string())));
    match call {
        Call::Ask { body } => {
            let mut body: Value = serde_json::from_str(body).ok()?;
            body.as_object_mut()?.insert("org".into(), org.into());
            post("", body)
        }
        Call::Read { path } => {
            let id = path.strip_prefix(CONVERSATIONS_PATH)?;
            Some((Method::GET, at("", &[("conversation", id)]), None))
        }
        Call::Compact { path } => {
            let id = path.strip_prefix(CONVERSATIONS_PATH)?.strip_suffix("/compact")?;
            post(
                "/conversations",
                json!({ "org": org, "conversation": id, "action": "compact" }),
            )
        }
        Call::Intro => Some((Method::GET, at("/intro", &[]), None)),
        Call::IntroSeen => post("/intro", json!({ "org": org })),
        Call::Decide { path, body } => {
            let (card, decision) = path.strip_prefix(WRITES_PREFIX)?.split_once('/')?;
            let address = at("/writes", &[("card", card), ("decision", decision)]);
            Some((Method::POST, address, Some(body.clone())))
        }
        Call::EditWrite { path, body } => {
            let card = path.strip_prefix(WRITES_PREFIX)?;
            Some((Method::PATCH, at("/writes", &[("card", card)]), Some(body.clone())))
        }
        Call::Brief => Some((Method::GET, at("/brief", &[]), None)),
        Call::KeepWatch { body } => Some((Method::POST, at("/watches", &[]), Some(body.clone()))),
        Call::Model => Some((Method::GET, at("/model", &[]), None)),
        Call::SaveModel { body } => Some((Method::PUT, at("/model", &[]), Some(body.clone()))),
        Call::Context => Some((Method::GET, at("/context", &[]), None)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_cards::{Decision, write_decision_body, write_decision_path, write_edit_path};
    use crate::pane::Pane;

    fn sent(call: &Call) -> (Method, String, Value) {
        let (method, address, body) = request("/app/api/agent", "acme & co", call).expect("a request");
        let body = body.map_or(Value::Null, |body| serde_json::from_str(&body).expect("JSON"));
        (method, address, body)
    }

    #[test]
    fn each_call_goes_where_nexus_inc_serves_it() {
        let (mut pane, read) = Pane::new(Some("c-1"));
        let (method, address, _) = sent(&read.expect("a read"));
        assert_eq!(method, Method::GET);
        assert_eq!(address, "/app/api/agent?org=acme+%26+co&conversation=c-1");

        let ask = pane.ask("Hi", web_time::Instant::now()).expect("an ask");
        let (method, address, body) = sent(&ask);
        assert_eq!((method, address.as_str()), (Method::POST, "/app/api/agent"));
        assert_eq!((&body["org"], &body["message"]), (&json!("acme & co"), &json!("Hi")));
        assert_eq!(body["conversation"], "c-1");

        let card = format!("card_{}", "b".repeat(32));
        let (method, address, body) = sent(&Call::Decide {
            path: write_decision_path(&card, Decision::Approve).expect("a card"),
            body: write_decision_body(Decision::Approve, true),
        });
        assert_eq!(method, Method::POST);
        assert_eq!(
            address,
            format!("/app/api/agent/writes?org=acme+%26+co&card={card}&decision=approve")
        );
        assert_eq!(body, json!({ "always": true }));
        let (method, address, _) = sent(&Call::EditWrite {
            path: write_edit_path(&card).expect("a card"),
            body: "{}".into(),
        });
        assert_eq!(method, Method::PATCH);
        assert!(address.ends_with(&format!("&card={card}")));

        let (_, address, body) = sent(&Call::compact("c-1").expect("a conversation"));
        assert_eq!(address, "/app/api/agent/conversations");
        assert_eq!(
            body,
            json!({ "org": "acme & co", "conversation": "c-1", "action": "compact" })
        );
        let (method, address, body) = sent(&Call::save_model("fast").expect("a model"));
        assert_eq!(
            (method, address.as_str()),
            (Method::PUT, "/app/api/agent/model?org=acme+%26+co")
        );
        assert_eq!(body, json!({ "model": "fast" }));
        assert_eq!(sent(&Call::Brief).1, "/app/api/agent/brief?org=acme+%26+co");
        let (method, address, _) = sent(&Call::KeepWatch { body: "{}".into() });
        assert_eq!(
            (method, address.as_str()),
            (Method::POST, "/app/api/agent/watches?org=acme+%26+co")
        );
        assert_eq!(sent(&Call::Context).1, "/app/api/agent/context?org=acme+%26+co");
        assert_eq!(sent(&Call::Intro).1, "/app/api/agent/intro?org=acme+%26+co");
        assert_eq!(sent(&Call::IntroSeen).2, json!({ "org": "acme & co" }));
    }

    #[test]
    fn a_call_the_browser_does_not_make_has_no_request() {
        assert!(request("/app/api/agent", "acme", &Call::Memory).is_none());
        assert!(request("/app/api/agent", "acme", &Call::Ask { body: "no".into() }).is_none());
    }
}
