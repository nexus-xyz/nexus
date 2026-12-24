use super::*;
use crate::app_relay::AppRelay;
use crate::cloud_browser::launch::{Launch, Launched, NO_BROWSER_HERE};
use crate::server::Hub;
use nexus_workbench::app_socket::{self, CALL_EVENT, Relayed};
use serde_json::json;
use std::path::PathBuf;

/// A computer with no Chrome.
struct NoChrome;

impl Launch for NoChrome {
    fn launch(&self, _profile: PathBuf) -> futures::future::BoxFuture<'static, Result<Launched, String>> {
        Box::pin(async { Err(NO_BROWSER_HERE.into()) })
    }
}

fn ask(address: std::net::SocketAddr, token: &str) -> tokio::task::JoinHandle<Value> {
    let request = json!({"token": token, "message": {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {"name": "browser_open", "arguments": {"url": "https://example.com/"}}}});
    nexus_task::spawn_blocking(move || {
        let reply = app_socket::relay(&address, &request, Duration::from_secs(20)).expect("a reply");
        serde_json::from_str(reply.trim()).expect("json")
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_browser_runs_here_only_while_no_app_is_connected() {
    let dir = tempfile::tempdir().expect("folder");
    let hub = Hub::new();
    let relay = AppRelay::bind(hub.clone(), Arc::new(|| ("gw|acme".into(), "me".into()))).expect("bind");
    let browsers = Browsers::with_launcher(hub.clone(), dir.path().join("headless"), Arc::new(NoChrome), 1);
    relay.work_alone(Alone::new(None, browsers));
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");

    let reply = ask(relay.address(), &token).await.expect("the caller");
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(reply.to_string().contains("no Chrome or Chromium"), "{reply}");

    // An app's own browser takes the call as soon as it connects.
    let app = hub.app_joined();
    let mut pushes = hub.subscribe();
    let asked = ask(relay.address(), &token);
    let push: Value = serde_json::from_str(&pushes.recv().await.expect("a push")).expect("json");
    assert_eq!(push["event"], CALL_EVENT);
    let call = Relayed::from_payload(&push["payload"]).expect("a call for the app");
    let shown = json!({"jsonrpc": "2.0", "id": 4, "result": {"shown": true}});
    relay.answered(&call.reply(shown.clone())).expect("answered");
    assert_eq!(asked.await.expect("the caller"), shown);
    drop(app);
    relay.close();
}
