//! What a session's agent runs with for its permission mode: the agent's own settings, by the agent's own names, from
//! its harness's mode table ([`crate::harness::Harness::mode_settings`]). A session's `permissionMode` is the mode asked
//! for; this is how the agent runs it. Per-agent settings come from the workbench that runs the session.

use serde_json::{Map, Value};

use crate::Workbench;
use crate::event::{PermissionMode, SessionAgent, ThreadSummary};
use crate::harness::{ModeSettings, RunFacts, harness};

/// The agent's settings for `mode` on a run with `facts`, as a JSON object of name to value:
/// `{"--permission-mode": "auto"}`. An agent with no setting for the mode gives `{}`.
pub fn runs_as(agent: SessionAgent, mode: PermissionMode, facts: &RunFacts) -> Value {
    settings_value(harness(agent).mode_settings(mode, facts))
}

fn settings_value(ModeSettings(settings): ModeSettings) -> Value {
    Value::Object(
        settings
            .into_iter()
            .map(|(name, value)| (name.to_owned(), Value::String(value)))
            .collect::<Map<_, _>>(),
    )
}

impl Workbench {
    /// What this workbench's next agent run reads besides the session's settings.
    pub fn run_facts(&self) -> RunFacts {
        RunFacts {
            sandbox: self.inner.host.antigravity_sandbox(),
            auto_offered: self.agy_auto(&None),
            opencode_mcp_reads: None,
            app_tools: None,
        }
    }

    /// Reports the running process's settings, or the next launch's settings if the agent is stopped.
    pub fn runs_as(&self, thread: &ThreadSummary) -> Value {
        let mut facts = self.run_facts();
        facts.auto_offered = self.agy_auto(&thread.account);
        facts.opencode_mcp_reads = self.live_opencode_mcp_reads(&thread.id);
        if let Some(live) = self.live(&thread.id) {
            let state = live.state();
            facts.app_tools = state
                .grant
                .as_ref()
                .map(|grant| grant.toolsets)
                .filter(|tools| tools.crew || tools.report || tools.terminal);
            if let Some(launch) = live.antigravity_launch
                && state.spawned
                && !state.reaped
            {
                let auto = state.agy_auto_offered;
                let expected = self.antigravity_launch_needed(thread.permission_mode, auto);
                return settings_value(launch.mode_settings(thread.permission_mode, auto, facts.app_tools, expected));
            }
        }
        runs_as(thread.agent, thread.permission_mode, &facts)
    }

    pub(crate) fn live_opencode_mcp_reads(&self, thread: &str) -> Option<bool> {
        let live = self.live(thread)?;
        let state = live.state();
        if state.spawned && !state.reaped {
            state.opencode_mcp_reads
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::future::BoxFuture;
    use serde_json::json;

    use super::*;
    use crate::event::Usage;
    use crate::store::Store;
    use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Result};

    /// A host with the Antigravity Sandbox switch on, which never launches.
    struct Sandboxed;
    impl Host for Sandboxed {
        fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
            Box::pin(async { panic!("the fixture never launches") })
        }
        fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &Usage) -> Option<f64> {
            None
        }
        fn antigravity_sandbox(&self) -> bool {
            true
        }
        fn emit(&self, _: Emit) {}
    }

    fn thread(agent: &str, mode: &str) -> ThreadSummary {
        serde_json::from_value(json!({
            "id": "t", "projectId": "p", "title": "t", "agent": agent, "model": null,
            "permissionMode": mode, "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 0, "updatedAt": 0, "archived": false,
        }))
        .expect("a summary")
    }

    #[tokio::test]
    async fn a_session_runs_as_its_harness_says_with_this_workbenchs_facts() {
        let store = Store::in_memory().expect("an in-memory store");
        let wb = Workbench::new(store, Arc::new(Sandboxed), Config::default()).expect("a workbench");
        // Compared with the harness's own table, which mode_tests.rs pins: this pins what reaches it.
        let agy = thread("antigravity", "auto");
        for offered in [None, Some(false), Some(true)] {
            let mut cached = wb.inner.agy_auto.lock().expect("agy_auto");
            cached.clear();
            if let Some(offered) = offered {
                cached.insert(None, offered);
            }
            drop(cached);
            let facts = RunFacts {
                sandbox: true,
                auto_offered: offered,
                opencode_mcp_reads: None,
                app_tools: None,
            };
            assert_eq!(wb.run_facts(), facts, "{offered:?}");
            let ModeSettings(expected) = harness(SessionAgent::Antigravity).mode_settings(PermissionMode::Auto, &facts);
            let expected: Map<String, Value> = expected
                .into_iter()
                .map(|(name, value)| (name.to_owned(), Value::String(value)))
                .collect();
            assert_eq!(wb.runs_as(&agy), Value::Object(expected), "{offered:?}");
        }
        assert_eq!(
            wb.runs_as(&thread("claude", "auto")),
            json!({"--permission-mode": "auto"})
        );
    }
}
