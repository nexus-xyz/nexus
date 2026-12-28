//! The files, changes and git of a session on this computer, from its engine over the core protocol: this app's own or
//! the background service. The same calls serve a cloud session (`machines/core_tabs.rs`).
//!
//! The older way stays for what this gives no answer to: an engine that is not up, or one of an older version. A read
//! that fails goes the older way too, so its words are what they were. A change goes there only when the engine did
//! not do it.

use std::path::Path;
use std::sync::Arc;

use nexus_task::SpawnBoxed as _;
use nexus_workbench::changes_source::ChangesSource;
use nexus_workbench::output_files::{self, Preview};
use nexus_workbench::project_files::SearchResult;
use nexus_workbench::turn_files::TurnFile;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::CodeRunner;
use super::session_logs::SessionLogs;
use crate::code_media::server::{diff_args, diff_of, files_of, search_of};
pub use crate::core_workspace::GitFacts;
use crate::core_workspace::{ANSWER_LOST, CoreWorkspace};

/// One session's files, changes and git. It looks for the engine at each call, so a view can keep it.
#[derive(Clone)]
pub struct LocalWorkspace {
    logs: Arc<SessionLogs>,
    runtime: tokio::runtime::Handle,
    thread: String,
}

impl CodeRunner {
    /// Session `thread`'s files, changes and git from this computer's engine.
    pub fn workspace(&self, thread: &str) -> LocalWorkspace {
        LocalWorkspace::new(self.session_logs(), self.runtime.clone(), thread)
    }
}

impl LocalWorkspace {
    pub(crate) fn new(logs: Arc<SessionLogs>, runtime: tokio::runtime::Handle, thread: &str) -> LocalWorkspace {
        LocalWorkspace {
            logs,
            runtime,
            thread: thread.into(),
        }
    }

    fn core(&self) -> Option<CoreWorkspace> {
        CoreWorkspace::new(self.logs.client()?, self.thread.clone())
    }

    fn args(&self, mut args: Value) -> Value {
        args["threadId"] = self.thread.as_str().into();
        args
    }

    /// The answer of the workbench's `call`, or why the engine refused it. None: the engine did not do it, so the older
    /// way can.
    pub async fn change<T: DeserializeOwned>(&self, call: &'static str, args: Value) -> Option<Result<T, String>> {
        self.done_by(self.core()?, call, args).await
    }

    async fn done_by<T: DeserializeOwned>(
        &self,
        core: CoreWorkspace,
        call: &'static str,
        args: Value,
    ) -> Option<Result<T, String>> {
        let args = self.args(args);
        let work = self.runtime.spawn_boxed(async move { core.call(call, &args).await });
        let Ok(done) = work.await else {
            return Some(Err(ANSWER_LOST.into()));
        };
        Some(match done? {
            Ok(value) => serde_json::from_value(value).map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        })
    }

    /// The answer of the workbench's `call`, for one that changes nothing. None: ask the older way.
    pub async fn read<T: DeserializeOwned>(&self, call: &'static str, args: Value) -> Option<T> {
        self.change(call, args).await?.ok()
    }

    /// The folder's files, and whether the list was cut.
    pub async fn files(&self) -> Option<(Vec<String>, bool)> {
        files_of(&self.read("wb_files", json!({})).await?).ok()
    }

    pub async fn search(&self, query: &str, case_sensitive: bool) -> Option<SearchResult> {
        let args = json!({ "query": query, "caseSensitive": case_sensitive });
        search_of(self.read("wb_file_search", args).await?).ok()
    }

    /// File `path` for the viewer. `folder`: the session's, on this computer.
    pub async fn preview(&self, folder: &Path, path: &str) -> Option<Preview> {
        let read = |offset: Option<u64>| async move {
            let args = json!({ "path": path, "offset": offset });
            let core = self.core().ok_or_else(String::new)?;
            let core = core.in_folder(folder.to_string_lossy().into_owned());
            self.done_by(core, "wb_file_preview", args)
                .await
                .unwrap_or_else(|| Err(String::new()))
        };
        let mut preview = output_files::read_whole(read, true).await.ok()?;
        // An editor watches the file itself, which a link in the path can name differently.
        preview.path = output_files::resolve(folder, path).ok()?.to_string_lossy().into_owned();
        Some(preview)
    }

    /// Saves `text` over file `path`, only while it still holds `expected`.
    pub async fn write(&self, path: &str, expected: &str, text: &str) -> Option<Result<(), String>> {
        let args = json!({ "path": path, "expected": expected, "text": text });
        let saved = self.change::<Value>("wb_file_write", args).await?;
        Some(saved.map(drop))
    }

    /// The patch for `source`, and whether it was cut.
    pub async fn diff(&self, source: &ChangesSource) -> Option<(String, bool)> {
        let (call, args) = match source {
            ChangesSource::Session => ("wb_changes", json!({ "turn": null })),
            ChangesSource::Turn(seq) => ("wb_changes", json!({ "turn": seq })),
            ChangesSource::Branch => ("wb_diff", diff_args(&self.thread, json!({ "kind": "branch" }))),
            ChangesSource::Commit(id) => (
                "wb_diff",
                diff_args(&self.thread, json!({ "kind": "commit", "id": id })),
            ),
            ChangesSource::Uncommitted => ("wb_diff", diff_args(&self.thread, json!({ "kind": "uncommitted" }))),
        };
        Some(diff_of(&self.read(call, args).await?))
    }

    /// What the Changes view shows beside a diff, from one read.
    pub async fn git_facts(&self) -> Option<GitFacts> {
        let core = self.core()?;
        let read = self.runtime.spawn_boxed(async move { core.git_facts().await });
        read.await.ok()?
    }

    /// The files that the turn ending at event `turn` changed.
    pub async fn turn_files(&self, turn: i64) -> Option<Vec<TurnFile>> {
        self.read("wb_turn_files", json!({ "turn": turn })).await
    }
}

#[cfg(test)]
#[path = "local_workspace_tests.rs"]
mod tests;
