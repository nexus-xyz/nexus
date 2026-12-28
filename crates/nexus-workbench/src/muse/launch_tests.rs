use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_agents::Agent;
use nexus_providers::Credential;
use tempfile::TempDir;

use crate::event::{PermissionMode, SessionAgent, TurnStatus, Via, WbEvent};
use crate::{Config, Emit, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Spawn, Store, Usage, Workbench};

const STDERR_HEADER: &str = "fixture-stderr-header-value";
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

#[test]
fn stderr_hook_redacts_across_reads_and_flushes_at_eof() {
    use crate::driver::Start;
    use crate::harness::SpawnFacts;
    use crate::mcp_servers::SessionMcp;

    let start = Start {
        on_subscription: true,
        mode: PermissionMode::Plan,
        model: None,
        effort: None,
        fast: false,
        native_id: NATIVE_ID,
        resume: false,
        fork: false,
        cwd: ".",
        rewind: None,
        rewind_required: false,
        instructions: None,
        prompt: None,
        name: None,
    };
    let crate::harness::Launching { mut protocol, steps } = super::launching(&start);
    let mut steps = steps.expect("Muse steps");
    let mcp = SessionMcp {
        servers: vec![serde_json::json!({
            "name": "sample",
            "headers": [{"name": "Authorization", "value": "Bearer launcher-token"}],
        })],
        ..SessionMcp::default()
    };
    let mut spawn = Spawn {
        program: "fixture".into(),
        cwd: ".".into(),
        args: vec![],
        env: HashMap::new(),
    };
    steps
        .prepare_spawn(
            &mut spawn,
            protocol.as_mut(),
            &SpawnFacts {
                session_mcp: &mcp,
                project_settings_limited: Some(true),
                instructions_base: None,
                startup_memory: None,
                project_instructions: None,
                project_root: Path::new("."),
            },
        )
        .expect("prepare");
    let mut read = steps.stderr_filter(&mcp).expect("stderr filter");
    assert_eq!(read(b"before laun", false), b"before ");
    assert_eq!(read(b"cher-token after laun", false), b"[redacted] after ");
    assert_eq!(read(b"", true), b"laun");
}

#[tokio::test]
async fn the_trust_answer_counts_muse_project_settings_and_still_reads_old_answers() {
    let fixture = Fixture::new();
    let folder = fixture.root.path().join("project");
    let hooks = folder.join(".muse/hooks.json");
    fs::create_dir(folder.join(".muse")).expect("settings folder");
    fs::write(
        &hooks,
        r#"{"schema_version":1,"hooks":{"SessionStart":[{"hooks":[
            {"type":"command","command":"true"},{"type":"command","command":"true"}
        ]}]}}"#,
    )
    .expect("hooks");
    let trust = fixture.wb.claude_trust(&fixture.project).expect("trust answer");
    assert!(!trust.asks_for(SessionAgent::Claude));
    assert!(trust.asks_for(SessionAgent::Muse));
    assert_eq!(trust.muse.summary(), "2 hooks");

    fs::write(
        folder.join(".mcp.json"),
        r#"{"mcpServers":{"example":{"command":"true"}}}"#,
    )
    .expect("MCP config");
    let trust = fixture.wb.claude_trust(&fixture.project).expect("trust answer");
    assert_eq!(trust.muse.summary(), "2 hooks, 1 MCP server");
    let mut old = serde_json::to_value(&trust).expect("serialized answer");
    old.as_object_mut().expect("answer object").remove("muse");
    let old: crate::claude_trust::ClaudeTrust = serde_json::from_value(old).expect("old runner answer");
    assert_eq!(old.found, trust.found);
    assert!(!old.asks_for(SessionAgent::Muse));

    fs::write(hooks, "invalid JSON").expect("unreadable hooks");
    let trust = fixture.wb.claude_trust(&fixture.project).expect("trust answer");
    assert!(trust.asks_for(SessionAgent::Muse));
    assert_eq!(trust.muse.summary(), "1 MCP server, other settings");
    assert!(super::trust::turned_on(&folder).is_none());
}

pub(crate) fn sandbox_fixture(
    spawn: &Spawn,
    agent: SessionAgent,
    thread: Option<&str>,
) -> std::io::Result<Option<Spawn>> {
    assert_eq!(agent, SessionAgent::Muse);
    assert!(thread.is_some(), "Muse uses the session sandbox");
    if spawn.program.with_extension("blocked").exists() {
        return Err(std::io::Error::other("cannot prepare fixture sandbox"));
    }
    let mut spawn = spawn.clone();
    spawn.program.set_file_name("sandboxed-muse-fixture");
    spawn.env.insert("FIXTURE_SANDBOX".into(), "applied".into());
    Ok(Some(spawn))
}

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
        let mut session_mcp = crate::mcp_servers::SessionMcp::default();
        if self.folder.join("stderr-fixture").exists() {
            env.insert("FIXTURE_STDERR_HEADER".into(), STDERR_HEADER.into());
            session_mcp.servers.push(serde_json::json!({
                "name": "sample",
                "headers": [{"name": "Authorization", "value": STDERR_HEADER}],
            }));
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
                session_mcp,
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

    fn add_project_hooks(&self) -> PathBuf {
        let folder = self.root.path().join("project/.muse");
        fs::create_dir_all(&folder).expect("project settings");
        fs::write(folder.join("hooks.json"), "{}").expect("project hook file");
        let profile = self.root.path().join(".config/muse");
        fs::create_dir_all(&profile).expect("Muse profile");
        profile.join("trust.json")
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

    async fn completed_turns(&self, thread: &str, count: usize) -> Vec<i64> {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let events = self.events(thread);
                let turns: Vec<_> = events
                    .iter()
                    .filter_map(|row| {
                        matches!(
                            row.event,
                            WbEvent::TurnEnd {
                                status: TurnStatus::Completed,
                                ..
                            }
                        )
                        .then_some(row.seq)
                    })
                    .collect();
                if turns.len() >= count {
                    return turns;
                }
                assert!(self.wb.is_live(thread), "{events:?}");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Muse completed its turns")
    }

    fn prompt(&self, index: usize) -> String {
        let line: serde_json::Value = serde_json::from_str(&self.log("prompts")[index]).expect("Muse prompt");
        line["params"]["input"][0]["text"]
            .as_str()
            .expect("prompt text")
            .to_owned()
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
        ("out", "is not signed in"),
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
async fn stderr_credentials_never_reach_the_workbench_log() {
    let f = Fixture::new();
    f.touch("stderr-fixture");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    let live = f.wb.live(&thread.id).expect("starting session");
    tokio::time::timeout(Duration::from_secs(5), async {
        while live.state().stderr.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        f.touch("exit-after-stderr");
        while f.wb.is_live(&thread.id) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Workbench read stderr and finished the failed launch");
    let events = serde_json::to_string(&f.events(&thread.id)).expect("stored event log");
    assert!(events.contains("[redacted]"), "{events}");
    assert!(
        !events.contains(STDERR_HEADER),
        "the header value reached the event log"
    );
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
    f.refused(
        &thread.id,
        0,
        "Muse Code is not signed in. Run `muse login` in a terminal.",
    );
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
async fn sandbox_failure_takes_priority_over_the_project_check() {
    let f = Fixture::new();
    let trust = f.add_project_hooks();
    fs::write(trust, "invalid trust").expect("unverifiable project hooks");

    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.refused(&thread.id, 0, "hooks.json");

    f.touch("unwrapped-muse-fixture.blocked");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    f.refused(&thread.id, 0, "Could not start");
    assert!(f.log("checks").is_empty());
    assert!(f.log("runs").is_empty());
    f.wb.shutdown().await;
}

#[tokio::test]
async fn stop_cancels_the_first_project_check_before_the_payer_probe() {
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::OpenOptionsExt;

    struct ReleaseReader(PathBuf);
    impl Drop for ReleaseReader {
        fn drop(&mut self) {
            // Open a writer even if the test timed out before its normal writer connected.
            let _writer = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(nix::libc::O_NONBLOCK)
                .open(&self.0);
            let _ = fs::remove_file(&self.0);
        }
    }

    let f = Fixture::new();
    let trust = f.add_project_hooks();
    nix::unistd::mkfifo(&trust, nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR)
        .expect("blocking project check fixture");
    let _reader = ReleaseReader(trust.clone());
    let wb = f.wb.clone();
    let new = f.new_thread();
    let start = nexus_task::spawn(async move { wb.create_thread(new).await });
    let mut writer = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .custom_flags(nix::libc::O_NONBLOCK)
                .open(&trust)
            {
                Ok(writer) => break writer,
                Err(error) if error.raw_os_error() == Some(nix::libc::ENXIO) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(error) => panic!("open trust fixture: {error}"),
            }
        }
    })
    .await
    .expect("project check opened the trust file");

    let thread = f.wb.threads().expect("threads").pop().expect("starting thread").id;
    f.wb.stop(&thread).expect("stop while checking the project");
    let stopped = tokio::time::timeout(Duration::from_secs(2), start).await;
    // The worker has no process to cancel. Release its read even if the launch did not stop promptly.
    if let Err(error) = writer.write_all(br#"{"schema_version":1,"projects":{}}"#) {
        assert_eq!(error.kind(), ErrorKind::BrokenPipe);
    }
    drop(writer);
    stopped
        .expect("stop cancelled the project check")
        .expect("start task")
        .expect("stopped session");
    assert!(!f.wb.is_live(&thread));
    assert!(f.log("checks").is_empty());
    assert!(f.log("runs").is_empty());
    assert!(
        !f.events(&thread)
            .iter()
            .any(|row| matches!(&row.event, WbEvent::Error { .. }))
    );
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
async fn the_titled_driver_checks_the_project_again_on_the_open_reply() {
    let f = Fixture::new();
    let project = f.root.path().join("project").canonicalize().expect("project path");
    let profile = f.root.path().join(".config/muse");
    fs::create_dir_all(&profile).expect("profile folder");
    fs::write(
        profile.join("trust.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "projects": {(project.to_string_lossy().into_owned()): {"decision": "trusted"}}
        }))
        .expect("trust JSON"),
    )
    .expect("saved trust");
    f.touch("add-hooks-on-open");
    let thread = f.wb.create_thread(f.new_thread()).await.expect("create record");
    tokio::time::timeout(Duration::from_secs(5), async {
        while f.wb.is_live(&thread.id) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("driver closed the run");
    assert_eq!(f.log("checks"), ["plan"]);
    assert_eq!(f.log("runs"), ["start"]);
    assert!(f.log("prompts").is_empty(), "the project changed before the first turn");
    assert!(
        f.events(&thread.id)
            .iter()
            .any(|row| { matches!(&row.event, WbEvent::Error { text, .. } if text.contains("hooks.json")) })
    );
    f.wb.shutdown().await;
}

#[tokio::test]
async fn persisted_muse_refusals_end_the_turn_before_host_launch() {
    for (case, fact) in [
        ("fork", "cannot fork"),
        ("rewind", "cannot fork"),
        ("side chat", "cannot fork"),
        ("manual", "does not offer Manual"),
        ("route", "runs only on"),
    ] {
        let f = Fixture::new();
        f.touch("complete-turns");
        let thread = f.wb.create_thread(f.new_thread()).await.expect("create session");
        f.completed_turns(&thread.id, 1).await;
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
                        files: None,
                    },
                )
                .expect("record rewind");
                id
            }
            "side chat" => {
                let side = f.wb.side_chat(&id).await.expect("create side chat").id;
                assert!(f.wb.record(&side).expect("side chat").fork_from.is_some());
                side
            }
            "manual" => {
                f.wb.change(&id, |record| record.summary.permission_mode = PermissionMode::Default)
                    .expect("set saved mode");
                id
            }
            "route" => {
                f.wb.change(&id, |record| record.summary.via = Via::Nexus)
                    .expect("set saved route");
                id
            }
            _ => unreachable!(),
        };
        let previous = f.events(&id).len();
        f.wb.queue(&id, "Queued after the stop").await.expect("queue recorded");
        f.refused(&id, previous, fact);
        let events = f.events(&id);
        let recent = &events[previous..];
        let activity: Vec<_> = recent
            .iter()
            .filter_map(|row| match &row.event {
                WbEvent::TurnStart { .. } | WbEvent::TurnEnd { .. } | WbEvent::Error { .. } => Some(&row.event),
                _ => None,
            })
            .collect();
        assert!(
            matches!(
                activity.as_slice(),
                [
                    WbEvent::TurnStart { turn_id: start },
                    WbEvent::TurnEnd { turn_id: end, status: TurnStatus::Error, error: Some(error), .. },
                    WbEvent::Error { text, .. }
                ] if start == end && error == text && text.contains(fact)
            ),
            "{case}: {recent:?}"
        );
        let message = recent
            .iter()
            .find(|row| matches!(&row.event, WbEvent::User { text, .. } if text == "Queued after the stop"))
            .expect("queued user message");
        assert!(
            !f.wb.reader().is_owed(&id, message.seq).expect("read owed status"),
            "{case}"
        );
        assert_eq!(f.host.launches.load(Ordering::Relaxed), 1, "{case}");
        assert_eq!(f.log("checks"), ["plan"], "{case}");
        assert_eq!(f.log("runs"), ["start"], "{case}");
        f.wb.shutdown().await;
    }
}

#[tokio::test]
async fn a_fork_from_an_earlier_turn_starts_with_a_seeded_prompt() {
    let f = Fixture::new();
    f.touch("complete-turns");
    let repo = f.root.path().join("project");
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["add", "marker"][..],
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.test",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ][..],
    ] {
        crate::git::git(&repo, args).expect("git fixture");
    }
    f.wb.set_worktree_roots(Some(f.root.path().join("worktrees")), None);
    let source =
        f.wb.create_thread(NewThread {
            text: "Earlier prompt".into(),
            ..f.new_thread()
        })
        .await
        .expect("source session")
        .id;
    let earlier = f.completed_turns(&source, 1).await[0];
    f.wb.send(&source, "Later prompt outside the fork")
        .await
        .expect("second turn");
    f.completed_turns(&source, 2).await;
    f.wb.checkpoint_written(&source).await;

    let fork =
        f.wb.fork_thread(&source, Some(earlier))
            .await
            .expect("fork earlier turn")
            .id;
    let record = f.wb.record(&fork).expect("fork record");
    assert!(record.fork_from.is_none());
    assert!(record.seed.is_some());
    f.wb.send(&fork, "First prompt in the fork").await.expect("start fork");
    f.completed_turns(&fork, 2).await;
    assert_eq!(f.log("runs"), ["start", "start"]);
    let prompt = f.prompt(2);
    assert!(
        prompt.contains("Earlier prompt") && prompt.contains("First prompt in the fork"),
        "{prompt}"
    );
    assert!(!prompt.contains("Later prompt outside the fork"), "{prompt}");
    f.wb.shutdown().await;
}

#[tokio::test]
async fn a_message_edit_can_resume_the_replacement_muse_conversation() {
    let f = Fixture::new();
    f.touch("complete-turns");
    let thread =
        f.wb.create_thread(NewThread {
            text: "Original prompt".into(),
            ..f.new_thread()
        })
        .await
        .expect("source session")
        .id;
    f.completed_turns(&thread, 1).await;
    let original = f
        .events(&thread)
        .into_iter()
        .find(|row| matches!(&row.event, WbEvent::User { text, .. } if text == "Original prompt"))
        .expect("original message");
    f.wb.rewind_message(&thread, original.seq)
        .await
        .expect("rewind for edit");
    assert!(f.events(&thread).iter().any(|row| matches!(
        row.event,
        WbEvent::Rewind { before, cursor: None, .. } if before == original.seq
    )));

    f.wb.send(&thread, "Edited prompt").await.expect("send replacement");
    f.completed_turns(&thread, 2).await;
    assert!(f.prompt(1).starts_with("Edited prompt"));

    f.settle(&thread).await;
    f.wb.resume(&thread).await.expect("resume after edit");
    f.completed_turns(&thread, 3).await;
    assert_eq!(f.log("runs"), ["start", "start", "resume"]);
    f.wb.shutdown().await;
}

#[tokio::test]
async fn a_replayed_rewind_starts_a_fresh_muse_conversation() {
    let f = Fixture::new();
    f.touch("complete-turns");
    let thread =
        f.wb.create_thread(NewThread {
            text: "Retained prompt before the cut".into(),
            ..f.new_thread()
        })
        .await
        .expect("source session")
        .id;
    f.completed_turns(&thread, 1).await;
    f.settle(&thread).await;
    let discarded =
        f.wb.append(
            &thread,
            WbEvent::User {
                text: "Discarded prompt".into(),
                images: vec![],
                from: None,
                inbox_ids: vec![],
            },
        )
        .expect("message to rewind");
    f.wb.append(
        &thread,
        WbEvent::Rewind {
            before: discarded.seq,
            cursor: Some("native cursor".into()),
            files: None,
        },
    )
    .expect("previous native rewind");
    f.wb.append(
        &thread,
        WbEvent::TurnEnd {
            turn_id: "failed-rewind".into(),
            status: TurnStatus::Error,
            cost_usd: None,
            duration_ms: 0,
            error: Some("Native rewind failed".into()),
            cursor: None,
        },
    )
    .expect("rewind used replay");
    assert_eq!(
        crate::conversation(&f.events(&thread), SessionAgent::Muse).1,
        Some(crate::Rewind::Replay)
    );

    f.wb.send(&thread, "First prompt after replay")
        .await
        .expect("start fresh");
    f.completed_turns(&thread, 2).await;
    assert_eq!(f.log("runs"), ["start", "start"]);
    let prompt = f.prompt(1);
    assert!(
        prompt.contains("Retained prompt before the cut") && prompt.contains("First prompt after replay"),
        "{prompt}"
    );
    assert!(!prompt.contains("Discarded prompt"), "{prompt}");

    f.settle(&thread).await;
    f.wb.resume(&thread).await.expect("resume after replay");
    f.completed_turns(&thread, 3).await;
    assert_eq!(f.log("runs"), ["start", "start", "resume"]);
    f.wb.shutdown().await;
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
    if [ -n "$FIXTURE_STDERR_HEADER" ]; then
        printf 'Fixture startup failed for %s\n' "$FIXTURE_STDERR_HEADER" >&2
        attempt=0
        while [ "$attempt" -lt 500 ]; do
            if [ -f "$HOME/exit-after-stderr" ]; then exit 1; fi
            attempt=$((attempt + 1))
            /bin/sleep 0.01
        done
        exit 1
    fi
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
    if [ -f "$HOME/add-hooks-on-open" ]; then
        /bin/mkdir .muse
        printf '{}' > .muse/hooks.json
    fi
    printf '{"jsonrpc":"2.0","id":%s,"result":{"session":{"sessionId":"018f0000-0000-7000-8000-000000000001","permissionState":{"profileId":":read-only"}}}}\n' "$id"
fi
while IFS= read -r line; do
    case "$line" in
        *'"method":"turn/start"'*)
            printf '%s\n' "$line" >> "$HOME/prompts"
            if [ -f "$HOME/complete-turns" ]; then
                request=${line#*'"id":'}
                request=${request%%,*}
                command=${line#*'"commandId":"'}
                command=${command%%'"'*}
                session=018f0000-0000-7000-8000-000000000001
                printf '{"jsonrpc":"2.0","id":%s,"result":{"turnId":"%s","disposition":"started"}}\n' "$request" "$command"
                printf '{"jsonrpc":"2.0","method":"turn/started","params":{"sessionId":"%s","turnId":"%s","commandId":"%s"}}\n' "$session" "$command" "$command"
                printf '{"jsonrpc":"2.0","method":"turn/completed","params":{"sessionId":"%s","turnId":"%s","terminal":"completed"}}\n' "$session" "$command"
            fi ;;
    esac
done
"#;
