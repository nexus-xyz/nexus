//! A folder on this computer that a tool reads. For a session's folder, its engine answers first
//! ([`LocalWorkspace`]); what it does not answer is read from the folder itself.

use std::ops::Deref;
use std::path::Path;
use std::sync::Arc;

use nexus_workbench::changes_source::ChangesSource;
use nexus_workbench::diff_source::{self, COMMIT_LIMIT, DiffTargets};
use nexus_workbench::files::FileList;
use nexus_workbench::output_files::{self, Preview};
use nexus_workbench::project_files::{self, SearchResult};
use nexus_workbench::{changes_source, git};

use crate::code::SessionFolder;
use crate::code_run::local_workspace::{GitFacts, LocalWorkspace};

#[derive(Clone)]
pub struct Folder {
    folder: SessionFolder,
    workspace: Option<LocalWorkspace>,
}

impl From<SessionFolder> for Folder {
    fn from(folder: SessionFolder) -> Folder {
        Folder {
            folder,
            workspace: None,
        }
    }
}

impl Deref for Folder {
    type Target = SessionFolder;

    fn deref(&self) -> &SessionFolder {
        &self.folder
    }
}

impl Folder {
    /// `workspace`: the session's, when `folder` is a session's and the app runs it.
    pub fn of_session(folder: SessionFolder, workspace: Option<LocalWorkspace>) -> Folder {
        Folder { folder, workspace }
    }

    /// The files that git does not ignore, and whether the list was cut. `older` lists the folder itself.
    pub async fn files(
        &self,
        older: fn(&Path) -> Result<FileList, String>,
    ) -> Result<(Arc<Vec<String>>, bool), String> {
        if let Some(workspace) = &self.workspace
            && let Some((files, truncated)) = workspace.files().await
        {
            return Ok((Arc::new(files), truncated));
        }
        older(&self.path).map(|list| (list.files, list.truncated))
    }

    pub async fn search(&self, query: &str, case_sensitive: bool) -> Result<SearchResult, String> {
        if let Some(workspace) = &self.workspace
            && let Some(found) = workspace.search(query, case_sensitive).await
        {
            return Ok(found);
        }
        project_files::search(&self.path, query, case_sensitive)
    }

    /// File `path` for the viewer.
    pub async fn preview(&self, path: &str) -> Result<Preview, String> {
        if let Some(workspace) = &self.workspace
            && let Some(preview) = workspace.preview(&self.path, path).await
        {
            return Ok(preview);
        }
        output_files::read(&self.path, path)
    }

    /// As [`Folder::preview`], with an image's or PDF's bytes as read when the folder itself answers
    /// ([`output_files::read_bytes`]).
    pub async fn preview_bytes(&self, path: &str) -> Result<(Preview, Option<Vec<u8>>), String> {
        if let Some(workspace) = &self.workspace
            && let Some(preview) = workspace.preview(&self.path, path).await
        {
            return Ok((preview, None));
        }
        output_files::read_bytes(&self.path, path)
    }

    /// Saves `text` over file `path`, only while it still holds `expected`.
    pub(crate) async fn write(&self, path: &str, expected: &str, text: &str) -> Result<(), String> {
        if let Some(workspace) = &self.workspace
            && let Some(saved) = workspace.write(path, expected, text).await
        {
            return saved;
        }
        output_files::write(&self.path, path, expected, text)
    }

    /// The patch for `source`, and whether it was cut.
    pub(crate) async fn diff(&self, thread: Option<&str>, source: &ChangesSource) -> Result<(String, bool), String> {
        if thread.is_some()
            && let Some(workspace) = &self.workspace
            && let Some(patch) = workspace.diff(source).await
        {
            return Ok(patch);
        }
        read_diff(thread, &self.folder, source)
    }

    /// What Changes shows beside the diff. `thread` is None in a repository inside the session's folder.
    pub(crate) async fn git_facts(&self, thread: Option<&str>) -> GitFacts {
        if thread.is_some()
            && let Some(workspace) = &self.workspace
            && let Some(facts) = workspace.git_facts().await
        {
            return facts;
        }
        let dir = &self.path;
        GitFacts {
            uncommitted: git::uncommitted(dir).ok(),
            turns: thread
                .map(|thread| changes_source::changed_turns(dir, thread))
                .unwrap_or_default(),
            targets: DiffTargets {
                base: diff_source::base_branch(dir, self.base.as_deref()),
                commits: diff_source::commits(dir, COMMIT_LIMIT).unwrap_or_default(),
            },
        }
    }
}

/// The diff `source` names, from the folder on this computer.
fn read_diff(
    thread_id: Option<&str>,
    folder: &SessionFolder,
    source: &ChangesSource,
) -> Result<(String, bool), String> {
    let (dir, base) = (&folder.path, folder.base.as_deref());
    match (source, thread_id) {
        (ChangesSource::Session, Some(thread)) => changes_source::session_diff(dir, thread, base, None),
        (ChangesSource::Turn(seq), Some(thread)) => changes_source::session_diff(dir, thread, base, Some(*seq)),
        (ChangesSource::Session | ChangesSource::Turn(_), None) => {
            diff_source::diff(dir, &diff_source::DiffSource::Uncommitted, None)
        }
        (other, _) => match other.diff_source() {
            Some(read) => diff_source::diff(dir, &read, base),
            None => Err("Nothing to compare.".into()),
        },
    }
}
