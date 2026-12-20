//! The machine's cache of a project's notes is the shared one (`nexus_agent_memory::project::ProjectCache`). The host
//! uses no outbox: a write goes to Gateway at once, and its record is in [`super::operations`].
//!
//! The client and the cache keep their own note types with the same JSON, so a note crosses between them through it.

use std::io;

use nexus_agent_memory::project::{self as cached, ProjectCache};
use nexus_client::project_memory::{Change, Note};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::ports::Cache;

/// One type to the other through their JSON. The error names no note: it may reach the host's log.
fn convert<T: Serialize + ?Sized, U: DeserializeOwned>(from: &T) -> io::Result<U> {
    serde_json::to_value(from)
        .and_then(serde_json::from_value)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a project note did not convert"))
}

impl Cache for ProjectCache {
    fn fence(&self) -> io::Result<i64> {
        self.generation()
    }

    fn cursor(&self) -> io::Result<Option<String>> {
        ProjectCache::cursor(self)
    }

    fn notes(&self) -> io::Result<Vec<Note>> {
        ProjectCache::notes(self)?
            .iter()
            .map(|view| convert(&view.note))
            .collect()
    }

    fn apply_snapshot_then_changes(
        &mut self,
        fence: i64,
        notes: &[Note],
        changes: &[Change],
        cursor: &str,
    ) -> io::Result<()> {
        let notes: Vec<cached::ProjectNote> = convert(notes)?;
        let changes: Vec<cached::Change> = convert(changes)?;
        ProjectCache::apply_snapshot_then_changes(self, fence, &notes, &changes, cursor).map(drop)
    }

    fn apply_changes(&mut self, fence: i64, from: &str, changes: &[Change], to: &str) -> io::Result<()> {
        // The project's lock keeps every other pull out between this check and the apply.
        if ProjectCache::cursor(self)?.as_deref() != Some(from) {
            return Err(cached::stale());
        }
        let changes: Vec<cached::Change> = convert(changes)?;
        ProjectCache::apply_changes(self, fence, &changes, to).map(drop)
    }

    /// The shared cache's own reset keeps the notes until a snapshot replaces them. Here they go at once: a reset may
    /// follow a purge, and a purged note's text must not stay on the machine.
    fn reset(&mut self) -> io::Result<()> {
        self.purge_notes()
    }

    fn purge_notes(&mut self) -> io::Result<()> {
        ProjectCache::purge_notes(self)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::project_memory::fakes::{delete, note, upsert};

    fn typed<T: DeserializeOwned>(value: serde_json::Value) -> T {
        serde_json::from_value(value).expect("typed")
    }

    #[test]
    fn the_shared_cache_takes_gateways_notes_and_refuses_a_stale_apply() {
        let dir = tempfile::tempdir().expect("dir");
        let mut cache = ProjectCache::open(&dir.path().join("p.db")).expect("open");
        let fence = Cache::fence(&cache).expect("fence");
        let notes: Vec<Note> = typed(json!([note("note_aaaa", 1, "A", "a"), note("note_bbbb", 1, "B", "b")]));
        let changes: Vec<Change> = typed(json!([upsert(note("note_aaaa", 2, "A", "a2")), delete("note_bbbb", 2)]));
        Cache::apply_snapshot_then_changes(&mut cache, fence, &notes, &changes, "c1").expect("applied");
        let held = Cache::notes(&cache).expect("notes");
        assert_eq!(
            held.iter()
                .map(|note| (note.id.as_str(), note.body.as_str()))
                .collect::<Vec<_>>(),
            [("note_aaaa", "a2")]
        );

        // Another pull moved the cursor first: this one changes nothing.
        let later: Vec<Change> = typed(json!([delete("note_aaaa", 3)]));
        let stale = Cache::apply_changes(&mut cache, fence, "c0", &later, "c2").expect_err("stale");
        assert!(cached::is_stale(&stale));
        assert_eq!(Cache::notes(&cache).expect("notes").len(), 1);

        // A reset takes the text off the machine and fences out a pull that began before it.
        Cache::reset(&mut cache).expect("reset");
        assert!(Cache::notes(&cache).expect("notes").is_empty());
        assert_eq!(Cache::cursor(&cache).expect("cursor"), None);
        let stale = Cache::apply_snapshot_then_changes(&mut cache, fence, &notes, &[], "c3").expect_err("fenced");
        assert!(cached::is_stale(&stale));
    }
}
