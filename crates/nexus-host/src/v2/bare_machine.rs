//! A computer with no agents (until a test installs Claude Code) and no sign-in to GitHub, for tests. A call that asks each agent for its models runs the
//! ones that the computer has. They need real time, and a test's clock stands still. A call for a pull request runs
//! `gh`, which would comment and merge as the person who runs the tests.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::future::BoxFuture;
use nexus_workbench::agent_switch::AgentSwitch;
use nexus_workbench::api::{AgentInfo, Machine};
use nexus_workbench::event::SessionAgent;

use crate::gateway::HeadlessMachine;

pub(super) struct BareMachine {
    machine: HeadlessMachine,
    claude: Arc<AtomicBool>,
}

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
        BareMachine {
            machine,
            claude: Arc::default(),
        }
    }

    /// Whether the computer has Claude Code, for a test to set.
    pub(super) fn claude(&self) -> Arc<AtomicBool> {
        self.claude.clone()
    }
}

impl Machine for BareMachine {
    fn tool_path(&self) -> String {
        let programs = self.machine.home.join(Self::GH);
        let programs = programs.parent().into_iter().map(PathBuf::from);
        let path = self.machine.tool_path();
        let path = std::env::join_paths(programs.chain(std::env::split_paths(&path)));
        path.expect("a PATH").into_string().expect("text")
    }

    fn home(&self) -> Result<PathBuf, String> {
        self.machine.home()
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: (agent == SessionAgent::Claude && self.claude.load(Ordering::Relaxed))
                .then(|| "/fixture/claude".into()),
            version: None,
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        self.machine.subscriptions_allowed()
    }

    fn subscriptions_check(&self) -> BoxFuture<'static, Result<bool, String>> {
        self.machine.subscriptions_check()
    }

    fn switch_refusal(&self, target: &AgentSwitch) -> Option<String> {
        self.machine.switch_refusal(target)
    }
}
