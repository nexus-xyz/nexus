//! The notes that go with a new cloud session. The person's own engine picks them with `readNotesForCloud`, and
//! `createSession` takes them on a server with the `startNotes` feature. The app only carries them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::shared_memory::{NoteAuthor, NotePlace};
use crate::wire::Time;

/// The most notes that go with a cloud session.
pub const CLOUD_NOTES: usize = 100;
/// The most bytes of note text that go with a cloud session.
pub const CLOUD_NOTE_BYTES: usize = 32 * 1024;
/// The longest name of a note there, in characters.
pub const CLOUD_NOTE_NAME: usize = 80;
/// The longest description of a note there, in characters.
pub const CLOUD_NOTE_DESCRIPTION: usize = 500;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadNotesForCloudArgs {
    /// The hosted URL of the repository that the session works on, such as `https://github.com/acme/web`. Absent: the
    /// session has no repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
}

/// The notes of the person's computer that a cloud session may read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloudNotes {
    /// At most 100, with at most 32 KiB of text together.
    pub notes: Vec<CloudNote>,
    /// How many more notes the session would read on the person's computer. They did not fit.
    #[serde(default)]
    pub left_out: u32,
}

/// A note as a cloud session gets it. Nothing in it names a folder of the person's computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloudNote {
    pub id: String,
    /// Differs after each change of the note, as in `listNotes`.
    pub version: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the note is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Never a folder.
    pub place: NotePlace,
    pub saved_by: NoteAuthor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub saved_at: Time,
}

impl CloudNotes {
    /// Why a server does not take these with a start. None: it does.
    pub fn problem(&self) -> Option<&'static str> {
        let longer = |text: Option<&String>, most| text.is_some_and(|text| text.chars().count() > most);
        if self.notes.len() > CLOUD_NOTES {
            return Some("Too many notes go with this session.");
        }
        if self.notes.iter().map(|note| note.text.len()).sum::<usize>() > CLOUD_NOTE_BYTES {
            return Some("The notes that go with this session are too long.");
        }
        for note in &self.notes {
            if longer(note.name.as_ref(), CLOUD_NOTE_NAME) || longer(note.description.as_ref(), CLOUD_NOTE_DESCRIPTION)
            {
                return Some("The name or the description of a note is too long.");
            }
            if matches!(note.place, NotePlace::Folder { .. }) {
                return Some("A note for a folder cannot go with a cloud session.");
            }
        }
        None
    }
}
