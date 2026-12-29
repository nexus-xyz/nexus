use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
};

use tokio::sync::{broadcast, mpsc, watch};
use uuid::Uuid;

use super::LaunchRequest;
use crate::{Result, UpdateActivity, Workbench, acp_profile::Profiles, event::WbEvent};

mod approvals;
use approvals::Approvals;
mod shown;
pub use shown::Admitted;
use shown::Shown;
pub(crate) use shown::Waits;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod group;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod session;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use session::DispatchedApproval;
#[cfg(all(feature = "local-acp-test-support", any(target_os = "linux", target_os = "macos")))]
pub use session::tests as runtime_tests;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod launch_setup;
#[cfg(target_os = "linux")]
pub use launch_setup::{check_launch_policy, install_launch_setup, launch_configured};

/// Whether the app installed a launch policy for custom ACP.
#[cfg(not(target_os = "linux"))]
pub fn launch_configured() -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
pub fn check_launch_policy() -> Result<()> {
    Err(super::UNAVAILABLE.into())
}

pub enum StartLocal<'a> {
    Fresh {
        selection: LaunchRequest,
        project_id: &'a str,
        title: &'a str,
    },
    Resume {
        id: &'a str,
    },
}

/// Only the local caller receives these events. The persisted events are also available in custom history.
#[derive(Clone, Debug)]
pub enum LocalEvent {
    Ready {
        native_id: String,
        model: Option<String>,
    },
    Delta {
        id: String,
        text: String,
        parent: Option<String>,
    },
    Recorded {
        seq: i64,
        event: WbEvent,
    },
}

/// Controls one live process, retaining its claim across turns.
pub struct LocalProcess {
    id: String,
    control: Control,
    events: broadcast::Receiver<LocalEvent>,
}

#[derive(Clone)]
pub(crate) struct Control {
    session: String,
    /// The organization the run belongs to (`<gateway>|<org>`): its sign-in stays while the run goes on.
    scope: String,
    prompts: mpsc::Sender<Waits>,
    shown: Arc<Shown>,
    decisions: mpsc::Sender<Decision>,
    approvals: Arc<Approvals>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    memory: Option<Arc<super::memory_tools::Access>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    group: group::Group,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    mark: crate::run_mark::RunMark,
    #[cfg(all(
        any(test, feature = "local-acp-test-support"),
        any(target_os = "linux", target_os = "macos")
    ))]
    spawned_pid: u32,
    stop: watch::Sender<bool>,
    interrupt: watch::Sender<()>,
    done: watch::Receiver<Option<Result<()>>>,
}

#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
struct Decision {
    request_id: String,
    allow: bool,
}

impl LocalProcess {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the process finished cleanup and released its history claim.
    pub fn is_finished(&self) -> bool {
        self.control.done.borrow().is_some()
    }

    pub fn events(&mut self) -> &mut broadcast::Receiver<LocalEvent> {
        &mut self.events
    }

    /// Admit a message to the process's bounded pending queue. Ending the process cancels pending messages.
    pub fn prompt(&self, text: String) -> Result<Admitted> {
        if text.len() > 256 * 1024 {
            return Err("Limit the local ACP message to 256 KiB.".into());
        }
        if *self.control.stop.borrow() {
            return Err("The local ACP process is stopping.".into());
        }
        let control = &self.control;
        let send = |message| control.prompts.try_send(message).map_err(queue_error);
        control.shown.admit(text, send)
    }

    /// Recorded approval IDs that can still accept a decision.
    pub fn pending_approvals(&self) -> Vec<String> {
        self.control.approvals.available()
    }

    pub fn decide(&self, request_id: String, allow: bool) -> Result<()> {
        self.control
            .approvals
            .reserve(&self.control.decisions, request_id, allow)
    }

    /// Cancel the active turn. An agent that acknowledges cancellation can begin the next turn. When the message has yet
    /// to start its turn, that turn ends before the agent gets the message.
    pub fn interrupt(&self) -> Result<()> {
        if *self.control.stop.borrow() {
            return Err("The local ACP process is stopping.".into());
        }
        if self.control.shown.stop_next() {
            return Ok(());
        }
        self.control.approvals.pause();
        self.control
            .interrupt
            .send(())
            .map_err(|_| "The local ACP process ended.".into())
    }

    /// End this process and release its history claim.
    pub async fn stop(&self) -> Result<()> {
        self.control.request_stop();
        self.wait().await
    }

    pub async fn wait(&self) -> Result<()> {
        self.control.wait().await
    }
}

fn queue_error<T>(error: mpsc::error::TrySendError<T>) -> String {
    match error {
        mpsc::error::TrySendError::Full(_) => "The local ACP input queue is full.".into(),
        mpsc::error::TrySendError::Closed(_) => "The local ACP process ended.".into(),
    }
}

impl Control {
    /// Recorded approval IDs that can still accept a decision.
    pub(crate) fn pending_approvals(&self) -> Vec<String> {
        self.approvals.available()
    }

    pub(crate) fn queue(&self) -> Vec<Waits> {
        self.shown.queue()
    }

    pub(crate) fn waits(&self, turn: &str) -> bool {
        self.shown.waits(turn)
    }

    /// The seqs of the events that opened the prompts that wait, oldest first.
    pub(crate) fn prompts(&self) -> Vec<i64> {
        self.shown.marks().prompts()
    }

    /// The turn under way. The outer None: this process started or ended no turn yet.
    pub(crate) fn turn(&self) -> Option<Option<nexus_protocol::turns::Turn>> {
        self.shown.marks().turn()
    }

    pub(crate) fn texts(&self) -> Vec<crate::stream_snapshot::Message> {
        self.shown.texts()
    }

    fn request_stop(&self) {
        self.approvals.close();
        self.stop.send_replace(true);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn force_stop(&self) {
        use crate::run_mark::{RUN_VAR, end_marked};

        self.group.kill();
        end_marked(RUN_VAR, self.mark.as_str(), None);
    }

    async fn wait(&self) -> Result<()> {
        let mut done = self.done.clone();
        loop {
            if let Some(result) = done.borrow_and_update().clone() {
                return result;
            }
            done.changed()
                .await
                .map_err(|_| "The local ACP process ended without cleanup.")?;
        }
    }
}

/// A message on its way to a process ([`Workbench::admit_local_acp`]).
pub struct Sending(#[allow(dead_code, reason = "its drop ends the claim")] UpdateActivity);

#[derive(Default)]
pub(crate) struct Processes(Mutex<ProcessState>);

#[derive(Default)]
struct ProcessState {
    epoch: u64,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    force_stopped: bool,
    /// Their turns hold the machine ([`Workbench::local_acp_holds_machine`]).
    hold: bool,
    running: HashMap<Uuid, Control>,
}

impl Processes {
    fn state(&self) -> std::sync::MutexGuard<'_, ProcessState> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn reopen_after_cancelled_update(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.state().force_stopped = false;
        }
    }

    /// The process that runs session `id` now. Call while the store is held, so it fits what the log says.
    pub(crate) fn of(&self, id: &str) -> Option<Control> {
        let state = self.state();
        let mut running = state.running.values();
        // One that ended stays here a moment, beside the one that goes on with its session.
        running
            .find(|control| control.session == id && !control.shown.is_over())
            .cloned()
    }

    /// The sessions whose turn holds the machine.
    pub(crate) fn holding(&self) -> Vec<String> {
        let state = self.state();
        let working = state
            .running
            .values()
            .filter(|control| state.hold && control.shown.works());
        working.map(|control| control.session.clone()).collect()
    }

    /// The organization of each run that goes on now, once per run.
    pub(crate) fn scopes(&self) -> Vec<String> {
        let state = self.state();
        let running = state.running.values().filter(|control| !control.shown.is_over());
        running.map(|control| control.scope.clone()).collect()
    }

    /// The organization of each run in a turn now, once per run.
    pub(crate) fn working_scopes(&self) -> Vec<String> {
        let state = self.state();
        let working = state.running.values().filter(|control| control.shown.works());
        working.map(|control| control.scope.clone()).collect()
    }

    /// Stops every process but those of the sessions in `keep`, and each launch under way.
    fn stop_all_but(&self, keep: &HashSet<String>) -> Vec<Control> {
        let mut state = self.state();
        state.epoch += 1;
        let controls: Vec<_> = state
            .running
            .values()
            .filter(|control| !keep.contains(&control.session))
            .cloned()
            .collect();
        for control in &controls {
            control.request_stop();
        }
        controls
    }
}

impl Workbench {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn local_memory_access(&self, agent_id: &str, token: &str) -> Option<Arc<super::memory_tools::Access>> {
        if agent_id.is_empty() || token.is_empty() {
            return None;
        }
        self.inner
            .custom_processes
            .state()
            .running
            .values()
            .find_map(|control| {
                control
                    .memory
                    .as_ref()
                    .filter(|access| access.grant().matches(agent_id, token))
                    .cloned()
            })
    }

    /// Dedicated local ACP path. The reviewed profile determines which Nexus tools it can use.
    pub async fn start_local_acp(
        &self,
        request: StartLocal<'_>,
        profiles: &mut Profiles,
        cwd: &Path,
    ) -> Result<LocalProcess> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        return session::launch(self, request, profiles, cwd, launch_setup::prepare_launch()).await;
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (request, profiles, cwd);
            Err(super::UNAVAILABLE.into())
        }
    }

    /// From now on a turn of a local ACP process holds the machine ([`crate::lease`]), as every other turn. For a host
    /// that runs on its own. The desktop app does not ask for it: it ends these processes when it quits.
    pub fn local_acp_holds_machine(&self) {
        self.inner.custom_processes.state().hold = true;
    }

    /// Lets a message go to a local ACP process, unless the machine is about to stop. The stop waits while the answer
    /// is kept: until the process has the message, or has ended.
    pub fn admit_local_acp(&self) -> Result<Sending> {
        UpdateActivity::begin(self).map(Sending)
    }

    /// Request shutdown without waiting for the processes to drain.
    pub fn request_stop_local_acp(&self) {
        self.request_stop_local_acp_but(&HashSet::new());
    }

    /// [`Workbench::request_stop_local_acp`] for every process but those of the sessions in `keep`: the runs of the
    /// same person that go on under a sign-in they switched away from.
    pub fn request_stop_local_acp_but(&self, keep: &HashSet<String>) {
        self.inner.custom_processes.stop_all_but(keep);
    }

    /// Kill any local ACP processes left at the shutdown deadline.
    pub fn force_stop_local_acp(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let controls: Vec<_> = {
                let mut state = self.inner.custom_processes.state();
                state.force_stopped = true;
                state.running.values().cloned().collect()
            };
            for control in controls {
                control.force_stop();
            }
        }
    }

    /// Close admission in the Desktop owner callback before draining its processes.
    pub async fn drain_local_acp(&self) {
        self.drain_local_acp_but(&HashSet::new()).await;
    }

    /// [`Workbench::drain_local_acp`] for every process but those of the sessions in `keep`.
    pub async fn drain_local_acp_but(&self, keep: &HashSet<String>) {
        for control in self.inner.custom_processes.stop_all_but(keep) {
            if let Err(error) = control.wait().await {
                eprintln!("local ACP shutdown: {error}");
            }
        }
    }
}
