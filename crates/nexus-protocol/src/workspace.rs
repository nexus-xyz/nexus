//! A session's workspace: its files, its changes and its git state (the `workspace` feature).
//!
//! A path is relative to the session's folder. The engine resolves links first, then refuses a path outside the folder.
//! `writeSessionFile` and `runSessionGit` can run code, so only the session's owner may call them. A person the session
//! is shared with reads tracked files, and untracked files that git does not ignore. In a folder without a git
//! repository, that person reads no file.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};

use crate::git_setup::GitRemote;
use crate::open_enum;
use crate::wire::{Bytes, Seq, Time};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionFilesArgs {
    pub session: String,
    /// The folder. Absent or empty: the session's own folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most `limits.folderEntries`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Every file below the folder in one list, and no folder. Only a folder the list does not go into is an entry of
    /// its own: one that git ignores, or another repository. Only for a server with the `fullWorkspace` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recursive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionFilesAnswer {
    /// By name, or by path in a `recursive` list. The entries inside a folder need their own call.
    pub entries: Vec<FileEntry>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileEntry {
    pub name: String,
    /// Relative to the session's folder.
    pub path: String,
    pub kind: EntryKind,
    /// A file's size. A `recursive` list gives none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Bytes>,
    /// Git ignores it. Only the owner gets such entries.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
}

open_enum! {
    /// What a folder's entry is.
    pub enum EntryKind {
        File = "file",
        Folder = "folder",
        /// A symbolic link. A read follows it, as long as it stays inside the session's folder.
        Link = "link",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchSessionFilesArgs {
    pub session: String,
    /// Plain text. It matches in any letter case, or only as written with `caseSensitive`.
    pub query: String,
    pub by: SearchBy,
    /// Only files in this folder. Absent or empty: the whole session's folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most `limits.searchMatches`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Only for a server with the `fullWorkspace` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub case_sensitive: bool,
}

open_enum! {
    /// What a search looks at.
    pub enum SearchBy {
        /// Files whose path holds the query.
        Name = "name",
        /// Lines that hold the query.
        Text = "text",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchSessionFilesAnswer {
    pub matches: Vec<FileMatch>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One match: a file, or a line of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileMatch {
    pub path: String,
    /// The line's number, from 1, in a search by text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The line, in a search by text. A server may shorten a long one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Where the line's first match starts in the whole line, from 1, in UTF-16 units: an editor's column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    /// Where that match is in `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<TextRange>,
    /// Git ignores the file. Only the owner gets such matches.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
}

/// A part of a text, in UTF-16 units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TextRange {
    /// From 0.
    pub start: u32,
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadSessionFileArgs {
    pub session: String,
    pub path: String,
    /// Where the range starts, in bytes. Absent: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Bytes>,
    /// The range's length in bytes, at most `limits.fileBytes`. Absent: that limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadSessionFileAnswer {
    pub content: String,
    pub encoding: Encoding,
    /// The whole file's size.
    pub size: Bytes,
    /// The whole file's hash, in lowercase hex. It changes between two pages when the file does.
    pub sha256: String,
    /// Read again with this `offset` for the next range. `null` at the end of the file. A `utf8` range ends between two
    /// characters, so it can be shorter than `length`.
    #[serde(default)]
    pub next_offset: Option<Bytes>,
    /// What the file is by its name, such as `image/png`, `video/mp4` or `application/pdf`. Absent for a name that says
    /// nothing. An app checks `size` before it reads all of a picture or a video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
}

/// A read of a file that an answer of the session names, wherever it is on the session's computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadSessionOutputArgs {
    pub session: String,
    /// Relative to the session's folder, absolute, or from the home folder with `~/`.
    pub path: String,
    /// Where the range starts, in bytes. Absent: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Bytes>,
    /// The range's length in bytes, at most `limits.fileBytes`. Absent: that limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
}

open_enum! {
    /// How `content` holds a file's bytes.
    pub enum Encoding {
        Utf8 = "utf8",
        /// The range is not UTF-8 text.
        Base64 = "base64",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WriteSessionFileArgs {
    pub session: String,
    pub path: String,
    /// The whole new content, at most `limits.fileBytes` before encoding.
    pub content: String,
    pub encoding: Encoding,
    pub base_sha256: BaseHash,
    pub idempotency_key: String,
}

/// The hash the app read, or `null` for a new file. It has no default: a call without it is refused, so an app that
/// forgets it cannot overwrite a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct BaseHash(pub Option<String>);

impl<'de> Deserialize<'de> for BaseHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // `deserialize_any`, through `Value`: an `Option` would read a missing field as `null`.
        match serde_json::Value::deserialize(deserializer)? {
            serde_json::Value::Null => Ok(BaseHash(None)),
            serde_json::Value::String(hash) => Ok(BaseHash(Some(hash))),
            _ => Err(serde::de::Error::custom("baseSha256 is a string or null")),
        }
    }
}

impl JsonSchema for BaseHash {
    fn schema_name() -> Cow<'static, str> {
        "BaseHash".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": ["string", "null"],
            "description": "The sha256 the app read, or null for a new file. If the file differs, the answer is file_changed."
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WriteSessionFileAnswer {
    /// The new content's hash: the next write's `baseSha256`.
    pub sha256: String,
    pub size: Bytes,
}

/// What the files are compared against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Against {
    /// What one turn changed.
    Turn { turn: String },
    /// The files now, against where the session's branch left its base.
    Base,
    /// The files now, against the last commit.
    Head,
    /// All that the session changed: from where it started, to its last turn. While a turn runs, to the files now.
    /// Only for a server with the `fullWorkspace` feature.
    Session,
    /// What one commit changed, against its first parent. `id` is from `getSessionGit`. Only for a server with the
    /// `fullWorkspace` feature.
    Commit { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionChangesArgs {
    pub session: String,
    pub against: Against,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most `limits.changedFiles`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// A repository inside the session's folder, by its path in `repositories` of `getSessionGit`. Every path in the
    /// answer stays relative to the session's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionChangesAnswer {
    /// By path.
    pub files: Vec<ChangedFile>,
    /// Over every page.
    pub total: DiffTotal,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One changed file. A binary file counts no lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedFile {
    pub path: String,
    /// A renamed file's old path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub status: ChangeStatus,
    /// Lines added.
    pub added: u32,
    /// Lines removed.
    pub removed: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub binary: bool,
}

open_enum! {
    /// What happened to a file. A new file counts as `added` before git tracks it.
    pub enum ChangeStatus {
        Added = "added",
        Modified = "modified",
        Deleted = "deleted",
        Renamed = "renamed",
    }
}

/// Files changed, with the lines added and removed in them. It counts only what the caller may read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiffTotal {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchSessionChangesArgs {
    pub session: String,
    pub against: Against,
    /// As in `getSessionChanges`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// `sessionChanges`: the whole list, in pages. The first page carries `reset`, and each page but the last `more`.
/// After a change, the list comes again from a page with `reset`. It also comes again, maybe with nothing new in it,
/// when git's state changed: the branch, its commits, how it stands against other branches, or the local branches.
/// Then read `getSessionGit` again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionChanges {
    pub session: String,
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    pub files: Vec<ChangedFile>,
    /// Over every page.
    pub total: DiffTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionDiffArgs {
    pub session: String,
    pub path: String,
    pub against: Against,
    /// As in `getSessionChanges`. `path` stays relative to the session's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// One file's changes. Over `limits.diffBytes`, the call gets `diff_too_large`, with `added` and `removed` in `nexus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionDiffAnswer {
    /// The file's line counts. `null` when nothing changed.
    pub file: Option<ChangedFile>,
    /// Empty for a binary file.
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionDiffsArgs {
    pub session: String,
    pub against: Against,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The most files, at most `limits.changedFiles`. A page ends earlier when its lines reach `limits.diffBytes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// As in `getSessionChanges`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// The changed files with their hunks. `getSessionChanges` gives the totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionDiffsAnswer {
    /// By path.
    pub diffs: Vec<FileDiff>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One changed file with its hunks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub file: ChangedFile,
    /// Empty for a binary file, and with `tooLarge`.
    pub hunks: Vec<Hunk>,
    /// Its changes alone are over `limits.diffBytes`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub too_large: bool,
}

/// One run of changed lines, with the lines around it. Line numbers start at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    /// The line above that git names for it, such as its function's. A server may leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// Each line as git writes it: a space, `+` or `-`, then the text. `\ No newline at end of file` follows a last
    /// line with no line break.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionGitArgs {
    pub session: String,
    /// A repository inside the session's folder, by its path in `repositories`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// A session's folder as git sees it, or the repository that `repo` names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionGit {
    /// False: the folder has no git repository, and the other fields are empty.
    pub repository: bool,
    /// Absent on a detached `HEAD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The local branches the session can switch to, most recent first.
    #[serde(default)]
    pub branches: Vec<String>,
    /// The branch it tracks, as last fetched. Absent before the first push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Tracking>,
    /// The branch the session started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Tracking>,
    /// The branch that `against` `base` compares with, such as `origin/main`. Absent when the branch has no other to
    /// compare with: then `base` is the last commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// The turns whose changes `against` can give, oldest first: the number of each one's `turnEnd` event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recorded_turns: Vec<Seq>,
    /// What a commit would take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<DiffTotal>,
    /// The branch's newest commits, newest first.
    #[serde(default)]
    pub commits: Vec<Commit>,
    #[serde(default)]
    pub pull_requests: Vec<PullRequest>,
    /// The repositories right inside the folder, when the folder itself has none. The ones with changes come first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<Repository>,
    /// The repository's remotes, `origin` first. Empty: there is nowhere to push. Absent: there is no repository,
    /// the server has no `gitSetup` feature, or the caller is not the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remotes: Option<Vec<GitRemote>>,
    /// The folder's full path on the session's computer. Only the owner gets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// A repository inside a session's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Repository {
    /// Relative to the session's folder: the `repo` of other calls.
    pub path: String,
    /// Absent on a detached `HEAD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// What a commit would take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<DiffTotal>,
}

/// Where the branch stands against another branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tracking {
    /// Such as `origin/main`.
    pub name: String,
    /// Commits here that it lacks.
    pub ahead: u32,
    /// Commits it has that are not here.
    pub behind: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Commit {
    pub id: String,
    pub subject: String,
    pub author: String,
    pub at: Time,
}

/// A pull request, or a merge request, of the session's branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: PullRequestState,
}

open_enum! {
    pub enum PullRequestState {
        Draft = "draft",
        Open = "open",
        Merged = "merged",
        Closed = "closed",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunSessionGitArgs {
    pub session: String,
    pub action: GitAction,
    /// A repository inside the session's folder, by its path in `repositories` of `getSessionGit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub idempotency_key: String,
}

/// What git should do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GitAction {
    /// Commits every change, new files included. With `files`, only these.
    Commit {
        message: String,
        /// Paths in the folder that the action runs in, as `getSessionChanges` gives them, at least one. Each goes in
        /// whole, also a new, deleted or renamed one (either path names it), and what is staged of other files stays
        /// staged. A path outside the folder or with no change gets `git_failed`, which names it in `nexus.output`.
        ///
        /// Only for a server with the `commitFiles` feature. Another one ignores it and commits every change.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        files: Option<Vec<String>>,
    },
    Fetch,
    /// Takes the upstream's new commits. With both sides changed, only a pull with `rebase` works.
    Pull {
        /// Puts the branch's own commits on top of the upstream's. On a conflict nothing changes: `git_failed`, with
        /// the files in `nexus.conflicts`. Only for a server with the `fullWorkspace` feature.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rebase: bool,
    },
    /// Pushes the branch, and sets its upstream. To commit and push, send `commit` and then `push`. Only for a server
    /// with the `fullWorkspace` feature.
    Push,
    /// Makes a repository of a folder that is in none, with no commit yet. Only for a server with the `gitSetup`
    /// feature.
    Init,
    /// Creates a branch here and switches to it.
    CreateBranch {
        name: String,
    },
    SwitchBranch {
        name: String,
    },
}

/// Commits every change, or `files`, with `title`, pushes the branch, and opens its pull request. One that is open already gets the
/// new commits, and keeps its title and text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenSessionPullRequestArgs {
    pub session: String,
    pub title: String,
    /// Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    /// A line the person chose to put below every description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<PullRequestFooter>,
    /// Commit only these, as in the `commit` action, before the push. An empty list commits nothing: only what is
    /// committed already goes out. Only for a server with the `commitFiles` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestFooter {
    pub text: String,
    /// Leave it out on a repository that is not the person's own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_repos_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenSessionPullRequestAnswer {
    pub url: String,
    /// Absent when the URL holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}
