//! A runner that shares its device's inbox with other runners (a CLI's service beside its own `nexus claude` runs)
//! claims only the commands of its own threads. The desktop claims every command.
use super::*;

/// The CLI service's host: it shares the device's inbox.
struct SharedHost(Arc<FakeBackend>);
impl Host for SharedHost {
    fn session_sync(&self) -> Option<Arc<dyn Backend>> {
        Some(self.0.clone())
    }
    fn shares_device_inbox(&self) -> bool {
        true
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no process".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

fn command(thread: &str) -> super::super::control::Command {
    super::super::control::Command {
        id: uuid::Uuid::new_v4().to_string(),
        thread_id: thread.into(),
        sender_device_id: "dev_phone".into(),
        expires_at: crate::now_ms() + 60_000,
        sent_at: None,
        action: super::super::control::Action::Stop,
    }
}

/// A command for `thread` that this computer refuses: claimed and rejected by whoever answers that thread.
fn refused(thread: &str) -> super::super::control::Refused {
    super::super::control::Refused {
        id: uuid::Uuid::new_v4().to_string(),
        thread_id: thread.into(),
        expires_at: crate::now_ms() + 60_000,
        reason: super::super::control::Refusal::UnknownSender,
        verified: false,
    }
}

/// Claims attempted for a store with one thread of its own, with a command for it and one for another run's thread,
/// then a refused command for the other run's thread.
async fn claims(shares: bool) -> (Vec<String>, String, String) {
    let root = std::env::temp_dir().join(format!("nexus-shared-inbox-{}", uuid::Uuid::new_v4()));
    let backend = FakeBackend::new("user-a");
    backend.controls.store(true, Ordering::SeqCst);
    backend.gateway_trust.store(true, Ordering::SeqCst);
    let host: Arc<dyn Host> = if shares {
        Arc::new(SharedHost(backend.clone()))
    } else {
        Arc::new(TestHost(Mutex::new(Some(backend.clone()))))
    };
    let wb = Workbench::new(
        Store::open(&root.join("test.sqlite3")).expect("store"),
        host,
        Config {
            scope: backend.identity.scope.clone(),
            shell: crate::process::Shell::sh(),
            ..Config::default()
        },
    )
    .expect("workbench");
    // The person turned Remote control on here: Gateway's trust alone leaves it off.
    wb.set_code_control(true).expect("on");
    wb.store()
        .insert_thread(&record("own", &backend.identity.scope))
        .expect("thread");
    wb.register_session_sync("own", Some(&backend.identity));
    let own = wb.store().sync_target("own").expect("target").expect("bound").sync_id;
    let other = uuid::Uuid::new_v4().to_string();
    *backend.inbox.lock().expect("inbox") = vec![command(&other), command(&own)];
    *backend.refused.lock().expect("refused") = vec![refused(&other)];
    wb.control_sessions_once().await;
    let claimed = backend.claims.lock().expect("claims").clone();
    let _ = std::fs::remove_dir_all(root);
    (claimed, own, other)
}

#[tokio::test]
async fn a_runner_that_shares_its_inbox_claims_only_its_own_threads_commands() {
    let (claimed, own, _) = claims(true).await;
    assert_eq!(
        claimed,
        vec![own],
        "another run's commands, refused ones too, are left to it"
    );
}

#[tokio::test]
async fn the_desktop_claims_every_command_in_its_inbox() {
    let (claimed, own, other) = claims(false).await;
    assert_eq!(claimed, vec![other.clone(), own, other]);
}
