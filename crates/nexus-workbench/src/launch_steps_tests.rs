use std::sync::{OnceLock, Weak};

use super::*;
use crate::harness::{LaunchSteps, SpawnFacts};
use tokio::sync::Notify;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Exit,
    Stop,
    Refuse,
}

struct State {
    root: PathBuf,
    outcome: Outcome,
    workbench: OnceLock<Weak<Inner>>,
    thread: OnceLock<String>,
    live: OnceLock<Weak<Live>>,
    trace: Mutex<Vec<&'static str>>,
    checking: Notify,
}

impl State {
    fn registered(&self) -> Arc<Live> {
        let inner = self.workbench.get().expect("workbench").upgrade().expect("still alive");
        Workbench { inner }
            .live(self.thread.get().expect("launch recorded"))
            .expect("run is still registered")
    }

    fn live(&self) -> Arc<Live> {
        self.live
            .get()
            .expect("prepare recorded the run")
            .upgrade()
            .expect("run lives through cleanup")
    }

    fn record(&self, event: &'static str) {
        self.trace.lock().expect("trace").push(event);
    }
}

struct Steps(Arc<State>);

impl LaunchSteps for Steps {
    fn prepare_spawn(&mut self, spawn: &mut Spawn, _: &mut dyn Protocol, _: &SpawnFacts<'_>) -> Result<()> {
        assert!(spawn.env.contains_key(orchestra::TOKEN_VAR), "prepare follows arm");
        let live = self.0.registered();
        assert!(live.state().grant.is_some());
        assert!(self.0.live.set(Arc::downgrade(&live)).is_ok());
        self.0.record("prepare");
        if self.0.outcome == Outcome::Refuse {
            return Err("fixture refused spawn".into());
        }
        spawn.program.set_file_name("prepared");
        Ok(())
    }

    fn before_spawn<'a>(&'a mut self, _: &'a Spawn, _: &'a Spawn) -> Option<BoxFuture<'a, Result<()>>> {
        if self.0.outcome != Outcome::Stop {
            return None;
        }
        Some(Box::pin(async {
            self.0.checking.notify_one();
            std::future::pending().await
        }))
    }
}

impl Drop for Steps {
    fn drop(&mut self) {
        let live = self.0.live();
        let state = live.state();
        assert!(!state.done, "drop precedes finish");
        assert_eq!(state.reaped, self.0.outcome == Outcome::Exit);
        if let Some(pid) = state.pid {
            use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
            assert_eq!(
                kill(Pid::from_raw(pid.try_into().expect("PID")), None),
                Err(Errno::ESRCH)
            );
        }
        self.0.record("drop");
    }
}

struct FixtureHost(Arc<State>);

impl Host for FixtureHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        assert!(self.0.thread.set(request.thread_id).is_ok());
        let program = self.0.root.join("unprepared");
        let env = HashMap::from([("HOME".into(), self.0.root.to_string_lossy().into_owned())]);
        Box::pin(async move {
            Ok(Launch {
                spawn: Spawn {
                    program,
                    args: request.args,
                    cwd: request.cwd,
                    env,
                },
                nexus_session: Some("fixture-session".into()),
                local_run: Some("fixture-run".into()),
                session_mcp: Default::default(),
                attribution: None,
                subscription_usage: None,
                local_provider: None,
                model: None,
            })
        })
    }

    fn test_launch_steps(&self, steps: Option<Box<dyn LaunchSteps>>) -> Option<Box<dyn LaunchSteps>> {
        assert!(steps.is_none(), "Claude uses the default launch");
        Some(Box::new(Steps(self.0.clone())))
    }

    fn end_local_run(&self, _: &str) {
        self.0.record("revoke");
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        assert!(
            self.0.live().state().grant.is_none(),
            "arm's grant is revoked before ending the run"
        );
        self.0.record("ended");
        Box::pin(async { true })
    }

    fn emit(&self, _: Emit) {}

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
}

async fn exercise(outcome: Outcome, expected: &[&str]) {
    let dir = tempfile::tempdir().expect("fixture");
    let root = dir.path().to_owned();
    let folder = root.join("project");
    std::fs::create_dir(&folder).expect("project");
    process::write_fake_script(
        &root.join("prepared"),
        r#"#!/bin/sh
if [ "$1" = auth ]; then
    printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai"}'
    exit 0
fi
: > "$HOME/started"
"#,
    );
    let state = Arc::new(State {
        root,
        outcome,
        workbench: OnceLock::new(),
        thread: OnceLock::new(),
        live: OnceLock::new(),
        trace: Mutex::new(vec![]),
        checking: Notify::new(),
    });
    let wb = Workbench::new(
        Store::open(&dir.path().join("store.sqlite3")).expect("store"),
        Arc::new(FixtureHost(state.clone())),
        Config {
            scope: SessionScope::local_text().into(),
            terminal: true,
            ..Config::default()
        },
    )
    .expect("workbench");
    assert!(state.workbench.set(Arc::downgrade(&wb.inner)).is_ok());
    let project = wb.add_project(&folder).expect("project");
    let new = NewThread {
        project_id: project.id,
        agent: SessionAgent::Claude,
        via: Via::Subscription,
        permission_mode: PermissionMode::Default,
        model: None,
        effort: None,
        text: "hello".into(),
        images: vec![],
        worktree: None,
        parent: None,
        orchestration: false,
        name: None,
        fast: false,
        provider: None,
    };
    let runner = wb.clone();
    let start = nexus_task::spawn(async move { runner.create_thread(new).await });
    let thread = tokio::time::timeout(Duration::from_secs(5), async {
        if outcome == Outcome::Stop {
            state.checking.notified().await;
            wb.stop(state.thread.get().expect("starting thread")).expect("stop");
        }
        let thread = start.await.expect("start task").expect("session");
        while wb.is_live(&thread.id) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        thread
    })
    .await
    .expect("launch completed");
    assert_eq!(state.root.join("started").exists(), outcome == Outcome::Exit);
    assert_eq!(*state.trace.lock().expect("trace"), expected);
    if outcome == Outcome::Refuse {
        assert!(
            wb.events(&thread.id, 0)
                .expect("events")
                .iter()
                .any(|row| { matches!(&row.event, WbEvent::Error { text, .. } if text == "fixture refused spawn") })
        );
    }
    wb.shutdown().await;
}

#[tokio::test]
async fn launch_steps_drop_after_reap_and_before_finish() {
    exercise(Outcome::Exit, &["prepare", "revoke", "drop", "ended"]).await;
}

#[tokio::test]
async fn launch_steps_drop_when_stopped_before_spawn() {
    exercise(Outcome::Stop, &["prepare", "revoke", "drop", "ended"]).await;
}

#[tokio::test]
async fn failed_prepare_undoes_arm_and_drops_steps() {
    exercise(Outcome::Refuse, &["prepare", "revoke", "ended", "drop"]).await;
}
