//! The notes that a person's agents share on their computer, under the `sharedMemory` feature. The agents save, read
//! and change them with their own tools, and an app shows them to the person.
//!
//! A note can change while an app shows it. So each change of a note says which `version` the person saw. A server
//! refuses it with `note_changed` when the note is another one now.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Time;

/// `sharedMemoryChanged`: what changed since the last push, whoever changed it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SharedMemoryChanged {
    /// Forget the notes of the earlier pushes: these are all of them.
    pub reset: bool,
    /// The next push has more of the same change.
    pub more: bool,
    /// Whether shared memory is on. Off: agents neither read nor save notes, and `notes` is empty. The notes stay on
    /// the computer.
    pub on: bool,
    /// How many note files on the computer do not read. No note here stands for them.
    pub unreadable: u32,
    /// Notes to add, or to put in the place of the ones with the same `id`. The newest come first.
    pub notes: Vec<Note>,
    /// The ids of the notes that are gone.
    pub removed: Vec<String>,
}

/// A note, without its whole text: `getNote` has that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    /// Differs after each change of the note. Send it with yours.
    pub version: String,
    /// The start of its first line.
    pub preview: String,
    /// Absent: it has no name of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub place: NotePlace,
    /// The name of a repository's place, for people, such as `owner/repo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_name: Option<String>,
    pub saved_by: NoteAuthor,
    /// The agent that saved it, or that it was imported from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// An edit does not change it.
    pub saved_at: Time,
}

/// Where a note counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NotePlace {
    /// In every project.
    Everywhere,
    /// In one repository: every checkout of it on the computer. The value is the server's own. Do not read or make it.
    Repository { repository: String },
    /// In the repository that this folder is in, by its full path. An app can send it, and no server does.
    Folder { folder: String },
}

open_enum! {
    /// Who saved a note.
    pub enum NoteAuthor {
        Person = "person",
        Agent = "agent",
        /// It comes from an agent's own memory.
        Import = "import",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListNotesArgs {
    /// Only the notes that have each of these words in their text, name or description, whatever the case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Absent: every place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<NotePlace>,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The most notes in the page. The server can send fewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListNotesAnswer {
    /// The newest come first.
    pub notes: Vec<Note>,
    /// How many notes there are on all pages.
    pub total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetNoteArgs {
    pub note: String,
}

/// A note and its text. The error `note_changed` has it too, under `nexus.current`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteAnswer {
    pub note: Note,
    pub text: String,
    /// The text is too long for one answer, and this is its start. The server takes no edit of this note.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListNoteRepositoriesAnswer {
    pub repositories: Vec<NoteRepository>,
}

/// A repository that has notes, or that a project of the computer is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteRepository {
    /// As in [`NotePlace::Repository`].
    pub repository: String,
    /// For people, such as `owner/repo`.
    pub name: String,
    pub notes: u32,
    /// The repository is not on the computer any more, so no agent reads its notes. `moveNotes` gives them to another.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// The folders of the projects in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetSharedMemoryArgs {
    pub on: bool,
    /// The person knows that agents stop using their notes. Without it, turning off with notes in the store gets
    /// `confirmation_required`, with `nexus.notes`: how many.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddNoteArgs {
    pub text: String,
    pub place: NotePlace,
    pub idempotency_key: String,
}

/// The note that a change made, and its version now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteSaved {
    pub note: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeNoteArgs {
    pub note: String,
    /// The version that the person saw.
    pub version: String,
    pub change: NoteChange,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NoteChange {
    /// Puts another text in it.
    Edit { text: String },
    /// Keeps the note's id.
    Move { place: NotePlace },
    /// The answer has the id of the copy.
    Copy { place: NotePlace },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteNotesArgs {
    /// All of them go, or none. When any changed, `note_changed` has those under `nexus.changed`, as [`Note`]s, at most
    /// 200 of them. A note that is gone already counts as deleted.
    pub notes: Vec<NoteVersion>,
    pub idempotency_key: String,
}

/// A note as the person saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteVersion {
    pub note: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClearNotesArgs {
    /// Absent: every note, and the files that do not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<NotePlace>,
    /// How many notes the person agreed to delete. Another number than there are gets `confirmation_required`, with
    /// `nexus.notes`: how many there are.
    pub count: u32,
    pub idempotency_key: String,
}

/// Gives every note of a repository to the one that `folder` is in, such as after the person moved the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveNotesArgs {
    pub repository: String,
    pub folder: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportNotesArgs {
    /// `claude` or `codex`.
    pub agent: String,
    /// Its memory of the repository that this folder is in. Absent: its memory for all projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExportNotesArgs {
    pub to: NoteExport,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NoteExport {
    /// Into an agent's own memory, as in [`ImportNotesArgs`].
    Agent {
        agent: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
    },
    /// Into a Markdown file, by its full path. A file that is there is replaced.
    File {
        path: String,
        /// Absent: every place.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<NotePlace>,
    },
}

/// How many notes the call moved, imported or exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteCount {
    pub notes: u32,
}

open_enum! {
    /// Whether a project's agents share notes with the person's other projects.
    pub enum ProjectMemory {
        /// They save notes for all projects, and read them.
        Shared = "shared",
        /// They save and read the notes of the project's repository only.
        Repository = "repository",
        /// They use no shared memory.
        Off = "off",
    }
}
