//! A second message, sent while the run is there and its first message has no turn yet.

use super::*;
use crate::harness::{LaunchSteps, PayerCheck};
use crate::queued_delivery::Queue;
use tokio::sync::Notify;

/// Holds the start open just before the first message gets its turn, for as long as a second one takes to come.
struct Slow(Arc<Notify>);

impl LaunchSteps for Slow {
    fn refuse_start(&self, _: &driver::Start) -> Result<()> {
        self.0.notify_one();
        std::thread::sleep(Duration::from_millis(500));
        Ok(())
    }
}

/// No agent starts here.
struct Down(Arc<Notify>);

impl Host for Down {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("Gateway is down.".into()) })
    }

    fn test_launch_steps(
        &self,
        _: Option<Box<dyn LaunchSteps>>,
        payer_check: PayerCheck,
    ) -> (Option<Box<dyn LaunchSteps>>, PayerCheck) {
        (Some(Box::new(Slow(self.0.clone()))), payer_check)
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn emit(&self, _: Emit) {}

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_message_that_starts_a_run_has_the_first_turn() {
    let dir = tempfile::tempdir().expect("a folder");
    let folder = dir.path().join("project");
    std::fs::create_dir(&folder).expect("a project");
    let there = Arc::new(Notify::new());
    let config = Config {
        scope: SessionScope::local_text().into(),
        ..Config::default()
    };
    let store = Store::open(&dir.path().join("store.sqlite3")).expect("a store");
    let workbench = Workbench::new(store, Arc::new(Down(there.clone())), config).expect("a workbench");
    let project = workbench.add_project(&folder).expect("a project");
    let new = NewThread {
        project_id: project.id,
        agent: SessionAgent::Claude,
        via: Via::Subscription,
        permission_mode: PermissionMode::Default,
        model: None,
        effort: None,
        text: "first".into(),
        images: vec![],
        worktree: None,
        parent: None,
        orchestration: false,
        name: None,
        fast: false,
        provider: None,
    };
    let runner = workbench.clone();
    let start = nexus_task::spawn(async move { runner.create_thread(new).await });
    there.notified().await;
    let id = workbench.threads().expect("sessions").remove(0).id;
    workbench.send(&id, "second").await.expect("sent");
    start.await.expect("the start").expect("a session");
    for _ in 0..400 {
        if !workbench.is_live(&id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let events = workbench.events(&id, 0).expect("events");
    let rows: Vec<_> = events.iter().map(|row| (row.seq, row.at, row.event.clone())).collect();
    let waiting: Vec<String> = Queue::of(&rows).waiting.into_iter().map(|(_, text)| text).collect();
    assert_eq!(waiting, ["second"], "the first failed with its turn: {events:#?}");
    workbench.shutdown().await;
}
