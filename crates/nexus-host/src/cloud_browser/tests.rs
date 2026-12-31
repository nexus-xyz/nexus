//! The machine's browser against a fake DevTools endpoint on loopback: no browser starts and nothing leaves the test.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::{SinkExt, StreamExt};
use nexus_workbench::browser_routing::gate;
use nexus_workbench::browser_routing::machine::{EVENT, Tabs};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::launch::{Launch, Launched, program};
use super::*;

/// The calls the fake browser took: method and, for `Runtime.evaluate`, the page call it made.
type Calls = Arc<Mutex<Vec<String>>>;

/// A fake browser: answers the DevTools calls the host makes, and says when pages open and load.
async fn fake_browser(calls: Calls) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("address").port();
    nexus_task::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let calls = calls.clone();
            nexus_task::spawn(async move {
                let Ok(socket) = tokio_tungstenite::accept_async(stream).await else {
                    return;
                };
                let (mut sink, mut source) = socket.split();
                let mut next_target = 0;
                // A dialog stops its page: the click's answer comes only after the dialog's.
                let mut stopped: Vec<Value> = Vec::new();
                let (mut loaded_down, mut failed) = (false, false);
                while let Some(Ok(message)) = source.next().await {
                    let Ok(call) = serde_json::from_str::<Value>(message.to_text().unwrap_or_default()) else {
                        continue;
                    };
                    let (mut replies, label) = reply(&call, &mut next_target);
                    // The first load of this address fails: the tab keeps it, over the browser's error page.
                    if label == "navigate https://down.example.com/" {
                        failed = !loaded_down;
                        loaded_down = true;
                        if failed && let Some(answer) = replies.last_mut() {
                            answer["result"]["errorText"] = json!("net::ERR_CONNECTION_REFUSED");
                        }
                    } else if label == "Page.getFrameTree"
                        && failed
                        && let Some(answer) = replies.last_mut()
                    {
                        answer["result"] = json!({"frameTree": {"frame": {
                            "url": "chrome-error://chromewebdata/",
                            "unreachableUrl": "https://down.example.com/",
                        }}});
                    }
                    if label == "page click(\"#delete\")" {
                        stopped = std::mem::take(&mut replies);
                        replies.push(json!({
                            "method": "Page.javascriptDialogOpening",
                            "params": {"type": "confirm", "message": "Delete the mug?"},
                            "sessionId": call["sessionId"],
                        }));
                    } else if label.starts_with("Page.handleJavaScriptDialog") {
                        replies.append(&mut stopped);
                    }
                    calls.lock().expect("calls").push(label);
                    for reply in replies {
                        if sink.send(Message::text(reply.to_string())).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    port
}

/// The page call inside a page script's expression, such as `read()` or `describe("#q")`.
fn page_call(expression: &str) -> Option<String> {
    let start = expression.find("value: (window.__nxPreview")? + "value: (window.__nxPreview".len();
    let rest = &expression[start..];
    let rest = rest.strip_prefix("?.").or_else(|| rest.strip_prefix('.'))?;
    let end = rest.find(") }; }")?;
    Some(rest[..end].to_string())
}

fn script_value(value: Value) -> Value {
    json!({"result": {"type": "string", "value": json!({"value": value}).to_string()}})
}

/// The fake's events and answer for one call, and the label the test reads.
fn reply(call: &Value, next_target: &mut u32) -> (Vec<Value>, String) {
    let id = &call["id"];
    let method = call["method"].as_str().unwrap_or_default();
    let session = call["sessionId"].as_str().unwrap_or_default().to_string();
    let target = session.strip_prefix("S-").unwrap_or_default().to_string();
    let event = |method: &str, params: Value| json!({"method": method, "params": params, "sessionId": session});
    let page =
        |target: &str, url: &str, title: &str| json!({"targetId": target, "type": "page", "url": url, "title": title});
    let mut events = Vec::new();
    let mut label = method.to_string();
    let result = match method {
        "Target.setDiscoverTargets" => {
            events.push(
                json!({"method": "Target.targetCreated", "params": {"targetInfo": page("P0", "about:blank", "")}}),
            );
            json!({})
        }
        "Target.createTarget" => {
            *next_target += 1;
            let made = format!("P{next_target}");
            events.push(
                json!({"method": "Target.targetCreated", "params": {"targetInfo": page(&made, "about:blank", "")}}),
            );
            json!({"targetId": made})
        }
        "Target.attachToTarget" => {
            json!({"sessionId": format!("S-{}", call["params"]["targetId"].as_str().unwrap_or_default())})
        }
        "Page.navigate" => {
            let url = call["params"]["url"].as_str().unwrap_or_default();
            label = format!("navigate {url}");
            events.push(event("Page.frameStartedLoading", json!({"frameId": target})));
            events.push(
                json!({"method": "Target.targetInfoChanged", "params": {"targetInfo": page(&target, url, "Shop")}}),
            );
            events.push(event("Page.frameStoppedLoading", json!({"frameId": target})));
            json!({"frameId": target, "loaderId": "L1"})
        }
        "Page.captureScreenshot" => {
            label = format!("capture {}", call["params"]["format"].as_str().unwrap_or_default());
            json!({"data": "iVBORw=="})
        }
        "Page.handleJavaScriptDialog" => {
            label = format!("{method} {}", call["params"]["accept"]);
            json!({})
        }
        "Runtime.evaluate" => {
            let expression = call["params"]["expression"].as_str().unwrap_or_default();
            if expression == "document.readyState" {
                json!({"result": {"type": "string", "value": "complete"}})
            } else {
                let called = page_call(expression).unwrap_or_default();
                label = format!("page {called}");
                let value = if called.starts_with("read()") {
                    json!({"title": "Shop", "text": "Mugs", "elements": []})
                } else if called.starts_with("describe(") {
                    if called.contains("password") {
                        json!({"type": "password"})
                    } else {
                        json!({"type": "text", "name": "q"})
                    }
                } else if called.starts_with("words(") {
                    json!(if called.contains("buy") { "Buy now" } else { "Next" })
                } else if called.starts_with("info()") {
                    json!({"logs": ["ready"]})
                } else {
                    json!("Done")
                };
                script_value(value)
            }
        }
        _ => json!({}),
    };
    let mut replies = events;
    replies.push(json!({"id": id, "result": result}));
    (replies, label)
}

/// Starts no browser: hands out the fake's address.
struct Fake(u16);

impl Launch for Fake {
    fn launch(&self, _profile: PathBuf) -> BoxFuture<'static, Result<Launched, String>> {
        let url = format!("ws://127.0.0.1:{}/devtools/browser/fake", self.0);
        Box::pin(async move {
            Ok(Launched {
                devtools: super::devtools::Devtools::connect(&url).await?,
                process: None,
            })
        })
    }
}

async fn browsers() -> (Arc<Browsers>, Calls, Hub, PathBuf) {
    browsers_at_most(MIN_BROWSERS).await
}

async fn browsers_at_most(most: usize) -> (Arc<Browsers>, Calls, Hub, PathBuf) {
    let calls = Calls::default();
    let port = fake_browser(calls.clone()).await;
    let hub = Hub::new();
    let dir = std::env::temp_dir().join(format!("nh-browser-{}-{}", std::process::id(), port));
    (
        Browsers::with_launcher(hub.clone(), dir.clone(), Arc::new(Fake(port)), most),
        calls,
        hub,
        dir,
    )
}

/// A call as Nexus's gate sends it in Full access: every site allowed, and the purchase check of a click.
async fn tool(browsers: &Browsers, thread: &str, name: &str, mut arguments: Value) -> Value {
    let purchase = match name {
        "browser_click" => json!("unsaid"),
        "browser_type" => json!("no"),
        _ => Value::Null,
    };
    arguments[gate::GATE_FIELD] = json!({"all": true, "hosts": [], "purchase": purchase});
    raw_tool(browsers, thread, name, arguments).await
}

/// A call as it comes, with no gate's word unless `arguments` has one.
async fn raw_tool(browsers: &Browsers, thread: &str, name: &str, arguments: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                         "params": {"name": name, "arguments": arguments}});
    browsers.answer_async(thread, &message).await["result"].clone()
}

fn text(result: &Value) -> Value {
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap_or_default()).unwrap_or(Value::Null)
}

#[tokio::test]
async fn the_agents_calls_drive_the_machines_browser_and_the_app_hears_its_tabs() {
    let before = first_seq();
    let (browsers, calls, hub, dir) = browsers().await;
    let mut pushes = hub.subscribe();
    let listed = browsers
        .answer_async("t1", &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .await;
    assert_eq!(
        listed["result"]["tools"].as_array().map(Vec::len),
        Some(12),
        "the app's tools"
    );

    let opened = tool(
        &browsers,
        "t1",
        "browser_open",
        json!({"url": "https://shop.example.com/"}),
    )
    .await;
    assert_eq!(opened["isError"], false, "{opened}");
    assert_eq!(text(&opened)["tab"], "t1", "the browser's first tab");
    let push: Value = serde_json::from_str(&pushes.recv().await.expect("a push")).expect("json");
    assert_eq!(push["event"], EVENT);
    let tabs: Tabs = serde_json::from_value(push["payload"].clone()).expect("tabs");
    assert_eq!((tabs.thread.as_str(), tabs.active.as_deref()), ("t1", Some("t1")));
    assert_eq!(tabs.tabs[0].url, "https://shop.example.com/");
    assert_eq!(tabs.tabs[0].title, "Shop");
    assert!(
        before > 0 && tabs.seq > before,
        "a restarted host numbers above the last one"
    );

    let read = text(&tool(&browsers, "t1", "browser_read", json!({})).await);
    assert_eq!(
        (read["title"].as_str(), read["url"].as_str()),
        (Some("Shop"), Some("https://shop.example.com/"))
    );
    let shot = tool(&browsers, "t1", "browser_screenshot", json!({})).await;
    assert_eq!(shot["content"][0]["type"], "image");
    assert_eq!(shot["content"][1]["text"], json!({"tab": "t1"}).to_string());
    let console = text(&tool(&browsers, "t1", "browser_console", json!({})).await);
    assert_eq!(console, json!({"tab": "t1", "logs": ["ready"]}));
    let typed = tool(
        &browsers,
        "t1",
        "browser_type",
        json!({"selector": "#q", "text": "mug"}),
    )
    .await;
    assert_eq!(typed["isError"], false, "{typed}");
    let new = text(
        &tool(
            &browsers,
            "t1",
            "browser_new_tab",
            json!({"url": "https://docs.example.com/"}),
        )
        .await,
    );
    assert_eq!(new["tab"], "t2");
    let listed = text(&tool(&browsers, "t1", "browser_tabs", json!({})).await);
    assert_eq!(listed["active"], "t2");
    assert_eq!(listed["tabs"].as_array().map(Vec::len), Some(2));

    // A page that the agent already shows keeps its state: no second navigation.
    tool(
        &browsers,
        "t1",
        "browser_open",
        json!({"url": "https://docs.example.com/", "tab": "t2"}),
    )
    .await;
    let navigations = calls
        .lock()
        .expect("calls")
        .iter()
        .filter(|call| call.starts_with("navigate"))
        .count();
    assert_eq!(navigations, 2);

    // The app's frame: a JPEG of the active tab.
    let frame = browsers.frame(json!({"thread": "t1"})).await.expect("a frame");
    assert_eq!(
        (frame["tab"].as_str(), frame["mediaType"].as_str()),
        (Some("t2"), Some("image/jpeg"))
    );
    assert!(calls.lock().expect("calls").iter().any(|call| call == "capture jpeg"));
    assert!(
        browsers.frame(json!({"thread": "t9"})).await.is_err(),
        "no browser for that session"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_full_browser_closes_its_oldest_tab_for_a_new_one() {
    let (browsers, calls, _hub, dir) = browsers().await;
    let url = json!({"url": "https://docs.example.com/"});
    tool(&browsers, "t1", "browser_open", url.clone()).await;
    for _ in 1..super::machine::MAX_TABS {
        let new = tool(&browsers, "t1", "browser_new_tab", url.clone()).await;
        assert_eq!(new["isError"], false, "{new}");
    }
    assert!(
        !calls
            .lock()
            .expect("calls")
            .iter()
            .any(|call| call == "Target.closeTarget")
    );
    let new = tool(&browsers, "t1", "browser_new_tab", url.clone()).await;
    assert_eq!(new["isError"], false, "a full browser still opens a tab: {new}");
    let listed = text(&tool(&browsers, "t1", "browser_tabs", json!({})).await);
    let ids: Vec<&str> = listed["tabs"]
        .as_array()
        .expect("tabs")
        .iter()
        .filter_map(|tab| tab["tab"].as_str())
        .collect();
    assert_eq!(ids.len(), super::machine::MAX_TABS);
    assert!(!ids.contains(&"t1"), "the oldest tab closed");
    assert_eq!(listed["active"], text(&new)["tab"], "the new tab is active");
    assert!(
        calls
            .lock()
            .expect("calls")
            .iter()
            .any(|call| call == "Target.closeTarget")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_secret_field_is_refused_on_the_machine_and_a_buy_click_needs_the_agent_to_say() {
    let (browsers, calls, _hub, dir) = browsers().await;
    tool(
        &browsers,
        "t1",
        "browser_open",
        json!({"url": "https://shop.example.com/"}),
    )
    .await;
    let secret = tool(
        &browsers,
        "t1",
        "browser_type",
        json!({"selector": "#password", "text": "fake"}),
    )
    .await;
    assert_eq!(secret["isError"], true);
    let said = text(&secret)["error"].as_str().unwrap_or_default().to_string();
    assert!(said.contains("a password") && said.contains("no window"), "{said}");
    // A control that says "Buy" is refused until the agent says whether it is a purchase.
    let unsaid = tool(&browsers, "t1", "browser_click", json!({"selector": "#buy"})).await;
    assert_eq!(unsaid["isError"], true);
    assert_eq!(
        text(&unsaid)["error"],
        nexus_workbench::browser_routing::purchase::UNSAID
    );
    let mut said = json!({"selector": "#buy"});
    said[gate::GATE_FIELD] = json!({"all": true, "hosts": [], "purchase": "no"});
    let bought = raw_tool(&browsers, "t1", "browser_click", said).await;
    assert_eq!(bought["isError"], false, "{bought}");
    let calls = calls.lock().expect("calls").clone();
    assert!(!calls.iter().any(|call| call.starts_with("page type(")), "{calls:?}");
    assert_eq!(
        calls.iter().filter(|call| call.starts_with("page click(")).count(),
        1,
        "{calls:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A dialog stops its page. Nexus answers no, the click ends, its answer names the dialog, and the tab still works.
#[tokio::test]
async fn a_dialog_is_answered_and_the_agent_hears_of_it() {
    let (browsers, calls, _hub, dir) = browsers().await;
    let url = json!({"url": "https://shop.example.com/"});
    tool(&browsers, "t1", "browser_open", url).await;
    let clicked = tool(&browsers, "t1", "browser_click", json!({"selector": "#delete"})).await;
    assert_eq!(clicked["isError"], false, "{clicked}");
    assert_eq!(
        text(&clicked)["dialogs"],
        json!([{"tab": "t1", "type": "confirm", "message": "Delete the mug?", "answer": "dismissed"}])
    );
    let read = tool(&browsers, "t1", "browser_read", json!({})).await;
    assert_eq!(read["isError"], false, "{read}");
    assert_eq!(text(&read)["title"], "Shop");
    assert!(text(&read)["dialogs"].is_null(), "named once: {read}");
    let calls = calls.lock().expect("calls").clone();
    assert!(
        calls.iter().any(|call| call == "Page.handleJavaScriptDialog false"),
        "{calls:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A tab keeps the address that failed to load, over the browser's error page. The same `browser_open` loads it again.
/// Once it loaded, the page stays.
#[tokio::test]
async fn an_address_that_failed_to_load_is_loaded_again() {
    let (browsers, calls, _hub, dir) = browsers().await;
    let url = json!({"url": "https://down.example.com/"});
    let refused = tool(&browsers, "t1", "browser_open", url.clone()).await;
    assert_eq!(refused["isError"], true, "{refused}");
    for _ in 0..2 {
        let opened = tool(&browsers, "t1", "browser_open", url.clone()).await;
        assert_eq!(opened["isError"], false, "{opened}");
    }
    let calls = calls.lock().expect("calls").clone();
    let loads = calls.iter().filter(|call| call.starts_with("navigate")).count();
    assert_eq!(loads, 2, "{calls:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn calls_without_a_tab_and_addresses_the_app_refuses_are_refused() {
    let (browsers, _calls, _hub, dir) = browsers().await;
    for (name, arguments) in [
        ("browser_open", json!({"url": "file:///etc/passwd"})),
        (
            "browser_open",
            json!({"url": format!("https://{}@example.com/", ["fake", "fake"].join(":"))}),
        ),
        ("browser_read", json!({"tab": "t7"})),
    ] {
        let refused = tool(&browsers, "t1", name, arguments.clone()).await;
        assert_eq!(refused["isError"], true, "{name} {arguments}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn at_most_three_browsers_run_and_the_one_idle_longest_closes() {
    let (browsers, _calls, hub, dir) = browsers().await;
    for thread in ["a", "b", "c"] {
        tool(&browsers, thread, "browser_tabs", json!({})).await;
    }
    let mut pushes = hub.subscribe();
    tool(&browsers, "d", "browser_tabs", json!({})).await;
    let closed: Value = serde_json::from_str(&pushes.recv().await.expect("a push")).expect("json");
    assert_eq!(closed["payload"]["thread"], "a", "the oldest closed first");
    assert_eq!(closed["payload"]["tabs"], json!([]));
    let running = lock(&browsers.slots)
        .values()
        .filter(|slot| lock(&slot.machine).is_some())
        .count();
    assert_eq!(running, MIN_BROWSERS);
    // Each browser that runs keeps the machine awake.
    let mut held: Vec<String> = browsers.claims().into_iter().map(|claim| claim.thread).collect();
    held.sort();
    assert_eq!(held, ["b", "c", "d"]);
    assert!(
        browsers
            .claims()
            .iter()
            .all(|claim| claim.work == nexus_workbench::lease::Work::Browser)
    );
    // Idle ones close; the next call starts its browser again.
    browsers.close_idle(Duration::ZERO).await;
    assert!(lock(&browsers.slots).values().all(|slot| lock(&slot.machine).is_none()));
    assert!(browsers.claims().is_empty(), "a closed browser holds nothing");
    let listed = text(&tool(&browsers, "a", "browser_tabs", json!({})).await);
    assert_eq!(listed["tabs"].as_array().map(Vec::len), Some(1));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_fourth_browser_waits_for_a_busy_one_to_become_idle() {
    let (browsers, _calls, _hub, dir) = browsers().await;
    let mut acting = Vec::new();
    for thread in ["a", "b", "c"] {
        tool(&browsers, thread, "browser_tabs", json!({})).await;
        acting.push(browsers.slot(thread));
    }
    let mut held = Vec::new();
    for slot in &acting {
        held.push(slot.acting.lock().await);
    }
    // Every browser acts: a call of another session is refused only after the wait.
    tokio::time::pause();
    let refused = tool(&browsers, "d", "browser_tabs", json!({})).await;
    tokio::time::resume();
    assert_eq!(refused["isError"], true, "{refused}");
    // One action ends while two other sessions wait: each gets a browser in turn, and no more than the most run.
    let end = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        held.clear();
    };
    let (d, e, ()) = tokio::join!(
        tool(&browsers, "d", "browser_tabs", json!({})),
        tool(&browsers, "e", "browser_tabs", json!({})),
        end
    );
    for result in [&d, &e] {
        assert_eq!(result["isError"], false, "{result}");
    }
    let running = lock(&browsers.slots)
        .values()
        .filter(|slot| lock(&slot.machine).is_some())
        .count();
    assert_eq!(running, MIN_BROWSERS);
    let _ = std::fs::remove_dir_all(dir);
}

/// A 32 GB machine runs a browser per 2 GB: four sessions' browsers run together, and none closes for another.
#[tokio::test]
async fn a_machine_with_more_memory_runs_more_browsers_at_once() {
    let most = most_browsers(Some(32 * 1024 * 1024));
    assert_eq!(most, 16);
    let (browsers, _calls, hub, dir) = browsers_at_most(most).await;
    let mut pushes = hub.subscribe();
    for thread in ["a", "b", "c", "d"] {
        tool(&browsers, thread, "browser_tabs", json!({})).await;
    }
    let mut closed = Vec::new();
    while let Ok(Ok(push)) = tokio::time::timeout(Duration::from_millis(100), pushes.recv()).await {
        let push: Value = serde_json::from_str(&push).expect("json");
        if push["payload"]["tabs"] == json!([]) {
            closed.push(push["payload"]["thread"].clone());
        }
    }
    assert_eq!(closed, Vec::<Value>::new(), "no browser closed for another");
    let running = lock(&browsers.slots)
        .values()
        .filter(|slot| lock(&slot.machine).is_some())
        .count();
    assert_eq!(running, 4);
    // A small machine, or one whose memory cannot be read, still runs three.
    assert_eq!(most_browsers(Some(4 * 1024 * 1024)), MIN_BROWSERS);
    assert_eq!(most_browsers(None), MIN_BROWSERS);
    let _ = std::fs::remove_dir_all(dir);
}

/// A workbench with the running session `thread` in `mode`, whose gate the machine's browser goes through.
fn gate_with(
    browsers: &Browsers,
    hub: &Hub,
    root: &std::path::Path,
    thread: &str,
    mode: &str,
) -> (nexus_workbench::Workbench, nexus_workbench::core_test::PlayedSession) {
    use nexus_workbench::core_test::Facts;
    let host = Arc::new(crate::gateway::HeadlessHost::new(
        None,
        root.to_path_buf(),
        hub.clone(),
        nexus_workbench::process::Shell::sh(),
        false,
        nexus_workbench::provider::LocalProvidersOptIn::Disabled,
    ));
    let config = nexus_workbench::Config {
        scope: "gw|acme".into(),
        ..nexus_workbench::Config::default()
    };
    let store = nexus_workbench::store::Store::in_memory().expect("store");
    let workbench = nexus_workbench::Workbench::new(store, host, config).expect("workbench");
    let mut summary = serde_json::Map::new();
    summary.insert("permissionMode".into(), json!(mode));
    let facts = Facts {
        id: thread.into(),
        title: "Shop".into(),
        scope: "gw|acme".into(),
        folder: root.to_path_buf(),
        summary,
        ..Facts::default()
    };
    let turn = serde_json::from_value(json!({"kind": "turnStart", "turnId": "tu_1"})).expect("an event");
    let session = workbench.play_session(&facts, &[turn]).expect("a session");
    browsers.gated_by(workbench.clone());
    (workbench, session)
}

/// The id of the approval open in session `thread`, once there is one.
async fn open_approval(workbench: &nexus_workbench::Workbench, thread: &str) -> (String, Value) {
    for _ in 0..500 {
        let events = workbench.events(thread, 0).expect("the log");
        let open = events.iter().rev().find_map(|stored| {
            let event = serde_json::to_value(&stored.event).ok()?;
            (event["kind"] == "approval").then_some(event)
        });
        if let Some(event) = open {
            return (event["requestId"].as_str().unwrap_or_default().to_owned(), event);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no approval in {thread}");
}

#[tokio::test]
async fn the_machine_reads_and_drives_no_page_whose_host_has_no_yes() {
    let (browsers, calls, _hub, dir) = browsers().await;
    let none = json!({"all": false, "hosts": [], "purchase": null});
    let mut open = json!({"url": "https://shop.example.com/"});
    open[gate::GATE_FIELD] = none.clone();
    let asked = text(&raw_tool(&browsers, "t1", "browser_open", open.clone()).await);
    assert_eq!(asked[gate::REPLY_FIELD], "site");
    assert_eq!(asked["done"], false);
    assert!(
        !calls
            .lock()
            .expect("calls")
            .iter()
            .any(|call| call.starts_with("navigate")),
        "nothing opened"
    );
    open[gate::GATE_FIELD]["hosts"] = json!(["shop.example.com"]);
    let opened = text(&raw_tool(&browsers, "t1", "browser_open", open).await);
    assert_eq!(opened["tab"], "t1", "{opened}");
    // Without the host's yes, the page is not read, and the tabs show its host alone.
    let mut read = json!({});
    read[gate::GATE_FIELD] = none.clone();
    let refused = text(&raw_tool(&browsers, "t1", "browser_read", read.clone()).await);
    assert_eq!(refused[gate::REPLY_FIELD], "site");
    assert_eq!(refused["url"], "https://shop.example.com/");
    let tabs = text(&raw_tool(&browsers, "t1", "browser_tabs", read).await);
    assert_eq!(tabs["tabs"][0]["url"], "shop.example.com");
    assert_eq!(tabs["tabs"][0]["title"], "");
    assert_eq!(tabs["tabs"][0]["agentAllowed"], false);
    // A call that no gate checked is refused.
    let unchecked = raw_tool(&browsers, "t1", "browser_read", json!({})).await;
    assert_eq!(text(&unchecked)["error"], gate::UNCHECKED);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_machine_confirms_a_purchase_on_the_same_control_only() {
    let (browsers, calls, _hub, dir) = browsers().await;
    tool(
        &browsers,
        "t1",
        "browser_open",
        json!({"url": "https://shop.example.com/"}),
    )
    .await;
    let with = |purchase: Value| {
        let mut args = json!({"selector": "#buy", "purchase": true});
        args[gate::GATE_FIELD] = json!({"all": true, "hosts": [], "purchase": purchase});
        args
    };
    let check = text(&raw_tool(&browsers, "t1", "browser_click", with(json!("check"))).await);
    assert_eq!(check[gate::REPLY_FIELD], "purchase");
    let control = check["control"].as_str().expect("the control").to_owned();
    assert!(control.contains("Buy now"), "{control}");
    let clicks = || {
        calls
            .lock()
            .expect("calls")
            .iter()
            .filter(|call| call.starts_with("page click("))
            .count()
    };
    assert_eq!(clicks(), 0, "nothing clicked before the yes");
    let changed = raw_tool(
        &browsers,
        "t1",
        "browser_click",
        with(json!({"confirmed": "Buy 10 | #buy | x"})),
    )
    .await;
    assert_eq!(text(&changed)["error"], gate::CHANGED);
    assert_eq!(clicks(), 0);
    let bought = raw_tool(&browsers, "t1", "browser_click", with(json!({"confirmed": control}))).await;
    assert_eq!(bought["isError"], false, "{bought}");
    assert_eq!(clicks(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// The machine's browser goes through Nexus's gate in the engine: in Manual, a new site waits for the person's yes,
/// which any app gives as an ordinary approval.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_machines_browser_asks_the_person_through_the_engine() {
    use nexus_workbench::event::Decision;
    let root = tempfile::tempdir().expect("a folder");
    let (browsers, calls, hub, dir) = browsers().await;
    let (workbench, _session) = gate_with(&browsers, &hub, root.path(), "t1", "default");
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                         "params": {"name": "browser_open", "arguments": {"url": "https://shop.example.com/"}}});
    let call = browsers.answer_async("t1", &message);
    let answer = async {
        let (request, approval) = open_approval(&workbench, "t1").await;
        assert_eq!(approval["tool"], "mcp__nexus_browser__browser_open");
        assert!(
            approval["description"]
                .as_str()
                .unwrap_or_default()
                .contains("example.com"),
            "{approval}"
        );
        assert!(
            !calls
                .lock()
                .expect("calls")
                .iter()
                .any(|call| call.starts_with("navigate")),
            "nothing opened before the yes"
        );
        workbench
            .approve("t1", &request, Decision::Allow, None, None, None)
            .expect("the answer");
    };
    let (reply, ()) = tokio::join!(call, answer);
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(text(&reply["result"])["tab"], "t1");
    let _ = std::fs::remove_dir_all(dir);
}

/// On a cloud machine the relay answers a browser call on the machine: the app hears no call, only the tabs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cloud_relay_runs_browser_calls_on_the_machine_not_in_the_app() {
    use nexus_workbench::app_socket::{self, CALL_EVENT};
    let root = tempfile::tempdir().expect("a folder");
    let (browsers, _calls, hub, dir) = browsers().await;
    let (_workbench, _session) = gate_with(&browsers, &hub, root.path(), "t1", "bypassPermissions");
    let mut pushes = hub.subscribe();
    let relay = crate::app_relay::AppRelay::bind(hub, Arc::new(|| ("gw|acme".into(), "me".into()))).expect("bind");
    relay.browse_here(browsers);
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");
    let address = relay.address();
    let reply = nexus_task::spawn_blocking(move || {
        let request = json!({"token": token, "message": {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "browser_open", "arguments": {"url": "https://shop.example.com/"}}}});
        app_socket::relay(&address, &request, Duration::from_secs(20)).expect("a reply")
    })
    .await
    .expect("the caller");
    let reply: Value = serde_json::from_str(reply.trim()).expect("json");
    assert_eq!(reply["id"], 4);
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let push: Value = serde_json::from_str(&pushes.recv().await.expect("a push")).expect("json");
    assert_eq!(push["event"], EVENT, "the tabs, not a call for the app");
    assert_ne!(push["event"], CALL_EVENT);
    assert_eq!(push["payload"]["thread"], "t1");
    // Other tools still go to the app: with none connected, they say so at once.
    drop(pushes);
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");
    let reply = nexus_task::spawn_blocking(move || {
        let request = json!({"token": token, "tools": nexus_workbench::mcp_servers::PULL_REQUEST_TOOLS,
            "message": {"jsonrpc": "2.0", "id": 5}});
        app_socket::relay(&address, &request, Duration::from_secs(20)).expect("a reply")
    })
    .await
    .expect("the caller");
    assert!(reply.contains("no Nexus app is connected"), "{reply}");
    relay.close();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_browser_is_found_in_the_image_and_its_port_read() {
    let home = std::env::temp_dir().join(format!("nh-browser-home-{}", std::process::id()));
    let build = home.join(".nexus/browsers/chromium-1234/chrome-linux64");
    std::fs::create_dir_all(&build).expect("dirs");
    std::fs::write(build.join("chrome"), "").expect("file");
    assert_eq!(program(None, "".into(), Vec::new(), &home), Some(build.join("chrome")));
    // Chrome on the path wins over Playwright's.
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::write(bin.join("google-chrome"), "").expect("file");
    assert_eq!(
        program(None, bin.clone().into_os_string(), Vec::new(), &home),
        Some(bin.join("google-chrome"))
    );
    // The variable wins over both, when it names a file.
    assert_eq!(
        program(
            Some(build.join("chrome")),
            bin.clone().into_os_string(),
            Vec::new(),
            &home
        ),
        Some(build.join("chrome"))
    );
    assert_eq!(program(None, "".into(), Vec::new(), &home.join("none")), None);
    // A Mac's or Windows's Chrome is on no `PATH`.
    assert_eq!(
        program(
            None,
            "".into(),
            vec![home.join("absent"), build.join("chrome")],
            &home.join("none")
        ),
        Some(build.join("chrome"))
    );
    let _ = std::fs::remove_dir_all(&home);

    assert!(super::devtools::loopback("ws://127.0.0.1:9222/devtools/browser/x").is_ok());
    for url in [
        "ws://example.com:9222/x",
        "wss://127.0.0.1:9222/x",
        "ws://10.0.0.2:9222/x",
    ] {
        assert!(super::devtools::loopback(url).is_err(), "{url}");
    }
    let flags = super::launch::arguments(std::path::Path::new("/tmp/p"));
    assert!(flags.contains(&"--headless=new".to_string()));
    assert!(flags.contains(&"--remote-debugging-pipe".to_string()));
    assert!(
        !flags
            .iter()
            .any(|flag| flag.contains("remote-debugging-port") || flag.contains("remote-debugging-address")),
        "the browser opens no port"
    );
    assert!(
        !flags.iter().any(|flag| flag.contains("no-sandbox")),
        "the sandbox stays on"
    );
}

/// A stand-in for Chromium: it answers each call on the pipes Chromium uses, and stops when they close.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_browser_is_reached_over_its_pipes() {
    let home = tempfile::tempdir().expect("a folder");
    let program = home.path().join("chrome");
    nexus_workbench::process::write_fake_script(
        &program,
        r#"#!/usr/bin/env python3
import json, os
rest = b""
while True:
    part = os.read(3, 65536)
    if not part:
        break
    rest += part
    while b"\0" in rest:
        call, rest = rest.split(b"\0", 1)
        call = json.loads(call)
        os.write(4, json.dumps({"method": "Seen", "params": call["method"]}).encode() + b"\0")
        result = {"text": "\u00e9" * 200000}
        reply = json.dumps({"id": call["id"], "result": result}).encode() + b"\0"
        while reply:
            reply = reply[os.write(4, reply):]
"#,
    );
    let (mut process, devtools) = super::launch::start(&program, home.path()).expect("a process");
    let devtools = super::launch::ready(devtools).await.expect("ready");
    let mut events = devtools.events();
    let result = devtools.call(None, "Page.enable", json!({})).await.expect("an answer");
    assert_eq!(result["text"].as_str().map(|text| text.chars().count()), Some(200_000));
    assert_eq!(events.recv().await.expect("an event")["params"], "Page.enable");
    drop(devtools);
    let ended = tokio::time::timeout(std::time::Duration::from_secs(10), process.wait()).await;
    assert!(ended.is_ok(), "the browser outlives its connection");

    // One that stops before it answers is no browser, and says so at once.
    nexus_workbench::process::write_fake_script(&program, "#!/bin/sh\nexit 6\n");
    let (_process, devtools) = super::launch::start(&program, home.path()).expect("a process");
    let started = std::time::Instant::now();
    assert!(super::launch::ready(devtools).await.is_none());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

/// A browser that closed before the first call, as one that stops at start can, fails that call at once (#4162).
#[tokio::test]
async fn a_call_to_a_closed_browser_fails_at_once() {
    let devtools = super::devtools::Devtools::over_pipes(tokio::io::sink(), tokio::io::empty());
    while devtools.open() {
        tokio::task::yield_now().await;
    }
    let answer = devtools
        .call_within(std::time::Duration::from_secs(5), None, "Browser.getVersion", json!({}))
        .await;
    assert_eq!(answer, Err(super::devtools::CLOSED.to_string()));
}

/// The real Chromium of this computer answers over its pipes and opens no DevTools port: Chromium writes
/// `DevToolsActivePort` to its profile only when it listens on one. CI runners may have no browser, or one without a
/// usable sandbox, so run it by hand: `cargo nextest run -p nexus-host --run-ignored only real_chromium`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Chrome or Chromium with a working sandbox"]
async fn real_chromium_answers_over_pipes_and_opens_no_port() {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let program = program(
        std::env::var_os(super::launch::PROGRAM_VAR).map(std::path::PathBuf::from),
        std::env::var_os("PATH").unwrap_or_default(),
        Vec::new(),
        &home,
    )
    .or_else(|| {
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .flat_map(|folder| {
                [
                    "Google/Chrome/Application/chrome.exe",
                    "Microsoft/Edge/Application/msedge.exe",
                ]
                .map(|inner| std::path::Path::new(&folder).join(inner))
            })
            .find(|candidate| candidate.is_file())
    })
    .expect("a browser: set NEXUS_BROWSER");
    let profile = tempfile::tempdir().expect("a folder");
    let (mut process, devtools) = super::launch::start(&program, profile.path()).expect("a process");
    let devtools = super::launch::ready(devtools).await.expect("an answer over the pipes");
    let version = devtools
        .call(None, "Browser.getVersion", json!({}))
        .await
        .expect("a version");
    assert!(version["product"].is_string(), "{version}");
    assert!(
        !profile.path().join("DevToolsActivePort").exists(),
        "the browser listens on a port"
    );
    drop(devtools);
    let _ = process.kill().await;
}

#[cfg(unix)]
#[test]
fn a_browser_stopped_by_its_sandbox_says_what_to_do() {
    use std::os::unix::process::ExitStatusExt as _;
    let killed = std::process::ExitStatus::from_raw(6);
    let said = "[1:1:FATAL:zygote_host_impl_linux.cc(128)] No usable sandbox! If you are running on Ubuntu 23.10+ ...";
    let here = super::launch::Chromium::ThisComputer.stopped(killed, said);
    assert!(here.contains("sandbox") && here.contains("open Nexus"), "{here}");
    let cloud = super::launch::Chromium::CloudMachine.stopped(killed, said);
    assert!(cloud.contains("sandbox") && !cloud.contains("open Nexus"), "{cloud}");
    let other = super::launch::Chromium::ThisComputer.stopped(killed, "out of memory");
    assert!(other.contains("signal: 6"), "{other}");
}

#[test]
fn popups_join_the_tabs_and_closed_pages_leave() {
    let page = |target: &str, url: &str| {
        json!({"method": "Target.targetCreated",
        "params": {"targetInfo": {"targetId": target, "type": "page", "url": url, "title": ""}}})
    };
    let tabs = super::machine::follow_for_tests(&[
        page("P0", "about:blank"),
        page("P1", "https://a.example/"),
        json!({"method": "Target.targetCreated", "params": {"targetInfo": {"targetId": "W", "type": "service_worker"}}}),
        json!({"method": "Page.frameStartedLoading", "params": {"frameId": "P1"}}),
        json!({"method": "Target.targetDestroyed", "params": {"targetId": "P0"}}),
    ]);
    assert_eq!(
        tabs,
        vec![("t2".to_string(), "https://a.example/".to_string(), String::new(), true)]
    );
}

#[tokio::test]
async fn parallel_calls_on_one_session_wait_their_turn_instead_of_failing() {
    let (browsers, _calls, _hub, dir) = browsers().await;
    // The first call holds the session while it starts the browser; the others arrive meanwhile.
    let (opened, tabs, read) = tokio::join!(
        tool(
            &browsers,
            "t1",
            "browser_open",
            json!({"url": "https://shop.example.com/"})
        ),
        tool(&browsers, "t1", "browser_tabs", json!({})),
        tool(&browsers, "t1", "browser_read", json!({})),
    );
    for result in [&opened, &tabs, &read] {
        assert_eq!(result["isError"], false, "{result}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
