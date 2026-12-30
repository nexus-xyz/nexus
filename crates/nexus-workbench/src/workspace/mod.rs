//! A session's folder, for the core protocol's `workspace` operations: its files ([`files`]), its changes ([`changes`])
//! and its git state ([`git_panel`]). Plain functions over a folder do the work, and the `Workbench` methods find the
//! folder.
//!
//! Every caller here is the session's owner, who sees the whole folder. `.git` alone is out of every list, as in other
//! file browsers, and no write goes there.

mod changes;
mod clone_staging;
mod clones;
mod cloud_clone;
mod delete;
mod extras;
mod files;
mod folders;
mod git_moves;
mod git_panel;
mod listing;
mod own_worktrees;
mod path;
mod project_files;
mod project_settings;

pub use changes::{ChangesFeed, total};
pub(crate) use clones::Clones;
pub use cloud_clone::CloudCopy;
pub(crate) use own_worktrees::borrower;
pub use own_worktrees::own_session_worktrees;

use std::path::{Path, PathBuf};

use nexus_protocol::delete_file::DeleteSessionFileArgs;
use nexus_protocol::workspace::{
    GetSessionDiffAnswer, GetSessionDiffArgs, ListSessionFilesAnswer, ListSessionFilesArgs, ReadSessionFileAnswer,
    ReadSessionFileArgs, ReadSessionOutputArgs, SearchSessionFilesAnswer, SearchSessionFilesArgs,
    WriteSessionFileAnswer, WriteSessionFileArgs,
};
use serde_json::Value;

use crate::Workbench;

/// Why an operation did not run, as the protocol names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The protocol's error code.
    pub code: &'static str,
    /// The argument at fault.
    pub param: Option<&'static str>,
    pub message: String,
    /// What goes with the error, by name.
    pub details: Vec<(&'static str, Value)>,
}

pub type Found<T> = std::result::Result<T, Problem>;

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Problem {
        Problem {
            code,
            param: None,
            message: message.into(),
            details: Vec::new(),
        }
    }

    fn of(code: &'static str, param: &'static str, message: impl Into<String>) -> Problem {
        Problem {
            param: Some(param),
            ..Problem::new(code, message)
        }
    }

    fn argument(param: &'static str, message: impl Into<String>) -> Problem {
        Problem::of("invalid_request", param, message)
    }

    fn no_file(path: &str) -> Problem {
        Problem::of("file_not_found", "path", format!("The session has no file {path}."))
    }

    /// The message leaves the path out: a client can send a very long one.
    fn no_such_name() -> Problem {
        Problem::argument("path", "This computer takes no such file name. It can be too long.")
    }

    fn no_folder() -> Problem {
        Problem::new("file_not_found", "This session's folder is gone.")
    }

    /// A fault of this computer's, such as a disk that is full.
    fn failed(message: impl Into<String>) -> Problem {
        Problem::new("server_error", message)
    }
}

/// How many items a page holds: what the caller asks for, up to what the host allows.
fn page_size(asked: Option<u32>, most: u32) -> usize {
    asked.unwrap_or(most).clamp(1, most.max(1)) as usize
}

/// `items`, sorted by `key`, from the one after `cursor`: a page, and the next page's cursor.
fn page<T>(
    items: impl IntoIterator<Item = T>,
    cursor: Option<&str>,
    size: usize,
    key: impl Fn(&T) -> &str,
) -> (Vec<T>, Option<String>) {
    let mut rest = items
        .into_iter()
        .filter(|item| cursor.is_none_or(|cursor| key(item) > cursor));
    let page: Vec<T> = rest.by_ref().take(size).collect();
    let next = rest.next().and(page.last()).map(|last| key(last).to_owned());
    (page, next)
}

impl Workbench {
    /// The session's folder, which exists.
    fn session_folder(&self, session: &str) -> Found<PathBuf> {
        let folder = self.folder(session).map_err(|_| Problem::no_folder())?;
        folder.is_dir().then_some(folder).ok_or_else(Problem::no_folder)
    }

    /// Runs `work` in the session's folder, off the async threads.
    async fn in_folder<T: Send + 'static>(
        &self,
        session: &str,
        work: impl FnOnce(&Path) -> Found<T> + Send + 'static,
    ) -> Found<T> {
        let (workbench, session) = (self.clone(), session.to_owned());
        nexus_task::spawn_blocking(move || work(&workbench.session_folder(&session)?))
            .await
            .map_err(|error| Problem::failed(error.to_string()))?
    }

    /// The entries of a folder, or every file below it. `most`: the most in a page.
    pub async fn list_session_files(&self, args: ListSessionFilesArgs, most: u32) -> Found<ListSessionFilesAnswer> {
        let size = page_size(args.limit, most);
        self.in_folder(&args.session, move |root| {
            let list = if args.recursive { files::list_below } else { files::list };
            list(root, &args.path, args.cursor.as_deref(), size)
        })
        .await
    }

    /// Files by name, or lines by text.
    pub async fn search_session_files(
        &self,
        args: SearchSessionFilesArgs,
        most: u32,
    ) -> Found<SearchSessionFilesAnswer> {
        let size = page_size(args.limit, most);
        let session = args.session.clone();
        self.in_folder(&session, move |root| files::search(root, &args, size))
            .await
    }

    /// A range of a file, of at most `most` bytes.
    pub async fn read_session_file(&self, args: ReadSessionFileArgs, most: u32) -> Found<ReadSessionFileAnswer> {
        self.in_folder(&args.session, move |root| {
            let offset = args.offset.unwrap_or_default().0;
            files::read(root, &args.path, offset, page_size(args.length, most))
        })
        .await
    }

    /// As [`Self::read_session_file`], of a file that an answer names, wherever it is on this computer.
    pub async fn read_session_output(&self, args: ReadSessionOutputArgs, most: u32) -> Found<ReadSessionFileAnswer> {
        self.in_folder(&args.session, move |root| {
            let offset = args.offset.unwrap_or_default().0;
            files::read_output(root, &args.path, offset, page_size(args.length, most))
        })
        .await
    }

    /// Writes a whole file of at most `most` bytes, while it is still the one the app read.
    pub async fn write_session_file(&self, args: WriteSessionFileArgs, most: u32) -> Found<WriteSessionFileAnswer> {
        let session = args.session.clone();
        self.in_folder(&session, move |root| files::write(root, &args, most))
            .await
    }

    /// Deletes a file, while it is still the one the app read.
    pub async fn delete_session_file(&self, args: DeleteSessionFileArgs) -> Found<()> {
        let session = args.session.clone();
        self.in_folder(&session, move |root| {
            delete::delete(root, &args.path, &args.base_sha256)
        })
        .await
    }

    /// One file's changes, of at most `most` bytes.
    pub async fn session_diff_of(&self, args: GetSessionDiffArgs, most: u32) -> Found<GetSessionDiffAnswer> {
        let (workbench, session) = (self.clone(), args.session.clone());
        self.in_folder(&session, move |root| {
            let compared = workbench.compared(&args.session, root, &args.against, args.repo.as_deref())?;
            changes::diff(root, compared.as_ref(), &args.path, most)
        })
        .await
    }
}
