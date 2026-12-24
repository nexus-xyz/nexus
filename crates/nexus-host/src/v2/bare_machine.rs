//! A computer with no agents, for tests. A call that asks each agent for its models runs the ones that the computer
//! has. They need real time, and a test's clock stands still.

use std::path::PathBuf;

use futures::future::BoxFuture;
use nexus_workbench::agent_switch::AgentSwitch;
use nexus_workbench::api::{AgentInfo, Machine};
use nexus_workbench::event::SessionAgent;

use crate::gateway::HeadlessMachine;

pub(super) struct BareMachine(pub(super) HeadlessMachine);

impl Machine for BareMachine {
    fn tool_path(&self) -> String {
        self.0.tool_path()
    }

    fn home(&self) -> Result<PathBuf, String> {
        self.0.home()
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: None,
            version: None,
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        self.0.subscriptions_allowed()
    }

    fn subscriptions_check(&self) -> BoxFuture<'static, Result<bool, String>> {
        self.0.subscriptions_check()
    }

    fn switch_refusal(&self, target: &AgentSwitch) -> Option<String> {
        self.0.switch_refusal(target)
    }
}
