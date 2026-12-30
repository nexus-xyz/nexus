//! Requests to an app, beyond the shared scenarios: who gets one, and how it ends.

use std::convert::Infallible;
use std::panic::Location;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::{sink, stream};
use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_workbench::app_socket;
use nexus_workbench::event::Decision;
use nexus_workbench::mcp_servers::{REPLY_WAIT, SECRET_TOOLS};
use nexus_workbench::ui_prompts::{UiAnswer, UiAsk};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

use super::conformance_tests::{Host, on_a_still_clock};
use super::ui::Unanswered;
use super::watch_tests::{call, host, made};
use crate::app_relay::{AppRelay, FileLocation};
use crate::server::Peer;

/// A tool of `session` asks for an app, as a scenario's `emit.ui` says.
pub(super) fn asks(host: &Host, session: &str, ui: &Value) -> JoinHandle<Result<Value, Unanswered>> {
    let text = |field: &str| ui[field].as_str().expect("a text").to_owned();
    let ask = UiAsk {
        id: text("id"),
        feature: text("feature"),
        command: text("command"),
        args: ui["args"].clone(),
        summary: text("summary"),
    };
    let wait = Duration::from_millis(ui["waitMs"].as_u64().expect("a wait"));
    let (server, session) = (host.server.clone(), session.to_owned());
    nexus_task::spawn(async move { server.hub.v2.ask(server.api.workbench(), &session, ask, wait).await })
}

fn secret(id: &str) -> Value {
    json!({"id": id, "feature": "secret", "command": "request_secret", "args": {"name": "API key"},
        "summary": "Give the agent the API key", "waitMs": 60_000})
}

#[test]
fn an_app_without_the_feature_answers_nothing() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let asked = asks(&host, "a", &secret("rq_1"));
        host.settle().await;
        let answer = call(
            &mut host,
            "answerUiRequest",
            json!({"request": "rq_1", "answer": {"value": "x"}}),
        )
        .await;
        assert_eq!(answer["error"]["code"], "feature_required", "{answer}");
        let deny = json!({"session": "a", "requestId": "rq_1", "decision": "deny", "idempotencyKey": "k"});
        let answer = call(&mut host, "answerSessionPrompt", deny).await;
        assert_eq!(answer["error"]["code"], "feature_required", "{answer}");
        assert!(!asked.is_finished());
    });
}

/// A version 1 app shows the prompt as a permission. Its "Allow" must not count as the work, and its "Deny" ends it.
#[test]
fn a_permission_answer_can_only_deny_the_request() {
    on_a_still_clock(async {
        let host = host(&["a"], json!({})).await;
        let asked = asks(&host, "a", &secret("rq_1"));
        host.settle().await;
        let api = &host.server.api;
        let answer = async |decision| api.approve("a".into(), "rq_1".into(), decision, None, None, None).await;
        assert!(answer(Decision::Allow).await.is_err());
        host.settle().await;
        assert!(!asked.is_finished());
        answer(Decision::Deny).await.expect("denied");
        assert_eq!(asked.await.expect("ended"), Err(Unanswered::Denied));
    });
}

#[test]
fn a_request_ends_when_its_agent_takes_it_back() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let asked = asks(&host, "a", &secret("rq_1"));
        host.settle().await;
        host.sessions["a"].withdraws("rq_1").expect("withdrawn");
        assert_eq!(asked.await.expect("ended"), Err(Unanswered::Ended));
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"]["prompts"], json!([]), "{now}");
    });
}

/// One app has the request at a time. When it leaves, the next one that can take it gets it.
#[test]
fn a_request_goes_on_to_the_next_app() {
    on_a_still_clock(async {
        let host = host(&["a"], json!({})).await;
        let clients = &host.server.hub.v2;
        let secret_app = || clients.joins(vec!["secret".into()]);
        let (_window, mut window_gets) = clients.joins(vec!["window".into()]);
        let (_first, mut first_gets) = secret_app();
        let (second, mut second_gets) = secret_app();
        let _asked = asks(&host, "a", &secret("rq_1"));
        host.settle().await;
        assert_eq!(second_gets.try_recv().expect("the request").id, "rq_1");
        assert!(first_gets.try_recv().is_err());
        drop(second);
        assert_eq!(first_gets.try_recv().expect("the request").id, "rq_1");
        assert!(window_gets.try_recv().is_err());
    });
}

/// The next frame, on a clock that runs. When none comes, it names the line that waits.
#[track_caller]
pub(super) fn comes(host: &mut Host) -> impl Future<Output = Value> {
    let waits = Location::caller();
    async move {
        for _ in 0..500 {
            if let Received::Frame(frame) = host.receive().await {
                return frame;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no frame came for {waits}");
    }
}

/// The app that answers a request gets the answer to its call first, and then the event that its answer made. Here the
/// call is still under way when that event is in the log.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_answer_to_a_call_comes_before_its_event() {
    let mut host = made(&["a"], json!({})).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": ["secret"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    let _asked = asks(&host, "a", &secret("rq_1"));
    assert_eq!(comes(&mut host).await["event"], "uiRequest");
    host.send(json!({"id": 1, "call": "watchSession", "args": {"session": "a", "after": 3}}))
        .await;
    assert_eq!(comes(&mut host).await["ok"]["head"], 3);
    assert_eq!(comes(&mut host).await["event"], "sessionLive");

    let agent = host.sessions.remove("a").expect("the session");
    let held = agent.holds_status();
    let answer = json!({"request": "rq_1", "answer": {"value": "x"}});
    host.send(json!({"id": 2, "call": "answerUiRequest", "args": answer}))
        .await;
    let workbench = host.server.api.workbench().clone();
    let head = || {
        workbench
            .feed_session("a", 0)
            .expect("the log")
            .expect("the session")
            .1
            .0
    };
    let stored = async {
        while head() < 4 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), stored)
        .await
        .expect("the event in the log");
    // The watch has long read the event by then. It says nothing while the call is under way.
    for _ in 0..20 {
        let early = host.receive().await;
        assert!(matches!(early, Received::Quiet), "{early:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(held);

    assert_eq!(comes(&mut host).await["id"], 2);
    let resolved = comes(&mut host).await;
    let event = &resolved["payload"]["events"][0]["event"];
    assert_eq!(event["kind"], "approvalResolved", "{resolved}");
}

/// An agent's `request_secret`, from its socket to the app and back. The value is in a file, and nowhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_secret_from_an_app_goes_to_a_file() {
    let mut host = made(&["a"], json!({})).await;
    let folder = tempfile::tempdir().expect("a folder");
    let current = || ("gw|org_1".to_owned(), "me".to_owned());
    let relay = AppRelay::bind(host.server.hub.clone(), std::sync::Arc::new(current)).expect("bound");
    relay.write_secrets_in(FileLocation::Server(folder.path().join("files")));
    relay.serves(&host.server);
    let token = relay.grant("a", "gw|org_1", "run", "me");
    let address = relay.address();

    host.connect().await;
    let hello = json!({"hello": {"protocol": 2, "token": "t", "features": ["secret"]}});
    host.send(hello).await;
    assert!(comes(&mut host).await["hello"].is_object());
    let message = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "request_secret",
        "arguments": {"name": "API key", "reason": "To deploy."}}});
    let request = json!({"token": token, "tools": SECRET_TOOLS, "message": message});
    let agent = nexus_task::spawn_blocking(move || app_socket::relay(&address, &request, REPLY_WAIT));

    let asked = comes(&mut host).await;
    assert_eq!(asked["event"], "uiRequest", "{asked}");
    assert_eq!(
        asked["payload"]["args"],
        json!({"name": "API key", "reason": "To deploy."})
    );
    let answer = json!({"request": asked["payload"]["id"], "answer": {"value": "sk-fixture"}});
    host.send(json!({"id": 1, "call": "answerUiRequest", "args": answer}))
        .await;
    let answer = comes(&mut host).await;
    assert_eq!(answer["ok"], json!({}), "{answer}");

    let reply = agent.await.expect("joined").expect("a reply");
    assert!(!reply.contains("sk-fixture"), "{reply}");
    let reply: Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let path = reply["result"]["structuredContent"]["path"].as_str().expect("a path");
    assert_eq!(std::fs::read_to_string(path).expect("the file"), "sk-fixture");
    let log = json!({"id": 2, "call": "listSessionEvents", "args": {"session": "a"}});
    host.send(log).await;
    let log = comes(&mut host).await.to_string();
    assert!(log.contains("request_secret") && !log.contains("sk-fixture"), "{log}");
}

/// With no version 1 app, an agent's window command goes to a version 2 app that offers `window`: `command` is its
/// name and `args` its fields. It waits for no running agent. Without such an app, it is refused at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_window_command_goes_to_an_app_that_offers_window() {
    use nexus_workbench::app_actions::{WindowCall, WindowCommand};
    use nexus_workbench::linked::OrchCode;
    let mut host = made(&["a"], json!({})).await;
    let current = || ("gw|org_1".to_owned(), "me".to_owned());
    let relay = AppRelay::bind(host.server.hub.clone(), Arc::new(current)).expect("bound");
    relay.serves(&host.server);
    let send = |command: WindowCommand| {
        let relay = relay.clone();
        let call = WindowCall {
            caller: "a".into(),
            command,
        };
        nexus_task::spawn_blocking(move || relay.window(call, "gw|org_1"))
    };
    let refused = send(WindowCommand::ReadInterface).await.expect("ran");
    assert_eq!(refused.map_err(|error| error.code), Err(OrchCode::UiUnavailable));

    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": ["window"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    let change = json!({"dark": {"main": "#000000"}});
    let asked = send(WindowCommand::ProposeInterface {
        change: change.clone(),
        why: "Night.".into(),
    });
    let request = comes(&mut host).await;
    assert_eq!(request["event"], "uiRequest", "{request}");
    let payload = &request["payload"];
    assert_eq!(
        (&payload["feature"], &payload["command"], &payload["session"]),
        (&json!("window"), &json!("propose_interface"), &json!("a"))
    );
    assert_eq!(payload["args"], json!({"change": change, "why": "Night."}));
    let shown = json!({"shown": true, "refusals": []});
    let answer = json!({"request": payload["id"], "answer": shown});
    host.send(json!({"id": 1, "call": "answerUiRequest", "args": answer}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));
    assert_eq!(asked.await.expect("ran"), Ok(shown));

    // The app's refusal reaches the agent in its words.
    let asked = send(WindowCommand::UndoInterface { change_id: "c1".into() });
    let request = comes(&mut host).await;
    assert_eq!(request["payload"]["command"], "undo_interface");
    assert_eq!(request["payload"]["args"], json!({"change_id": "c1"}));
    let answer = json!({"request": request["payload"]["id"], "error": "Nothing to take back."});
    host.send(json!({"id": 2, "call": "answerUiRequest", "args": answer}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));
    let failed = asked.await.expect("ran").expect_err("refused");
    assert_eq!(
        (failed.code, failed.message.as_str()),
        (OrchCode::Failed, "Nothing to take back.")
    );

    // A refusal keeps its code: as `error` text that starts with it, or as `{"error": {code, message}}`.
    for (id, closing) in [
        (3, json!({"error": "unsupported: This window has no themes."})),
        (
            4,
            json!({"answer": {"error": {"code": "unsupported", "message": "This window has no themes."}}}),
        ),
    ] {
        let asked = send(WindowCommand::ReadInterface);
        let request = comes(&mut host).await;
        assert_eq!(request["payload"]["command"], "read_interface");
        let mut answer = closing.clone();
        answer["request"] = request["payload"]["id"].clone();
        host.send(json!({"id": id, "call": "answerUiRequest", "args": answer}))
            .await;
        assert_eq!(comes(&mut host).await["ok"], json!({}));
        let refused = asked.await.expect("ran").expect_err("refused");
        assert_eq!(
            (refused.code, refused.message.as_str()),
            (OrchCode::Unsupported, "This window has no themes."),
            "{closing}"
        );
    }
}

fn browser(id: &str) -> Value {
    json!({"id": id, "feature": "browser", "command": "browser_read", "args": {}, "summary": "browser_read",
        "waitMs": 600_000})
}

/// Browser work needs no person, so it must not make the session ask for one.
#[test]
fn an_apps_own_work_leaves_the_session_at_work() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let before = call(&mut host, "getSession", json!({"session": "a"})).await;
        let asked = asks(&host, "a", &browser("rq_1"));
        host.settle().await;
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"], before["ok"]);
        assert!(!asked.is_finished());
    });
}

/// An app that connects again in time gets the work. Without one, the agent hears so long before the tool's wait ends.
#[test]
fn an_apps_own_work_waits_a_short_time_for_an_app() {
    on_a_still_clock(async {
        let host = host(&["a"], json!({})).await;
        let clients = &host.server.hub.v2;
        let asked = asks(&host, "a", &browser("rq_1"));
        tokio::time::sleep(Duration::from_secs(20)).await;
        let (app, mut gets) = clients.joins(vec!["browser".into()]);
        assert_eq!(gets.try_recv().expect("the request").id, "rq_1");
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(!asked.is_finished());
        drop(app);
        tokio::time::sleep(Duration::from_secs(25)).await;
        assert!(!asked.is_finished());
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert!(asked.is_finished());
        assert_eq!(asked.await.expect("ended"), Err(Unanswered::Unavailable));
    });
}

/// The socket of the agent of `a`, and a call of one of its browser tools.
fn browser_tools(host: &Host) -> (Arc<AppRelay>, impl Fn(&str, Value) -> JoinHandle<Value> + use<>) {
    let current = || ("gw|org_1".to_owned(), "me".to_owned());
    let relay = AppRelay::bind(host.server.hub.clone(), Arc::new(current)).expect("bound");
    relay.serves(&host.server);
    let token = relay.grant("a", "gw|org_1", "run", "me");
    let address = relay.address();
    let calls = move |name: &str, arguments: Value| {
        let message = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}});
        let request = json!({"token": token, "message": message});
        nexus_task::spawn_blocking(move || {
            let reply = app_socket::relay(&address, &request, REPLY_WAIT).expect("a reply");
            serde_json::from_str::<Value>(&reply).expect("JSON")["result"].clone()
        })
    };
    (relay, calls)
}

/// An app that got the host's hello is connected: a call that an agent makes from then on is for it. Here the host
/// has sent its hello, and does nothing more until the agent has called.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_app_gets_the_calls_from_its_hello_on() {
    let host = made(&["a"], json!({})).await;
    let (_relay, calls) = browser_tools(&host);
    let (frames, mut app) = mpsc::unbounded_channel();
    let (goes_on, held) = oneshot::channel::<()>();
    let sink = sink::unfold(Some(held), move |held, message: Message| {
        if let Message::Text(text) = message {
            let _ = frames.send(serde_json::from_str::<Value>(&text).expect("JSON"));
        }
        async move {
            if let Some(held) = held {
                let _ = held.await;
            }
            Ok::<_, Infallible>(None)
        }
    });
    let hello = json!({"hello": {"protocol": 2, "token": "t", "features": ["browser"]}});
    let source = stream::iter([Ok(Message::text(hello.to_string()))]).chain(stream::pending());
    let (_stop, stops) = watch::channel(false);
    let limits = super::limits(&host.server);
    let served = super::serve(Box::pin(sink), source, host.server.clone(), stops, Peer::Local, limits);
    let served = nexus_task::spawn(served);
    assert!(app.recv().await.expect("a frame")["hello"].is_object());

    let agent = calls("browser_open", json!({"url": "https://example.com/"}));
    let clients = &host.server.hub.v2;
    let taken = async {
        while clients.open() == 0 && !agent.is_finished() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), taken)
        .await
        .expect("the call");
    if agent.is_finished() {
        panic!("the app did not get the call: {}", agent.await.expect("joined"));
    }
    goes_on.send(()).expect("the host still serves");
    let asked = app.recv().await.expect("a frame");
    assert_eq!(asked["payload"]["command"], "browser_open", "{asked}");

    let id = asked["payload"]["id"].as_str().expect("an id");
    let workbench = host.server.api.workbench();
    assert!(workbench.close_app_work("a", id, UiAnswer::Done(json!({"title": "Example"}))));
    assert_eq!(agent.await.expect("joined")["isError"], false);
    served.abort();
}

/// An agent's browser calls, from its socket to the app and back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_app_does_an_agents_browser_calls() {
    let mut host = made(&["a"], json!({})).await;
    let (_relay, calls) = browser_tools(&host);
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": ["browser"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());

    let agent = calls("browser_open", json!({"url": "https://example.com/"}));
    let asked = comes(&mut host).await;
    // The engine's gate adds its word: no host is allowed yet, so the app answers whether the page needs one.
    let word = json!({"all": false, "hosts": [], "purchase": null});
    let expected = json!({"id": asked["payload"]["id"], "session": "a", "feature": "browser",
        "command": "browser_open", "args": {"url": "https://example.com/", "_nexus": word}});
    assert_eq!(asked["payload"], expected);
    let answer = json!({"request": asked["payload"]["id"], "answer": {"title": "Example"}});
    host.send(json!({"id": 1, "call": "answerUiRequest", "args": answer}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));
    let result = agent.await.expect("joined");
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["content"][0]["text"], r#"{"title":"Example"}"#);

    let agent = calls("browser_click", json!({"selector": "#buy"}));
    let asked = comes(&mut host).await;
    let answer = json!({"request": asked["payload"]["id"], "error": "The person did not allow control."});
    host.send(json!({"id": 2, "call": "answerUiRequest", "args": answer}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));
    let result = agent.await.expect("joined");
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        result["content"][0]["text"],
        r#"{"error":"The person did not allow control."}"#
    );

    // A name that is no browser tool never reaches the app.
    assert_eq!(calls("browser_evil", json!({})).await.expect("joined")["isError"], true);
}

async fn local_video_host() -> (Host, Arc<AppRelay>) {
    use crate::app_relay::AppTools;

    let mut host = made(&["a"], json!({})).await;
    host.signs_out();
    Arc::get_mut(&mut host.server).expect("no client yet").provision = None;
    let current = || ("org".into(), nexus_workbench::session_choice::sign_in_identity("test"));
    let relay = AppRelay::bind(host.server.hub.clone(), Arc::new(current)).expect("bound");
    relay.serves(&host.server);
    host.sessions["a"].holds_tokens();
    host.server
        .tools_host
        .as_ref()
        .expect("tools host")
        .set_app_tools(AppTools::new("nexus-host".into(), relay.clone()));
    (host, relay)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn browser_only_app_neither_lists_nor_accepts_video_tools() {
    use nexus_workbench::event::SessionAgent;
    use nexus_workbench::video_routing::NAME;

    let (mut host, relay) = local_video_host().await;
    host.connect().await;
    host.send(json!({"hello":{"protocol":2,"token":"t","features":["browser"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    let tools = host.server.app_tools().expect("session tools");
    let start = tools.launch_without_key(SessionAgent::Claude, "a", "org", "run", "test", Default::default(), &[]);
    assert!(!start.names.iter().any(|name| name == NAME));
    host.send(json!({"id":1,"call":"listSessionTools","args":{"session":"a"}}))
        .await;
    let listed = comes(&mut host).await;
    let tools = listed["ok"]["tools"].as_array().expect("tools");
    assert!(tools.iter().any(|tool| tool["name"] == "browser_open"));
    assert!(!tools.iter().any(|tool| tool["server"] == NAME));

    let token = relay.grant(
        "a",
        "org",
        "run",
        &nexus_workbench::session_choice::sign_in_identity("test"),
    );
    let request = json!({"token":token,"tools":"video","message":{"jsonrpc":"2.0","id":7,
        "method":"tools/call","params":{"name":"video_timeline","arguments":{}}}});
    let reply = nexus_task::spawn_blocking(move || app_socket::relay(&relay.address(), &request, REPLY_WAIT))
        .await
        .expect("joined")
        .expect("reply");
    assert_eq!(
        serde_json::from_str::<Value>(&reply).expect("JSON")["error"]["code"],
        -32001
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn video_launch_is_local_and_only_its_own_grant_returns_a_sheet() {
    use nexus_workbench::event::SessionAgent;
    use nexus_workbench::mcp_servers::{APP_TOKEN_VAR, LAUNCH_TOKEN_VAR};
    use nexus_workbench::video_routing::{ARG, NAME};

    let (mut host, relay) = local_video_host().await;
    let tools = host.server.app_tools().expect("session tools");
    let launch = |agent| tools.launch_without_key(agent, "a", "org", "run", "test", Default::default(), &[]);
    assert!(!launch(SessionAgent::Claude).names.iter().any(|name| name == NAME));
    host.connect().await;
    host.send(json!({"hello":{"protocol":2,"token":"t","features":["browser","video"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());

    let address = relay.address();
    let send = move |request| {
        nexus_task::spawn_blocking(move || {
            let reply = app_socket::relay(&address, &request, REPLY_WAIT).expect("reply");
            serde_json::from_str::<Value>(&reply).expect("JSON")
        })
    };
    let message = json!({"jsonrpc":"2.0","id":7,"method":"tools/call",
        "params":{"name":"video_frames","arguments":{"frames":[12,13]}}});
    for (agent, var) in [
        (SessionAgent::Claude, APP_TOKEN_VAR),
        (SessionAgent::Codex, LAUNCH_TOKEN_VAR),
    ] {
        let start = launch(agent);
        assert!(start.names.iter().any(|name| name == NAME));
        host.send(json!({"id":1,"call":"listSessionTools","args":{"session":"a"}}))
            .await;
        let listed = comes(&mut host).await;
        let video: Vec<_> = listed["ok"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter(|tool| tool["server"] == NAME)
            .collect();
        assert_eq!(video.len(), 6);
        assert!(
            video
                .iter()
                .all(|tool| tool["available"] == true && tool["requires"] == json!(["video"]))
        );
        let token = start.env.iter().find(|(k, _)| k == var).expect("launcher").1.clone();
        let launched = send(nexus_workbench::mcp_launch::request(&token, NAME))
            .await
            .expect("joined");
        assert_eq!(launched["result"]["args"], json!([ARG]));
        let credential = &launched["result"]["env"][APP_TOKEN_VAR];
        assert!(credential.is_string() && credential != &token);
        let wrong = send(json!({"token":credential,"message":message}))
            .await
            .expect("joined");
        assert_eq!(wrong["error"]["code"], -32001);
        let request = json!({"token":credential,"tools":"video","message":message});
        let action = send(request.clone());
        let asked = comes(&mut host).await;
        assert_eq!(asked["payload"]["feature"], "video");
        assert_eq!(asked["payload"]["session"], "a");
        assert_eq!(asked["payload"]["args"], json!({"frames":[12,13]}));
        let image = json!({"data":"/9j/2Q==","mimeType":"image/jpeg"});
        let answer =
            json!({"request":asked["payload"]["id"],"answer":{"text":"Intro, revision aabbccdd","image":image}});
        host.send(json!({"id":2,"call":"answerUiRequest","args":answer})).await;
        assert_eq!(comes(&mut host).await["ok"], json!({}));
        let reply = action.await.expect("joined");
        assert_eq!(reply["result"]["content"][0]["text"], "Intro, revision aabbccdd");
        assert_eq!(
            reply["result"]["content"][1],
            json!({"type":"image","mimeType":"image/jpeg","data":"/9j/2Q=="})
        );
        // The stdio relay closes just this connection on an MCP cancellation.
        use std::io::Write as _;
        let mut disconnected = std::net::TcpStream::connect(address).expect("agent connection");
        writeln!(disconnected, "{request}").expect("call");
        let waiting = comes(&mut host).await;
        drop(disconnected);
        let cancelled = comes(&mut host).await;
        assert_eq!(cancelled["payload"]["id"], waiting["payload"]["id"]);
        assert_eq!(cancelled["payload"]["command"], "video_cancel");

        let late = send(request.clone());
        let asked = comes(&mut host).await;
        relay.end_run("run");
        assert!(!relay.granted_video("a"));
        let answer = json!({"request":asked["payload"]["id"],"answer":{"text":"Late sheet","image":image}});
        host.send(json!({"id":3,"call":"answerUiRequest","args":answer})).await;
        assert_eq!(comes(&mut host).await["ok"], json!({}));
        assert_eq!(late.await.expect("joined")["error"]["code"], -32001);
        assert_eq!(send(request).await.expect("joined")["error"]["code"], -32001);
    }
    let other = relay.grant(
        "a",
        "org",
        "other",
        &nexus_workbench::session_choice::sign_in_identity("test"),
    );
    let denied = send(json!({"token":other,"tools":"video","message":message}))
        .await
        .expect("joined");
    assert_eq!(denied["error"]["code"], -32001);
}

#[tokio::test]
async fn cloud_never_accepts_a_video_offer() {
    let mut host = made(&["a"], json!({})).await;
    host.connect().await;
    host.send(json!({"hello":{"protocol":2,"token":"t","features":["browser","video"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    assert!(host.server.hub.v2.offers(&"browser".into()));
    assert!(!host.server.hub.v2.offers(&"video".into()));
}

#[test]
fn video_withdrawal_reaches_only_the_app_that_owns_the_request() {
    on_a_still_clock(async {
        let host = made(&["a"], json!({})).await;
        let clients = &host.server.hub.v2;
        let (_owner, mut requests) = clients.joins(vec!["video".into()]);
        let ask = json!({"id":"rq_video","feature":"video","command":"video_export",
            "args":{},"summary":"Export","waitMs":45000});
        let waiting = asks(&host, "a", &ask);
        host.settle().await;
        assert_eq!(requests.try_recv().expect("request").command, "video_export");
        let (_another, mut other) = clients.joins(vec!["video".into()]);
        waiting.abort();
        assert!(waiting.await.expect_err("withdrawn").is_cancelled());
        let cancel = requests.try_recv().expect("cancellation");
        assert_eq!(cancel.command, "video_cancel");
        assert_eq!(cancel.id, "rq_video");
        assert_eq!(cancel.session.as_deref(), Some("a"));
        assert!(other.try_recv().is_err());
        assert_eq!(clients.open(), 0);
    });
}
