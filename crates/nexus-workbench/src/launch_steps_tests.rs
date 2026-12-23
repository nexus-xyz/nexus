use std::sync::{OnceLock, Weak};

use super::*;
use crate::harness::{LaunchSteps, PayerCheck, SpawnFacts};
use tokio::sync::Notify;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Exit,
    MissingPipes,
    WithoutPayerCheck,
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
        assert_eq!(
            state.reaped,
            matches!(self.0.outcome, Outcome::Exit | Outcome::MissingPipes)
        );
        if let Some(pid) = state.pid {
            use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
            assert_eq!(
                kill(Pid::from_raw(pid.try_into().expect("PID")), None),
                Err(Errno::ESRCH)
            );
        }
        if cfg!(target_os = "linux") && self.0.outcome == Outcome::Exit {
            let pid = std::fs::read_to_string(self.0.root.join("leftover-pid")).expect("detached child started");
            let pid = pid.trim().parse().expect("child PID");
            assert!(
                nexus_process_tree::env_value(pid, run_mark::RUN_VAR).is_none(),
                "detached child still runs"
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

    fn test_launch_steps(
        &self,
        steps: Option<Box<dyn LaunchSteps>>,
        payer_check: PayerCheck,
    ) -> (Option<Box<dyn LaunchSteps>>, PayerCheck) {
        assert!(steps.is_none(), "Claude uses the default launch");
        let payer_check = if self.0.outcome == Outcome::WithoutPayerCheck {
            PayerCheck::BeforeSpawn
        } else {
            payer_check
        };
        (Some(Box::new(Steps(self.0.clone()))), payer_check)
    }

    fn end_local_run(&self, _: &str) {
        self.0.record("revoke");
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        if self.0.outcome != Outcome::WithoutPayerCheck {
            assert!(
                self.0.live().state().grant.is_none(),
                "arm's grant is revoked before ending the run"
            );
        }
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
    let mut script = String::from(
        r#"#!/bin/sh
if [ "$1" = auth ]; then
    printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai"}'
    exit 0
fi
: > "$HOME/started"
"#,
    );
    if cfg!(target_os = "linux") && outcome == Outcome::Exit {
        script.push_str(
            r#"
/usr/bin/setsid /bin/sh -c '
    trap ": > \"$HOME/leftover-term\"; while [ ! -f \"$HOME/leftover-release\" ]; do /bin/sleep 0.01; done; exit" TERM
    printf "%s\n" "$$" > "$HOME/leftover-pid"
    for i in $(/usr/bin/seq 500); do /bin/sleep 0.01; done
' </dev/null >/dev/null 2>&1 &
while [ ! -s "$HOME/leftover-pid" ]; do /bin/sleep 0.01; done
"#,
        );
    }
    process::write_fake_script(&root.join("prepared"), &script);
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
    if outcome == Outcome::MissingPipes {
        wb.inner
            .close_launch_stderr
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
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
        if cfg!(target_os = "linux") && outcome == Outcome::Exit {
            while !state.root.join("leftover-term").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            std::fs::write(state.root.join("leftover-release"), []).expect("release detached child");
        }
        while wb.is_live(&thread.id) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        thread
    })
    .await
    .expect("launch completed");
    if outcome != Outcome::MissingPipes {
        assert_eq!(state.root.join("started").exists(), outcome == Outcome::Exit);
    }
    assert_eq!(*state.trace.lock().expect("trace"), expected);
    let refusal = match outcome {
        Outcome::Refuse => Some("fixture refused spawn"),
        Outcome::WithoutPayerCheck => Some("Nexus could not confirm who pays for this session."),
        Outcome::MissingPipes => Some("Could not talk to the agent."),
        _ => None,
    };
    if let Some(message) = refusal {
        assert!(
            wb.events(&thread.id, 0)
                .expect("events")
                .iter()
                .any(|row| { matches!(&row.event, WbEvent::Error { text, .. } if text == message) })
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

#[tokio::test]
async fn a_missing_payer_check_refuses_the_spawn() {
    exercise(Outcome::WithoutPayerCheck, &["prepare", "revoke", "ended", "drop"]).await;
}

#[tokio::test]
async fn launch_steps_wait_for_reap_when_a_pipe_is_missing() {
    exercise(Outcome::MissingPipes, &["prepare", "revoke", "drop", "ended"]).await;
}
