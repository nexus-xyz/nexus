use super::*;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PathTaken {
    NativeFallback,
    NativeUnrelated,
    CancelBeforeLaunch,
    CancelAfterLaunch,
    PayerReadFailed,
    PayerRejected,
    SpawnFailed,
    SaveFailed,
    MissingPipes,
    Exited,
    #[cfg(any(feature = "vibe", feature = "copilot"))]
    SharedPayer(SessionAgent),
    #[cfg(feature = "muse")]
    Muse(bool),
}

struct LocalHost {
    path: PathTaken,
    workbench: OnceLock<std::sync::Weak<Inner>>,
    root: PathBuf,
    launches: AtomicUsize,
    ended: Mutex<Vec<String>>,
    /// Whether a run still held its tool grant when the host heard that its local run ended.
    granted_at_end: Mutex<Vec<bool>>,
    revoked: Notify,
}

impl LocalHost {
    fn workbench(&self) -> Workbench {
        let inner = self
            .workbench
            .get()
            .expect("workbench")
            .upgrade()
            .expect("workbench still alive");
        Workbench { inner }
    }

    fn cancel(&self, id: &str) {
        let workbench = self.workbench();
        let live = workbench.live(id).expect("registered start");
        assert_eq!(workbench.stop_live(&live, StopReason::Stop, None), Some(false));
    }
}

impl Host for LocalHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        match self.path {
            PathTaken::CancelAfterLaunch => self.cancel(&request.thread_id),
            PathTaken::PayerReadFailed => {
                // The first payer read happened before launch. Fail only the second read.
                rusqlite::Connection::open(self.root.join("store.sqlite3"))
                    .expect("test store")
                    .execute_batch("drop table computer_required_payers")
                    .expect("fail the second payer read");
            }
            _ => {}
        }
        let program = self.root.join("fake-agent");
        let env = HashMap::from([("HOME".into(), self.root.to_string_lossy().into_owned())]);
        let mut session_mcp = mcp_servers::SessionMcp::default();
        if request.agent == SessionAgent::Codex {
            session_mcp.left_out.push("db".into());
        }
        let args = match request.agent {
            #[cfg(feature = "muse")]
            SessionAgent::Muse => request.args,
            _ => Vec::new(),
        };
        Box::pin(async move {
            Ok(Launch {
                spawn: Spawn {
                    program,
                    args,
                    env,
                    cwd: request.cwd,
                },
                attribution: None,
                nexus_session: None,
                subscription_usage: None,
                local_run: Some("local_test".into()),
                local_provider: None,
                model: None,
                session_mcp,
            })
        })
    }

    fn end_local_run(&self, id: &str) {
        if matches!(self.path, PathTaken::PayerReadFailed | PathTaken::PayerRejected) {
            let lives: Vec<_> = self
                .workbench()
                .inner
                .live
                .lock()
                .expect("lives")
                .values()
                .cloned()
                .collect();
            let granted = lives.iter().any(|live| live.state().grant.is_some());
            self.granted_at_end.lock().expect("grants").push(granted);
        }
        self.ended.lock().expect("revocations").push(id.into());
        self.revoked.notify_one();
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("a local run reached Gateway cleanup");
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, emitted: Emit) {
        if self.path == PathTaken::CancelBeforeLaunch
            && let Emit::Event(StoredEvent {
                thread_id,
                event: WbEvent::TurnStart { .. },
                ..
            }) = emitted
        {
            self.cancel(&thread_id);
        }
    }
}

async fn exercise(path: PathTaken) {
    let root = std::env::temp_dir().join(format!("nexus-local-run-{}", uuid::Uuid::new_v4()));
    let project_dir = root.join("project");
    std::fs::create_dir_all(&project_dir).expect("test directory");
    let (agent, mode, muse) = match path {
        PathTaken::NativeFallback | PathTaken::NativeUnrelated => (SessionAgent::Codex, PermissionMode::Default, None),
        #[cfg(feature = "muse")]
        PathTaken::Muse(trusted) => (SessionAgent::Muse, PermissionMode::Plan, Some(trusted)),
        #[cfg(any(feature = "vibe", feature = "copilot"))]
        PathTaken::SharedPayer(agent) => (agent, PermissionMode::Default, None),
        _ => (SessionAgent::Claude, PermissionMode::Default, None),
    };
    let codex = matches!(path, PathTaken::NativeFallback | PathTaken::NativeUnrelated);
    if !codex && path != PathTaken::SpawnFailed {
        let auth_method = if path == PathTaken::PayerRejected {
            "api_key"
        } else {
            "claude.ai"
        };
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = auth ]; then printf '%s\\n' '{{\"loggedIn\":true,\"authMethod\":\"{auth_method}\"}}'; exit 0; fi\nexit 0\n"
        );
        process::write_fake_script(&root.join("fake-agent"), &script);
    }
    if muse.is_some() {
        let profile = root.join(".config/muse");
        std::fs::create_dir_all(&profile).expect("Muse profile");
        std::fs::write(
            profile.join("trust.json"),
            serde_json::json!({
                "schema_version":1,"projects":{(project_dir.to_string_lossy().into_owned()):{"decision":"trusted"}}
            })
            .to_string(),
        )
        .expect("saved trust");
        std::fs::create_dir(project_dir.join(".muse")).expect("project settings");
        std::fs::write(project_dir.join(".muse/hooks.json"), "{}").expect("project hooks");
        process::write_fake_script(
            &root.join("fake-agent"),
            r#"#!/bin/sh
[ "$1" = serve ] || exit 1
if [ "$MUSE_NO_AUTO_UPDATE" = 1 ]; then
    read -r line
    printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"serverInfo":{"version":"1.5.1"},"schema":{"version":1}}}'
    read -r line
    read -r line
    printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"state":"accountLogin","credentialRequired":true}}'
    read -r line
    printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"subscriptionActive":true,"tierName":"Test Plan"}}'
else
    printf '%s\n' "$@" > "$HOME/agent-started"
fi
"#,
        );
    }
    if codex {
        let name = if path == PathTaken::NativeFallback {
            "db"
        } else {
            "other"
        };
        std::fs::create_dir(root.join(".codex")).expect("create the fake Codex profile");
        std::fs::write(
            root.join(".codex/config.toml"),
            format!("[mcp_servers.{name}]\ncommand = 'fake-native'\n"),
        )
        .expect("write the native server fixture");
        process::write_fake_script(
            &root.join("fake-agent"),
            r#"#!/bin/sh
if [ "$1" = login ]; then echo 'Logged in using ChatGPT'; exit 0; fi
: > "$HOME/agent-started"
"#,
        );
    }
    let db = root.join("store.sqlite3");
    let host = Arc::new(LocalHost {
        path,
        workbench: OnceLock::new(),
        root: root.clone(),
        launches: AtomicUsize::new(0),
        ended: Mutex::new(Vec::new()),
        granted_at_end: Mutex::new(Vec::new()),
        revoked: Notify::new(),
    });
    let config = Config {
        scope: session_scope::SessionScope::local_text().into(),
        instructions: Some(root.join("instructions")),
        terminal: muse.is_some(),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::open(&db).expect("store"), host.clone(), config).expect("workbench");
    host.workbench
        .set(Arc::downgrade(&workbench.inner))
        .expect("one workbench");
    if path == PathTaken::SaveFailed {
        rusqlite::Connection::open(db)
            .expect("test store")
            .execute_batch(
                "create trigger fail_session_write before insert on events
             when json_extract(new.body, '$.kind') = 'session'
             begin select raise(abort, 'test session save failure'); end;",
            )
            .expect("fail the spawned session's event write");
    }
    if path == PathTaken::MissingPipes {
        workbench.inner.close_launch_stderr.store(true, Ordering::SeqCst);
    }
    let project = workbench.add_project(&project_dir).expect("project");
    #[cfg(feature = "vibe")]
    if agent == SessionAgent::Vibe {
        std::os::unix::fs::symlink(root.join("fake-agent"), root.join("vibe-acp")).expect("Vibe ACP fixture");
    }
    #[cfg(any(feature = "vibe", feature = "copilot"))]
    if matches!(path, PathTaken::SharedPayer(_)) {
        workbench
            .set_claude_trust(&project.id, true)
            .expect("fixture project trust");
    }
    if let Some(trusted) = muse {
        workbench
            .set_claude_trust(&project.id, trusted)
            .expect("Nexus project trust");
    }
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        workbench.create_thread(NewThread {
            project_id: project.id,
            agent,
            model: None,
            permission_mode: mode,
            effort: None,
            via: Via::Subscription,
            provider: None,
            text: "hello".into(),
            images: Vec::new(),
            worktree: None,
            parent: None,
            orchestration: false,
            name: None,
            fast: false,
        }),
    )
    .await
    .expect("start should finish promptly");

    assert_eq!(
        host.launches.load(Ordering::SeqCst),
        usize::from(path != PathTaken::CancelBeforeLaunch)
    );
    if path == PathTaken::CancelBeforeLaunch {
        assert!(host.ended.lock().expect("revocations").is_empty());
    } else {
        tokio::time::timeout(std::time::Duration::from_secs(5), host.revoked.notified())
            .await
            .expect("local run revoked");
        assert_eq!(*host.ended.lock().expect("revocations"), ["local_test"]);
    }
    if matches!(path, PathTaken::PayerReadFailed | PathTaken::PayerRejected) {
        // The tools go before the host hears that the run ended, as on every launch that never spawns.
        assert_eq!(*host.granted_at_end.lock().expect("grants"), [false]);
    }
    if path == PathTaken::PayerReadFailed {
        // The session says why once, in its log: the send does not also fail with the same error.
        let thread = result.expect("the send succeeds; its turn failed");
        let events = workbench.events(&thread.id, 0).expect("events");
        let errors: Vec<_> = events
            .iter()
            .filter_map(|event| match &event.event {
                WbEvent::Error { text, detail, .. } => Some((text.as_str(), detail.as_deref().unwrap_or_default())),
                _ => None,
            })
            .collect();
        assert!(
            matches!(&errors[..], [(UNSAVED, detail)] if detail.contains("computer_required_payers")),
            "{errors:?}"
        );
        // The run ends: a later send or stop must not find a launch that never spawned.
        let registered = workbench.inner.live.lock().expect("lives").len();
        assert_eq!(registered, 0, "the failed launch stayed registered");
        workbench.shutdown().await;
    } else {
        let thread = result.expect("created session");
        let events = workbench.events(&thread.id, 0).expect("events");
        let errors: Vec<_> = events
            .iter()
            .filter_map(|event| match &event.event {
                WbEvent::Error { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        match path {
            PathTaken::CancelBeforeLaunch | PathTaken::CancelAfterLaunch => {
                assert!(events.iter().any(|event| matches!(
                    event.event,
                    WbEvent::TurnEnd {
                        status: TurnStatus::Interrupted,
                        ..
                    }
                )));
                assert!(errors.is_empty(), "{errors:?}");
            }
            PathTaken::PayerRejected => assert_eq!(errors, ["Switch Claude Code to a subscription, then try again."]),
            PathTaken::SpawnFailed => assert!(
                errors.iter().any(|error| error.starts_with("Could not start ")),
                "{errors:?}"
            ),
            PathTaken::SaveFailed => assert_eq!(errors, [UNSAVED]),
            PathTaken::MissingPipes => assert_eq!(errors, ["Could not talk to the agent."]),
            PathTaken::NativeFallback => {
                assert!(!root.join("agent-started").exists(), "the native server could start");
                assert!(errors.iter().any(|error| error.contains("MCP")), "{errors:?}");
            }
            PathTaken::NativeUnrelated | PathTaken::Exited => assert!(
                events
                    .iter()
                    .any(|event| matches!(event.event, WbEvent::Session { .. }))
            ),
            #[cfg(any(feature = "vibe", feature = "copilot"))]
            PathTaken::SharedPayer(_) => assert!(
                events
                    .iter()
                    .any(|event| matches!(event.event, WbEvent::Session { .. })),
                "{errors:?}"
            ),
            #[cfg(feature = "muse")]
            PathTaken::Muse(true) => assert_eq!(
                std::fs::read_to_string(root.join("agent-started")).expect("Muse started"),
                "serve\n--disable-shell\n--trust-workspace\n"
            ),
            #[cfg(feature = "muse")]
            PathTaken::Muse(false) => {
                assert!(!root.join("agent-started").exists());
                assert!(errors.iter().any(|text| text.contains("hooks.json")));
            }
            PathTaken::PayerReadFailed => unreachable!(),
        }
        workbench.shutdown().await;
    }
    drop(workbench);
    std::fs::remove_dir_all(root).expect("remove test directory");
}

#[tokio::test]
async fn local_runs_cancel_before_a_grant_is_issued_or_revoke_it_after_launch() {
    exercise(PathTaken::CancelBeforeLaunch).await;
    exercise(PathTaken::CancelAfterLaunch).await;
}

#[tokio::test]
async fn local_runs_revoke_the_grant_on_payer_read_failure_or_rejection() {
    exercise(PathTaken::PayerReadFailed).await;
    exercise(PathTaken::PayerRejected).await;
}

#[tokio::test]
async fn local_runs_revoke_the_grant_on_spawn_save_or_pipe_failure() {
    exercise(PathTaken::SpawnFailed).await;
    exercise(PathTaken::SaveFailed).await;
    exercise(PathTaken::MissingPipes).await;
}

#[tokio::test]
async fn local_runs_revoke_the_grant_on_process_exit() {
    exercise(PathTaken::Exited).await;
}

#[tokio::test]
async fn codex_skipped_server_does_not_fall_back_to_a_native_profile() {
    exercise(PathTaken::NativeUnrelated).await;
    exercise(PathTaken::NativeFallback).await;
}

#[cfg(feature = "muse")]
#[tokio::test]
async fn muse_uses_project_trust_and_the_terminal_grant_before_spawn() {
    exercise(PathTaken::Muse(true)).await;
    exercise(PathTaken::Muse(false)).await;
}

#[cfg(feature = "vibe")]
#[tokio::test]
async fn vibe_reaches_spawn_through_the_shared_payer_path() {
    exercise(PathTaken::SharedPayer(SessionAgent::Vibe)).await;
}

#[cfg(feature = "copilot")]
#[tokio::test]
async fn copilot_reaches_spawn_through_the_shared_payer_path() {
    exercise(PathTaken::SharedPayer(SessionAgent::Copilot)).await;
}
