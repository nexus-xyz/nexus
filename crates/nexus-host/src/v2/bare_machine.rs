//! A computer with no agents and no sign-in to GitHub, for tests. A call that asks each agent for its models runs the
//! ones that the computer has. They need real time, and a test's clock stands still. A call for a pull request runs
//! `gh`, which would comment and merge as the person who runs the tests.

use std::path::PathBuf;

use futures::future::BoxFuture;
use nexus_workbench::agent_switch::AgentSwitch;
use nexus_workbench::api::{AgentInfo, Machine};
use nexus_workbench::event::SessionAgent;

use crate::gateway::HeadlessMachine;

pub(super) struct BareMachine(pub(super) HeadlessMachine);

impl BareMachine {
    /// Where this computer's own `gh` is, in its home.
    pub(super) const GH: &str = "programs/gh";

    /// `machine`, with a `gh` that refuses everything. Rust finds no script for `gh` on Windows, so the tests that can
    /// reach it leave those calls out there.
    pub(super) fn new(machine: HeadlessMachine) -> BareMachine {
        #[cfg(unix)]
        {
            let gh = machine.home.join(Self::GH);
            let programs = gh.parent().expect("a folder");
            std::fs::create_dir(programs).expect("a folder");
            let no = ["/bin/false", "/usr/bin/false"];
            let no = no.iter().find(|program| std::path::Path::new(program).exists());
            std::os::unix::fs::symlink(no.expect("a program that fails"), &gh).expect("a gh");
        }
        BareMachine(machine)
    }
}

impl Machine for BareMachine {
    fn tool_path(&self) -> String {
        let programs = self.0.home.join(Self::GH);
        let programs = programs.parent().into_iter().map(PathBuf::from);
        let path = self.0.tool_path();
        let path = std::env::join_paths(programs.chain(std::env::split_paths(&path)));
        path.expect("a PATH").into_string().expect("text")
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
