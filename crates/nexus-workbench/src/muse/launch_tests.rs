use std::collections::HashMap;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_agents::Agent;
use nexus_providers::Credential;
use tempfile::TempDir;

use crate::event::{PermissionMode, SessionAgent, Via, WbEvent};
use crate::{Config, Emit, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Spawn, Store, Usage, Workbench};

const NATIVE_ID: &str = "018f0000-0000-7000-8000-000000000001";

struct LocalHost {
    folder: PathBuf,
}

impl Host for LocalHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        let inherited = HashMap::from([
            ("HOME".into(), self.folder.to_string_lossy().into_owned()),
            ("META_API_KEY".into(), "inherited-fixture-key".into()),
        ]);
        let (args, mut env) = nexus_client::agents::subscription_launch(
            Agent::Muse,
            Credential::AgentLogin {
                account_dir: None,
                usage: None,
            },
            None,
            request.args,
            inherited,
        );
        if self.folder.join("late-key").exists() {
            env.insert("META_API_KEY".into(), "host-fixture-key".into());
        }
        let program = self.folder.join("muse");
        Box::pin(async move {
            Ok(Launch {
                spawn: Spawn {
                    program,
                    cwd: request.cwd,
                    args,
                    env,
                },
                attribution: None,
                nexus_session: None,
                subscription_usage: None,
                local_run: Some("test-local-muse".into()),
                local_provider: None,
                model: None,
                session_mcp: Default::default(),
            })
        })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("local Muse runs do not reach Gateway");
    }

    fn emit(&self, _: Emit) {}

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
}

struct Fixture {
    root: TempDir,
    wb: Workbench,
    project: String,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("fixture folder");
        let project = root.path().join("project");
        fs::create_dir(&project).expect("fixture project");
        File::create(project.join("marker")).expect("project marker");
        let program = root.path().join("muse");
        crate::process::write_fake_script(&program, FAKE_MUSE);
        let host = Arc::new(LocalHost {
            folder: root.path().into(),
        });
        let config = Config {
            scope: crate::session_scope::SessionScope::local_text().into(),
            ..Config::default()
        };
        let wb = Workbench::new(
            Store::open(&root.path().join("store.sqlite3")).expect("store"),
            host,
            config,
        )
        .expect("workbench");
        let project = wb.add_project(&project).expect("add project").id;
        let fixture = Self { root, wb, project };
        fixture.account("plan");
        fixture
    }

    fn account(&self, answer: &str) {
        fs::write(self.root.path().join("account"), format!("{answer}\n")).expect("account fixture");
    }

    fn new_thread(&self) -> NewThread {
        NewThread {
            project_id: self.project.clone(),
            agent: SessionAgent::Muse,
            model: None,
            permission_mode: PermissionMode::Plan,
            effort: None,
            via: Via::Subscription,
            provider: None,
            text: "Hello".into(),
            images: vec![],
            worktree: None,
            parent: None,
            orchestration: false,
            name: None,
            fast: false,
        }
    }

    fn log(&self, file: &str) -> Vec<String> {
        let file = self.root.path().join(file);
        if !file.exists() {
            return vec![];
        }
        fs::read_to_string(file)
            .expect("fixture log")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    async fn settle(&self, thread: &str) {
        self.wb.stop(thread).expect("stop");
        self.wb.settle(thread).await.expect("process exited");
    }

    fn events(&self, thread: &str) -> Vec<crate::StoredEvent> {
        self.wb.events(thread, 0).expect("events")
    }

    async fn opened(&self, thread: &str, runs: usize) {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if self.log("runs").len() == runs
                    && self
                        .wb
                        .record(thread)
                        .is_ok_and(|record| record.native_id == NATIVE_ID && record.native_started)
                {
                    return;
                }
                assert!(self.wb.is_live(thread), "{:?}", self.events(thread));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Muse did not open");
    }

    fn refused(&self, thread: &str, previous: usize, fact: &str) {
        let events = self.events(thread);
        assert!(
            events[previous..]
                .iter()
                .any(|row| matches!(&row.event, WbEvent::Error { text, .. } if text.contains(fact))),
            "{:?}",
            &events[previous..]
        );
        assert!(!self.wb.is_live(thread));
        assert!(
            !events[previous..]
                .iter()
                .any(|row| matches!(row.event, WbEvent::Session { .. })),
            "Workbench recorded a spawned process after refusing the payer"
        );
    }
}

#[tokio::test]
async fn only_a_subscription_spawns_muse_on_start_and_resume() {
    let f = Fixture::new();
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create session");
    f.opened(&thread.id, 1).await;
    f.settle(&thread.id).await;
    assert_eq!(f.log("runs"), ["start"]);
    assert_eq!(f.log("checks"), ["plan"]);

    for (i, (state, fact)) in [
        ("inactive", "signed in without an active subscription"),
        ("saved", "has a saved API key"),
        ("cloud", "uses a cloud endpoint"),
        ("out", "is signed out"),
        ("unknown", "could not check the Muse Code account"),
        ("environment", "uses an API key from its environment"),
    ]
    .into_iter()
    .enumerate()
    {
        f.account(state);
        if state == "environment" {
            // The local launcher already discarded the inherited key. Simulate a host adding one later.
            File::create(f.root.path().join("late-key")).expect("late host override");
        }
        let new = f.wb.create_thread(f.new_thread()).await.expect("session record");
        f.refused(&new.id, 0, fact);
        let previous = f.events(&thread.id).len();
        f.wb.resume(&thread.id).await.expect("resume recorded");
        f.refused(&thread.id, previous, fact);
        assert_eq!(f.log("checks").len(), 3 + i * 2);
        assert_eq!(f.log("runs"), ["start"]);
    }
    fs::remove_file(f.root.path().join("late-key")).expect("clear the fixture override");
    f.account("plan");
    f.wb.resume(&thread.id).await.expect("resume on a plan");
    f.opened(&thread.id, 2).await;
    f.settle(&thread.id).await;
    assert_eq!(f.log("runs"), ["start", "resume"]);
    f.wb.shutdown().await;
}

#[tokio::test]
async fn muse_does_not_probe_or_spawn_for_nexus_or_ask_mode() {
    let f = Fixture::new();
    let nexus =
        f.wb.create_thread(NewThread {
            via: Via::Nexus,
            ..f.new_thread()
        })
        .await;
    match nexus {
        Ok(thread) => f.refused(&thread.id, 0, "runs only on"),
        Err(refusal) => assert!(refusal.contains("runs only on"), "{refusal}"),
    }

    let ask =
        f.wb.create_thread(NewThread {
            permission_mode: PermissionMode::Default,
            ..f.new_thread()
        })
        .await
        .expect_err("Ask mode must be refused");
    for mode in ["Plan only", "Auto-accept edits", "Auto", "Full access"] {
        assert!(ask.contains(mode), "{ask}");
    }
    assert!(f.log("checks").is_empty());
    assert!(f.log("runs").is_empty());
    f.wb.shutdown().await;
}

#[tokio::test]
async fn muse_start_times_out_if_the_session_process_never_initializes() {
    let f = Fixture::new();
    File::create(f.root.path().join("hang-initialize")).expect("stall the session process");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create session");
    let stopped = tokio::time::timeout(Duration::from_secs(20), async {
        while f.wb.is_live(&thread.id) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    let events = f.events(&thread.id);
    if stopped.is_err() {
        f.wb.shutdown().await;
        panic!("Muse did not shut down after its initialize deadline: {events:?}");
    }
    assert!(
        events
            .iter()
            .any(|row| { matches!(&row.event, WbEvent::Error { text, .. } if text.contains("within 15 seconds")) }),
        "{events:?}"
    );
    assert_eq!(f.log("checks"), ["plan"]);
    f.wb.shutdown().await;
}

const FAKE_MUSE: &str = r#"#!/bin/sh
test "$1" = serve && test -f marker || exit 1
expect() {
    IFS= read -r line || exit 2
    case "$line" in *'"method":"'"$1"'"'*) ;; *) exit 3 ;; esac
}
expect initialize
if [ "$MUSE_NO_AUTO_UPDATE" != 1 ] && [ -f "$HOME/hang-initialize" ]; then
    exec /bin/sleep 90
fi
echo '{"jsonrpc":"2.0","id":1,"result":{"serverInfo":{"version":"1.5.1"},"schema":{"version":1}}}'
expect initialized
if [ "$MUSE_NO_AUTO_UPDATE" = 1 ]; then
    expect account/read
    read -r answer < "$HOME/account" || exit 4
    if [ -n "${META_API_KEY+x}" ]; then answer=environment; fi
    echo "$answer" >> "$HOME/checks"
    required=true
    case "$answer" in
        plan|inactive) state=accountLogin ;;
        saved) state=apiKey ;;
        out) state=loggedOut ;;
        cloud) state=loggedOut; required=false ;;
        environment) [ -n "${META_API_KEY+x}" ] || exit 5; state=envKey ;;
        *) state=unknown ;;
    esac
    printf '{"jsonrpc":"2.0","id":2,"result":{"state":"%s","credentialRequired":%s}}\n' "$state" "$required"
    if [ "$state" = accountLogin ]; then
        expect usage/refresh
        active=false
        [ "$answer" = plan ] && active=true
        printf '{"jsonrpc":"2.0","id":3,"result":{"subscriptionActive":%s,"tierName":"Test Plan"}}\n' "$active"
    fi
else
    test -z "${META_API_KEY+x}" || exit 6
    IFS= read -r line || exit 7
    case "$line" in
        *'"method":"session/read"'*)
            printf '{"jsonrpc":"2.0","id":2,"result":{"session":{"workspaceRoot":"%s"}}}\n' "$PWD"
            expect session/resume
            id=3
            echo resume >> "$HOME/runs" ;;
        *'"method":"session/start"'*) id=2; echo start >> "$HOME/runs" ;;
        *) exit 8 ;;
    esac
    printf '{"jsonrpc":"2.0","id":%s,"result":{"session":{"sessionId":"018f0000-0000-7000-8000-000000000001","permissionState":{"profileId":":read-only"}}}}\n' "$id"
fi
while IFS= read -r line; do :; done
"#;
