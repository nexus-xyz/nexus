//! A session's workspace: its files, its changes and its git state (the `workspace` feature).
//!
//! A path is relative to the session's folder. The engine resolves links first, then refuses a path outside the folder.
//! `writeSessionFile` and `runSessionGit` can run code, so only the session's owner may call them. A person the session
//! is shared with reads tracked files, and untracked files that git does not ignore. In a folder without a git
//! repository, that person reads no file.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};

use crate::open_enum;
use crate::wire::{Bytes, Time};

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionFilesAnswer {
    /// By name. The entries inside a folder need their own call.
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
    /// A file's size.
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
pub struct SearchSessionFilesArgs {
    pub session: String,
    /// Plain text, in any letter case.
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
    /// Git ignores the file. Only the owner gets such matches.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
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
}

/// `sessionChanges`: the whole list, in pages. The first page carries `reset`, and each page but the last `more`.
/// After a change, the list comes again from a page with `reset`.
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
}

/// One file's changes. Over `limits.diffBytes`, the call gets `diff_too_large`, with `added` and `removed` in `nexus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionDiffAnswer {
    /// The file's line counts. `null` when nothing changed.
    pub file: Option<ChangedFile>,
    /// Empty for a binary file.
    pub hunks: Vec<Hunk>,
}

/// One run of changed lines, with the lines around it. Line numbers start at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    /// Each line as git writes it: a space, `+` or `-`, then the text. `\ No newline at end of file` follows a last
    /// line with no line break.
    pub lines: Vec<String>,
}

/// A session's folder as git sees it.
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
    /// What a commit would take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<DiffTotal>,
    /// The branch's newest commits, newest first.
    #[serde(default)]
    pub commits: Vec<Commit>,
    #[serde(default)]
    pub pull_requests: Vec<PullRequest>,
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
    pub idempotency_key: String,
}

/// What git should do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GitAction {
    /// Commits every change, new files included.
    Commit {
        message: String,
    },
    Fetch,
    Pull,
    /// Creates a branch here and switches to it.
    CreateBranch {
        name: String,
    },
    SwitchBranch {
        name: String,
    },
}
