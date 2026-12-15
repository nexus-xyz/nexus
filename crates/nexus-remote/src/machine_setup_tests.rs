//! A silent update never stops a host while the machine's own setup runs. The host clones and runs the project's setup
//! script with no session open, so its session list is empty, yet stopping it then would cut the setup off.

use std::sync::atomic::AtomicU32;

use futures::{SinkExt as _, StreamExt as _};
use tokio_tungstenite::tungstenite::Message;

use super::*;

/// A machine that runs the host `running`, for an app that wants `wanted`. Its setup is in `setup` (`None`: a host with
/// no `wb_cloud_setup`).
struct Behind {
    setup: Option<&'static str>,
    running: &'static str,
    wanted: &'static str,
    own_host: bool,
    updates: AtomicU32,
}

impl Link for Behind {
    fn open(&self) -> BoxFuture<'_, Result<Opened>> {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let (setup, running, wanted) = (self.setup, self.running, self.wanted);
        tokio::spawn(async move {
            let Ok(mut ws) = tokio_tungstenite::accept_async(theirs).await else {
                return;
            };
            let _ = ws.next().await;
            let hello =
                json!({ "hello": { "version": running, "protocol": PROTOCOL, "machine": "cloud", "org": null } });
            let _ = ws.send(Message::text(hello.to_string())).await;
            while let Some(Ok(Message::Text(text))) = ws.next().await {
                let request: Value = serde_json::from_str(&text).unwrap_or_default();
                let id = request["id"].clone();
                let answer = match (request["call"].as_str(), setup) {
                    (Some("host_status"), _) => json!({ "id": id, "ok": { "sessions": [] } }),
                    (Some("wb_cloud_setup"), Some(state)) => json!({ "id": id, "ok": { "state": state } }),
                    (Some("wb_cloud_setup"), None) => json!({ "id": id, "error": "unknown call wb_cloud_setup" }),
                    _ => json!({ "id": id, "ok": null }),
                };
                let _ = ws.send(Message::text(answer.to_string())).await;
            }
        });
        Box::pin(async move {
            Ok(Opened {
                stream: Box::new(ours),
                token: "t".into(),
                version: Some(wanted.into()),
                protects_running_version: false,
                keep: None,
                sign_in: None,
            })
        })
    }

    fn update(&self) -> BoxFuture<'_, Result<()>> {
        self.updates.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    }

    fn own_host(&self) -> bool {
        self.own_host
    }
}

struct Quiet;

impl Sink for Quiet {
    fn push(&self, _: &Pushed) {}
    fn status(&self, _: &Status) {}
}

/// Connects to a host whose setup is in `setup`; answers how many silent updates it got before it settled.
async fn updates(setup: Option<&'static str>) -> u32 {
    updates_of(Behind {
        setup,
        running: "0.9.0",
        wanted: "0.10.0",
        own_host: false,
        updates: AtomicU32::new(0),
    })
    .await
}

/// How many silent updates the host of `link` got before the connection settled.
async fn updates_of(link: Behind) -> u32 {
    let link = Arc::new(link);
    let backoff = Backoff {
        first: Duration::from_millis(5),
        max: Duration::from_millis(5),
        healthy: Duration::from_secs(60),
    };
    let remote = Remote::start(link.clone(), Arc::new(Quiet), backoff);
    tokio::time::timeout(Duration::from_secs(10), async {
        while !matches!(remote.status(), Status::Connected { .. }) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("connected");
    remote.close();
    link.updates.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_host_that_runs_the_machines_setup_is_not_updated() {
    for running in ["cloning", "setup"] {
        assert_eq!(updates(Some(running)).await, 0, "updated while the setup was {running}");
    }
}

#[tokio::test]
async fn an_idle_host_is_updated_once_its_setup_is_over() {
    for over in ["idle", "ready", "failed"] {
        assert_eq!(updates(Some(over)).await, 1, "{over}");
    }
    assert_eq!(updates(None).await, 1, "a host with no machine setup");
}

/// The cloud image's host is an internal build of the app's release line. A build that brings its own host must run it
/// there; a published release keeps the internal host, as both share it.
#[tokio::test]
async fn an_apps_own_host_replaces_the_images_internal_host() {
    for (wanted, own_host, want) in [("0.15.2+hst-e50dd91a", true, 1), ("0.15.2+933e3f2", false, 0)] {
        for running in ["0.15.2-internal.541+933e3f2", "0.15.2-internal.542+10091e5"] {
            let got = updates_of(Behind {
                setup: Some("ready"),
                running,
                wanted,
                own_host,
                updates: AtomicU32::new(0),
            });
            assert_eq!(got.await, want, "{wanted} over {running}");
        }
    }
}

#[tokio::test]
async fn an_apps_own_host_waits_for_the_setup_and_is_installed_once() {
    let image = |setup, running| Behind {
        setup: Some(setup),
        running,
        wanted: "0.15.2+hst-e50dd91a",
        own_host: true,
        updates: AtomicU32::new(0),
    };
    assert_eq!(updates_of(image("setup", "0.15.2-internal.541+933e3f2")).await, 0);
    assert_eq!(updates_of(image("ready", "0.15.2+hst-e50dd91a")).await, 0);
}
