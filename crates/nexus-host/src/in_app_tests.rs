use std::sync::Mutex;
use std::time::Duration;

use nexus_workbench::core_test::Facts;
use nexus_workbench::process::Shell;
use nexus_workbench::provider::LocalProvidersOptIn;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Workbench};
use serde_json::{Value, json};

use super::*;
use crate::gateway::{HeadlessHost, HeadlessMachine};

const SCOPE: &str = "gw|org_1";

struct Client {
    frames: mpsc::UnboundedSender<String>,
    said: Arc<Mutex<Vec<Said>>>,
}

impl Client {
    fn sends(&self, frame: &Value) {
        self.frames.unbounded_send(frame.to_string()).expect("the server");
    }

    /// Waits for a frame that `is` says is the one.
    async fn hears(&self, what: &str, is: impl Fn(&Value) -> bool) {
        for _ in 0..500 {
            let heard =
                |said: &Said| matches!(said, Said::Text(text) if is(&serde_json::from_str(text).expect("JSON")));
            if self.said.lock().expect("the answers").iter().any(heard) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no {what} in {:?}", self.said.lock().expect("the answers"));
    }

    fn has(&self, said: &Said) -> bool {
        self.said.lock().expect("the answers").contains(said)
    }
}

/// A workbench with the running session `s_1`, whose news goes to `app`.
fn workbench(app: &InApp, root: &std::path::Path) -> (Api, nexus_workbench::core_test::PlayedSession) {
    let host = Arc::new(HeadlessHost::new(
        None,
        root.to_path_buf(),
        app.hub.clone(),
        Shell::sh(),
        false,
        LocalProvidersOptIn::Disabled,
    ));
    let config = Config {
        scope: SCOPE.into(),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::in_memory().expect("store"), host.clone(), config).expect("workbench");
    let facts = Facts {
        id: "s_1".into(),
        title: "One".into(),
        scope: SCOPE.into(),
        folder: root.to_path_buf(),
        ..Facts::default()
    };
    let events = [event(json!({"kind": "turnStart", "turnId": "tu_1"}))];
    let session = workbench.play_session(&facts, &events).expect("a session");
    let machine = HeadlessMachine {
        home: root.to_path_buf(),
        host,
    };
    (Api::new(workbench, Arc::new(machine)), session)
}

fn event(event: Value) -> nexus_workbench::event::WbEvent {
    serde_json::from_value(event).expect("an event")
}

fn connect(app: &InApp, api: Api) -> (Client, tokio::task::JoinHandle<()>) {
    let (frames, sent) = mpsc::unbounded();
    let said: Arc<Mutex<Vec<Said>>> = Arc::default();
    let (app, answers) = (app.clone(), said.clone());
    let served = nexus_task::spawn(async move {
        let say = move |one| answers.lock().expect("the answers").push(one);
        app.serve(api, "t".into(), sent, say).await;
    });
    (Client { frames, said }, served)
}

#[tokio::test]
async fn an_app_watches_its_own_workbench() {
    let root = tempfile::tempdir().expect("a folder");
    let app = InApp::default();
    let (api, session) = workbench(&app, root.path());
    let (client, served) = connect(&app, api);
    client.sends(&json!({"hello": {"protocol": 2, "token": "t"}}));
    client.hears("hello", |frame| frame["hello"].is_object()).await;
    client.sends(&json!({"id": 1, "call": "watchSession", "args": {"session": "s_1", "after": 0}}));
    client
        .hears("live state", |frame| frame["event"] == "sessionLive")
        .await;
    session.streams("m1", None, "So far").expect("text");
    client
        .hears("text", |frame| frame["payload"]["delta"]["text"] == "So far")
        .await;
    let text = event(json!({"kind": "text", "id": "m1", "text": "So far so good", "parent": null}));
    session.does(text).expect("an event");
    client
        .hears("event", |frame| {
            frame["payload"]["events"][0]["event"]["text"] == "So far so good"
        })
        .await;

    // The app leaves, and nothing serves it any more.
    drop(client);
    tokio::time::timeout(Duration::from_secs(5), served)
        .await
        .expect("the end")
        .expect("no panic");
}

#[tokio::test(start_paused = true)]
async fn an_app_that_says_nothing_stays_connected() {
    let root = tempfile::tempdir().expect("a folder");
    let app = InApp::default();
    let (api, _session) = workbench(&app, root.path());
    let (client, served) = connect(&app, api);
    client.sends(&json!({"hello": {"protocol": 2, "token": "t"}}));
    client.hears("hello", |frame| frame["hello"].is_object()).await;
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert!(client.has(&Said::Alive), "it hears that the server is there");
    assert!(!served.is_finished(), "the server lets it stay");
}
