use std::collections::HashMap;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_agents::Agent;
use nexus_providers::Credential;
use tempfile::TempDir;

use crate::event::{PermissionMode, SessionAgent, Via, WbEvent};
use crate::{Config, Emit, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Spawn, Store, Usage, Workbench};

const NATIVE_ID: &str = "018f0000-0000-7000-8000-000000000001";
const GRANTS: &[&str] = &[
    crate::mcp_servers::APP_ADDRESS_VAR,
    crate::mcp_servers::APP_TOKEN_VAR,
    crate::mcp_servers::BROWSER_ADDRESS_VAR,
    crate::mcp_servers::BROWSER_TOKEN_VAR,
    crate::mcp_servers::LAUNCH_ADDRESS_VAR,
    crate::mcp_servers::LAUNCH_TOKEN_VAR,
    crate::orchestra::TOKEN_VAR,
    crate::orchestra::SEND_TOKEN_VAR,
    "NEXUS_SESSION_ID",
    crate::run_mark::RUN_VAR,
];

struct LocalHost {
    folder: PathBuf,
    launches: AtomicUsize,
    ended: Mutex<Vec<String>>,
    revoked: Mutex<Vec<String>>,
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
        self.launches.fetch_add(1, Ordering::Relaxed);
        let program = self.folder.join("unwrapped-muse-fixture");
        let nexus_session = self
            .folder
            .join("record-session")
            .exists()
            .then(|| "test-nexus-muse".into());
        if self.folder.join("fixture-grants").exists() {
            env.extend(GRANTS.iter().map(|name| (name.to_string(), "fixture-grant".into())));
        }
        Box::pin(async move {
            Ok(Launch {
                spawn: Spawn {
                    program,
                    cwd: request.cwd,
                    args,
                    env,
                },
                attribution: None,
                nexus_session,
                subscription_usage: None,
                local_run: Some("test-local-muse".into()),
                local_provider: None,
                model: None,
                session_mcp: Default::default(),
            })
        })
    }

    fn ended(&self, session: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        self.ended.lock().expect("ended sessions").push(session);
        Box::pin(async { true })
    }

    fn end_local_run(&self, id: &str) {
        self.revoked.lock().expect("revoked grants").push(id.into());
    }

    fn emit(&self, _: Emit) {}

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
}

struct Fixture {
    root: TempDir,
    wb: Workbench,
    host: Arc<LocalHost>,
    project: String,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("fixture folder");
        let project = root.path().join("project");
        fs::create_dir(&project).expect("fixture project");
        File::create(project.join("marker")).expect("project marker");
        crate::agent_sandbox::tests::install_fixture();
        let program = root.path().join("sandboxed-muse-fixture");
        let script = format!("#!/bin/sh\nFIXTURE_GRANTS='{}'\n{FAKE_MUSE}", GRANTS.join(" "));
        crate::process::write_fake_script(&program, &script);
        let host = Arc::new(LocalHost {
            folder: root.path().into(),
            launches: AtomicUsize::new(0),
            ended: Mutex::new(Vec::new()),
            revoked: Mutex::new(Vec::new()),
        });
        let config = Config {
            scope: crate::session_scope::SessionScope::local_text().into(),
            ..Config::default()
        };
        let wb = Workbench::new(
            Store::open(&root.path().join("store.sqlite3")).expect("store"),
            host.clone(),
            config,
        )
        .expect("workbench");
        let project = wb.add_project(&project).expect("add project").id;
        let fixture = Self {
            root,
            wb,
            host,
            project,
        };
        fixture.account("plan");
        fixture
    }

    fn touch(&self, file: &str) {
        File::create(self.root.path().join(file)).expect("fixture marker");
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
        let errors: Vec<_> = events[previous..]
            .iter()
            .filter_map(|row| match &row.event {
                WbEvent::Error { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            matches!(errors.as_slice(), [text] if text.contains(fact)),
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
    for mode in ["Manual", "Plan", "Accept edits", "Auto", "Bypass permissions"] {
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

#[tokio::test]
async fn stop_drops_the_account_process_and_ends_the_prepared_run() {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};

    let f = Fixture::new();
    f.touch("record-session");
    f.account("wait");
    let wb = f.wb.clone();
    let new = f.new_thread();
    let start = nexus_task::spawn(async move { wb.create_thread(new).await });
    let pid = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(pid) = f.log("probe-pid").first().and_then(|pid| pid.parse().ok()) {
                break Pid::from_raw(pid);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("account process started");
    let thread = f.wb.threads().expect("threads").pop().expect("starting thread").id;
    f.wb.stop(&thread).expect("stop while checking");
    let stopped = tokio::time::timeout(Duration::from_secs(2), start).await;
    if stopped.is_err() {
        f.wb.shutdown().await;
        panic!("stop waited on the account process");
    }
    stopped
        .expect("stop completed")
        .expect("start task")
        .expect("stopped session");
    assert!(!f.wb.is_live(&thread));
    assert!(f.log("runs").is_empty());
    assert!(
        !f.events(&thread)
            .iter()
            .any(|row| matches!(row.event, WbEvent::Session { .. } | WbEvent::Error { .. }))
    );
    assert_eq!(*f.host.ended.lock().expect("ended sessions"), ["test-nexus-muse"]);
    assert_eq!(*f.host.revoked.lock().expect("revoked grants"), ["test-local-muse"]);
    tokio::time::timeout(Duration::from_secs(2), async {
        while kill(pid, None) != Err(Errno::ESRCH) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("account process was reaped");
    f.wb.shutdown().await;
}

#[tokio::test]
async fn a_refused_plan_ends_the_prepared_run_and_sandbox_failure_reports_start_failure() {
    let f = Fixture::new();
    f.touch("record-session");
    f.account("out");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.refused(&thread.id, 0, "signed out");
    assert_eq!(*f.host.ended.lock().expect("ended sessions"), ["test-nexus-muse"]);
    assert_eq!(*f.host.revoked.lock().expect("revoked grants"), ["test-local-muse"]);

    f.touch("unwrapped-muse-fixture.blocked");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.refused(&thread.id, 0, "Could not start");
    assert_eq!(
        *f.host.ended.lock().expect("ended sessions"),
        ["test-nexus-muse", "test-nexus-muse"]
    );
    assert_eq!(
        *f.host.revoked.lock().expect("revoked grants"),
        ["test-local-muse", "test-local-muse"]
    );
    assert_eq!(f.log("checks"), ["out"]);
    assert!(f.log("runs").is_empty());
    f.wb.shutdown().await;
}

#[tokio::test]
async fn account_probe_and_run_share_the_sandbox_and_only_the_run_gets_grants() {
    let f = Fixture::new();
    f.touch("fixture-grants");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.opened(&thread.id, 1).await;
    f.settle(&thread.id).await;
    assert_eq!(f.log("probe-grants"), [""]);
    let mut grants = f
        .log("run-grants")
        .join("")
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    grants.sort();
    let mut expected = GRANTS.to_vec();
    expected.sort();
    assert_eq!(grants, expected);
    f.wb.shutdown().await;
}

#[tokio::test]
async fn hooks_that_appear_during_the_account_check_refuse_the_spawn() {
    let f = Fixture::new();
    let project = f.root.path().join("project").canonicalize().expect("project path");
    let profile = f.root.path().join(".config/muse");
    fs::create_dir_all(&profile).expect("profile folder");
    fs::write(
        profile.join("trust.json"),
        serde_json::json!({
            "schema_version": 1, "projects": {(project.to_string_lossy().into_owned()): {"decision": "trusted"}}
        })
        .to_string(),
    )
    .expect("Muse trust fixture");
    f.touch("add-hooks");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.refused(&thread.id, 0, "hooks.json");
    assert_eq!(f.log("checks"), ["plan"]);
    assert!(f.log("runs").is_empty());
    f.wb.shutdown().await;
}

#[tokio::test]
async fn persisted_fork_rewind_side_chat_and_manual_mode_refuse_before_host_launch() {
    for (case, fact) in [
        ("fork", "cannot fork"),
        ("rewind", "cannot fork"),
        ("side chat", "side chat"),
        ("manual", "does not offer Manual"),
    ] {
        let f = Fixture::new();
        let thread = f.wb.create_thread(f.new_thread()).await.expect("create session");
        f.opened(&thread.id, 1).await;
        f.settle(&thread.id).await;
        let id = thread.id;
        let id = match case {
            "fork" => {
                f.wb.change(&id, |record| {
                    record.native_started = false;
                    record.fork_from = Some(NATIVE_ID.into());
                })
                .expect("mark native fork");
                id
            }
            "rewind" => {
                f.wb.append(
                    &id,
                    WbEvent::Rewind {
                        before: 1,
                        cursor: Some("cursor".into()),
                    },
                )
                .expect("record rewind");
                id
            }
            "side chat" => f.wb.side_chat(&id).await.expect("create side chat").id,
            "manual" => {
                f.wb.change(&id, |record| record.summary.permission_mode = PermissionMode::Default)
                    .expect("set saved mode");
                id
            }
            _ => unreachable!(),
        };
        let previous = f.events(&id).len();
        f.wb.resume(&id).await.expect("resume recorded");
        f.refused(&id, previous, fact);
        assert_eq!(f.host.launches.load(Ordering::Relaxed), 1, "{case}");
        assert_eq!(f.log("checks"), ["plan"], "{case}");
        assert_eq!(f.log("runs"), ["start"], "{case}");
        f.wb.shutdown().await;
    }
}

#[test]
fn muse_requires_the_plan_payer() {
    use crate::computer::BillingPayer;

    assert!(super::check_payer(Some(BillingPayer::Plan)).is_ok());
    for payer in [BillingPayer::ApiKey, BillingPayer::Gateway] {
        assert!(super::check_payer(Some(payer)).is_err());
    }
}

const FAKE_MUSE: &str = r#"
test "$1" = serve && test -f marker && test "$FIXTURE_SANDBOX" = applied || exit 1
grants() {
    for name in $FIXTURE_GRANTS; do
        if /usr/bin/printenv "$name" >/dev/null; then printf '%s ' "$name"; fi
    done
    printf '\n'
}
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
    grants >> "$HOME/probe-grants"
    if [ "$answer" = wait ]; then
        printf '%s\n' "$$" > "$HOME/probe-pid"
        exec /bin/sleep 90
    fi
    if [ -f "$HOME/add-hooks" ]; then
        /bin/mkdir .muse
        printf '{}' > .muse/hooks.json
    fi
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
    grants >> "$HOME/run-grants"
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
