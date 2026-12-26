//! A cloud session's Files, Changes and git views, over the core protocol ([`crate::core_workspace`]).
//!
//! Only a session whose log comes over the protocol (`core_log.rs`) goes this way. Whatever the server does not do goes
//! to the machine over the relay, as before, and that call wakes a sleeping one.

use futures::FutureExt as _;
use futures::future::BoxFuture;
use nexus_remote::CallError;
use nexus_workbench::commit_files;
use serde_json::Value;

use super::Machines;
use super::editor_target::folder_of;
use crate::core_workspace::{self, CoreWorkspace, PROJECT_COMMANDS};

/// None: the server did not do it, so the machine can.
type Work = BoxFuture<'static, Option<Result<Value, CallError>>>;

impl Machines {
    fn core_workspace(&self, machine: &str, thread: &str) -> Option<CoreWorkspace> {
        let (client, session) = self.over_core(machine, thread)?;
        let workspace = CoreWorkspace::new(client, session)?;
        let folder = self.with_server(machine, |server| {
            let summary = server.threads.get(thread)?;
            let project = server.projects.iter().find(|project| project.id == summary.project_id);
            folder_of(summary, project)
        });
        Some(match folder.flatten() {
            Some(folder) => workspace.in_folder(folder),
            None => workspace,
        })
    }

    /// Whether the views of `machine`'s session have what a host names `feature` for, without that host.
    pub(super) fn tabs_cover(&self, machine: &str, feature: &str) -> bool {
        let picks = feature == commit_files::FEATURE;
        (picks || core_workspace::covers(feature))
            && self
                .with_server(machine, |server| server.setting.cloud.as_ref()?.thread_id.clone())
                .flatten()
                .and_then(|thread| self.core_workspace(machine, &thread))
                .is_some_and(|workspace| !picks || workspace.picks_files())
    }

    /// `call` with `args` over the protocol, when it is one of those views' and the session comes that way.
    pub(super) fn tabs_over_core(&self, machine: &str, call: &str, args: &Value) -> Option<Work> {
        let thread = match args["threadId"].as_str() {
            Some(thread) => thread.to_owned(),
            None if PROJECT_COMMANDS.contains(&call) => self.session_of(machine, args["projectId"].as_str()?)?,
            None => return None,
        };
        let workspace = self.core_workspace(machine, &thread)?;
        let (me, machine, call, args) = (self.me.clone(), machine.to_owned(), call.to_owned(), args.clone());
        let work = async move {
            let done = workspace.call(&call, &args).await?;
            if call == "wb_pull_request"
                && let Ok(opened) = &done
                && let Some(machines) = me.upgrade()
            {
                machines.opened_pull(&machine, &thread, opened);
            }
            Some(done)
        };
        Some(work.boxed())
    }

    /// The session of cloud machine `machine`, when its project is `project`.
    fn session_of(&self, machine: &str, project: &str) -> Option<String> {
        let own = |server: &mut super::Server| server.setting.cloud.as_ref()?.thread_id.clone();
        let thread = self.with_server(machine, own).flatten()?;
        let summary = self.thread(machine, &thread)?;
        (summary.project_id == project).then_some(thread)
    }

    /// The session shows its new pull request now. The machine's own word of it comes later.
    fn opened_pull(&self, machine: &str, thread: &str, opened: &Value) {
        let (Some(url), Some(mut summary)) = (opened["url"].as_str(), self.thread(machine, thread)) else {
            return;
        };
        summary.add_pull(url);
        if let Ok(summary) = serde_json::to_value(summary) {
            self.answered(machine, "wb_pull_request", Some(thread), &summary);
        }
    }
}

#[cfg(test)]
#[path = "core_tabs_tests.rs"]
mod tests;
