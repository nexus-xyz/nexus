//! Notes as an app gets them: the rows, the pages, and what a watch says of a change.

use std::cmp::Reverse;

use nexus_agent_memory::{Entries, Entry, Scope, Source, preview, scope_label};
use nexus_protocol::shared_memory::{Note, NoteAnswer, NoteAuthor, NotePlace, SharedMemoryChanged};
use nexus_protocol::wire::Time;

/// The most notes in one push, one page and one refusal.
pub(super) const ROWS: usize = 200;
/// The longest text in one answer. JSON can write a byte as six, and a frame still holds it.
pub(super) const TEXT: usize = 128 << 10;
/// The longest name in a row, in characters.
const NAME: usize = 80;

/// What a watch knows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Told {
    pub(super) on: bool,
    pub(super) unreadable: u32,
    /// The newest first.
    pub(super) notes: Vec<Note>,
}

pub(super) fn count(notes: usize) -> u32 {
    u32::try_from(notes).unwrap_or(u32::MAX)
}

fn place(scope: &Scope) -> NotePlace {
    match scope {
        Scope::Personal | Scope::Shared => NotePlace::Everywhere,
        Scope::Repository(repository) => NotePlace::Repository {
            repository: repository.clone(),
        },
    }
}

pub(super) fn row(entry: &Entry) -> Note {
    let (saved_by, agent) = match &entry.source {
        Source::Person => (NoteAuthor::Person, None),
        Source::Session { agent, .. } => (NoteAuthor::Agent, Some(agent.clone())),
        Source::Native { agent, .. } => (NoteAuthor::Import, Some(agent.clone())),
    };
    let name = entry.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let seconds = i64::try_from(entry.created_at).unwrap_or_default();
    let at = chrono::DateTime::from_timestamp(seconds, entry.created_at_nanos.unwrap_or_default()).unwrap_or_default();
    Note {
        id: entry.id.to_string(),
        version: entry.version(),
        preview: preview(&entry.text),
        name: name.map(|name| name.chars().take(NAME).collect()),
        place: place(&entry.scope),
        place_name: matches!(entry.scope, Scope::Repository(_)).then(|| scope_label(&entry.scope).title),
        saved_by,
        agent,
        saved_at: Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
    }
}

pub(super) fn whole(entry: &Entry) -> NoteAnswer {
    let text = &entry.text[..entry.text.floor_char_boundary(TEXT)];
    NoteAnswer {
        note: row(entry),
        cut: text.len() < entry.text.len(),
        text: text.to_owned(),
    }
}

/// `read` as a watch says it. The store gives the oldest first.
pub(super) fn told(read: &Entries) -> Told {
    Told {
        on: true,
        unreadable: count(read.skipped),
        notes: read.entries.iter().rev().map(row).collect(),
    }
}

/// Where a note is among the others, the newest first.
fn order(entry: &Entry) -> Reverse<(u64, Option<u32>, nexus_agent_memory::Uuid)> {
    Reverse((entry.created_at, entry.created_at_nanos, entry.id))
}

/// The notes after `cursor`, and the cursor of the next page. The cursor is the place of the last note, so a note that
/// comes or goes between two pages moves no other. None: `cursor` is no cursor.
pub(super) fn page(
    mut entries: Vec<Entry>,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Option<(Vec<Note>, Option<String>)> {
    if let Some(cursor) = cursor {
        let last = serde_json::from_str(cursor).ok().map(Reverse)?;
        entries.retain(|entry| order(entry) > last);
    }
    entries.sort_by_key(order);
    let most = limit.map_or(ROWS, |limit| (limit as usize).clamp(1, ROWS));
    let more = entries.len() > most;
    entries.truncate(most);
    let last = entries.last().filter(|_| more).map(order);
    let next = last.and_then(|Reverse(last)| serde_json::to_string(&last).ok());
    Some((entries.iter().map(row).collect(), next))
}

/// The pushes that bring an app from `before` to `now`. None `before`: the first ones.
pub(super) fn changes(before: Option<&Told>, now: &Told) -> Vec<SharedMemoryChanged> {
    // Turned on or off: the app starts over.
    let before = before.filter(|before| before.on == now.on);
    if before == Some(now) {
        return Vec::new();
    }
    let known = before.map(|before| before.notes.as_slice()).unwrap_or_default();
    let known: std::collections::HashMap<&str, &Note> = known.iter().map(|note| (note.id.as_str(), note)).collect();
    let here: std::collections::HashSet<&str> = now.notes.iter().map(|note| note.id.as_str()).collect();
    let changed: Vec<&Note> = now
        .notes
        .iter()
        .filter(|note| known.get(note.id.as_str()) != Some(note))
        .collect();
    let gone = before.into_iter().flat_map(|before| &before.notes);
    let removed: Vec<String> = gone
        .filter(|note| !here.contains(note.id.as_str()))
        .map(|note| note.id.clone())
        .collect();
    let pages = changed.len().div_ceil(ROWS).max(1);
    (0..pages)
        .map(|page| SharedMemoryChanged {
            reset: page == 0 && before.is_none(),
            more: page + 1 < pages,
            on: now.on,
            unreadable: now.unreadable,
            notes: changed.iter().skip(page * ROWS).take(ROWS).copied().cloned().collect(),
            removed: if page == 0 { removed.clone() } else { Vec::new() },
        })
        .collect()
}

#[cfg(test)]
#[path = "told_tests.rs"]
mod tests;
