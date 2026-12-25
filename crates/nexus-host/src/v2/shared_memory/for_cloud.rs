//! `readNotesForCloud`: which notes of this computer go with a new cloud session.
//!
//! The notes that a session of the same project reads here, besides the person's own ([`Store::cloud_notes`]). The
//! project's Memory choice decides, and two projects on one repository can differ: then the one that shares less counts.

use std::path::Path;

use nexus_agent_memory::{Entry, Repository, Sharing, Store};
use nexus_protocol::cloud_notes::{
    CLOUD_NOTE_DESCRIPTION, CLOUD_NOTE_NAME, CloudNote, CloudNotes, ReadNotesForCloudArgs,
};
use nexus_workbench::Workbench;

use super::refused;
use super::told::{count, row};
use crate::v2::calls::{Answer, failed};

/// What the projects on `repository` share. With no such project here, a session shares, as a new project does.
/// Runs `git` for each project.
fn sharing(workbench: &Workbench, repository: Option<&Repository>) -> Answer<Sharing> {
    let Some(repository) = repository else {
        return Ok(Sharing::Shared);
    };
    let mut chosen = Sharing::Shared;
    for project in workbench.projects().map_err(failed)? {
        if Repository::discover(Path::new(&project.path)).as_ref() != Some(repository) {
            continue;
        }
        // A choice that does not read keeps the notes to the repository, as the start of a session here does.
        let one = workbench.memory_sharing(&project.id).unwrap_or(Sharing::Repository);
        chosen = match (chosen, one) {
            (Sharing::Off, _) | (_, Sharing::Off) => return Ok(Sharing::Off),
            (Sharing::Repository, _) | (_, Sharing::Repository) => Sharing::Repository,
            (Sharing::Shared, Sharing::Shared) => Sharing::Shared,
        };
    }
    Ok(chosen)
}

fn cut(text: Option<&str>, most: usize) -> Option<String> {
    let text = text.map(str::trim).filter(|text| !text.is_empty())?;
    Some(text.chars().take(most).collect())
}

fn note(entry: Entry) -> CloudNote {
    let shown = row(&entry);
    CloudNote {
        id: shown.id,
        version: shown.version,
        name: cut(entry.name.as_deref(), CLOUD_NOTE_NAME),
        description: cut(entry.description.as_deref(), CLOUD_NOTE_DESCRIPTION),
        text: entry.text,
        place: shown.place,
        saved_by: shown.saved_by,
        agent: shown.agent,
        saved_at: shown.saved_at,
    }
}

/// Empty while shared memory or the project's Memory is off: a start then sends nothing.
pub(super) fn read(store: &Store, workbench: &Workbench, args: &ReadNotesForCloudArgs) -> Answer<CloudNotes> {
    let repository = args.repository.as_deref().and_then(Repository::from_url);
    let sharing = sharing(workbench, repository.as_ref())?;
    let copy = store.cloud_notes(repository.as_ref(), sharing);
    let copy = copy.map_err(|error| refused(store, &error))?.unwrap_or_default();
    Ok(CloudNotes {
        left_out: count(copy.left_out),
        notes: copy.notes.into_iter().map(note).collect(),
    })
}

#[cfg(test)]
mod tests {
    use nexus_agent_memory::{Scope, Source, Uuid};

    use super::*;

    /// A note from an agent's own memory can have any name. The start would be refused for it.
    #[test]
    fn a_note_with_a_long_name_still_goes() {
        let entry = Entry {
            id: Uuid::nil(),
            scope: Scope::Shared,
            source: Source::Person,
            created_at: 0,
            created_at_nanos: None,
            name: Some("é".repeat(200)),
            description: Some("d".repeat(2000)),
            text: "Use pnpm".into(),
        };
        let notes = CloudNotes {
            notes: vec![note(entry)],
            left_out: 0,
        };
        assert_eq!(notes.problem(), None);
        assert_eq!(notes.notes[0].text, "Use pnpm");
    }
}
