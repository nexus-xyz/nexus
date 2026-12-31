//! A workbench that runs real commands in the shared terminal, for tests on every platform.
use crate::event::Usage;
use crate::process::Shell;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;

use super::tests::terminal_test_store;

pub(crate) const THREAD: &str = "pager";

struct NoHost;
impl Host for NoHost {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { panic!("terminal fixture never launches an agent") })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
    fn marks_commits(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { false })
    }
}

/// A workbench whose one session has `mode` as its permission mode.
pub(crate) fn workbench(mode: &str) -> Workbench {
    workbench_with_threads(mode, &[THREAD])
}

pub(crate) fn workbench_with_threads(mode: &str, threads: &[&str]) -> Workbench {
    let store = terminal_test_store("scope", mode, threads);
    Workbench::new(
        store,
        Arc::new(NoHost),
        Config {
            terminal: true,
            scope: "scope".into(),
            shell: Shell::sh(),
            ..Config::default()
        },
    )
    .expect("fixture workbench")
}

/// Reads `id` until it ends, and returns the last read with all of its output.
pub(crate) async fn finish(wb: &Workbench, id: &Value) -> (Value, String) {
    finish_in_thread(wb, THREAD, id).await
}

pub(crate) async fn finish_in_thread(wb: &Workbench, thread: &str, id: &Value) -> (Value, String) {
    let mut output = String::new();
    let mut after = 0;
    for _ in 0..30 {
        let read = wb
            .terminal(thread, "read", json!({"id":id, "after":after, "wait_ms":1000}), false)
            .await
            .expect("read the command");
        output.push_str(read["output"].as_str().unwrap_or_default());
        after = read["next"].as_u64().expect("next cursor");
        if !matches!(read["terminal"]["status"].as_str(), Some("starting" | "running")) {
            return (read, output);
        }
    }
    panic!("the command did not end in 30 s");
}
