//! The `sharedMemory` operations: the notes that a person's agents share on their computer.

use nexus_protocol::args::Empty;
use nexus_protocol::cloud_notes::{CLOUD_NOTE_BYTES, CLOUD_NOTES, CloudNote, CloudNotes, ReadNotesForCloudArgs};
use nexus_protocol::conformance::SetupNote;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::shared_memory::{
    AddNoteArgs, ChangeNoteArgs, ClearNotesArgs, DeleteNotesArgs, ExportNotesArgs, GetNoteArgs, ImportNotesArgs,
    ListNotesArgs, MoveNotesArgs, Note, NoteAuthor, NoteChange, NoteExport, NotePlace, SetSharedMemoryArgs,
};
use nexus_protocol::wire::Time;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::{FakeServer, Follows, Watch, clock, text};

/// The most notes in one `listNotes` page.
const PAGE: usize = 200;

#[derive(Debug, Default)]
pub(crate) struct Memory {
    on: bool,
    /// Oldest first.
    notes: Vec<Kept>,
    /// The ids and the versions so far.
    counter: u64,
}

#[derive(Debug, Clone)]
struct Kept {
    note: Note,
    text: String,
}

/// What a watch said last.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Told {
    on: bool,
    /// Newest first.
    notes: Vec<Note>,
}

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn missing() -> ErrorObject {
    ErrorObject::new("note_not_found", "There is no such note.").with_param("note")
}

fn unconfirmed(notes: usize) -> ErrorObject {
    let error = ErrorObject::new("confirmation_required", "The person did not agree to this many notes.");
    error.with_detail("notes", notes.into())
}

/// A place as the fake keeps it. No folder of the fake's computer is in a repository.
fn kept_place(place: NotePlace, param: &str) -> Result<NotePlace, ErrorObject> {
    match place {
        NotePlace::Folder { .. } => Err(refused(param, "Choose a folder in a Git repository.")),
        place => Ok(place),
    }
}

fn kept_text(text: &str) -> Result<String, ErrorObject> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err(refused("text", "Enter text for the memory."));
    }
    Ok(text)
}

fn native(agent: &str, folder: Option<String>) -> Result<(), ErrorObject> {
    if !["claude", "codex"].contains(&agent) {
        return Err(refused("agent", "This agent keeps no memory that Nexus reads."));
    }
    let folder = folder.map_or(Ok(NotePlace::Everywhere), |folder| {
        kept_place(NotePlace::Folder { folder }, "folder")
    });
    folder.map(drop)
}

impl Kept {
    fn answer(&self) -> Value {
        json!({"note": self.note, "text": self.text})
    }

    fn write(&mut self, text: String, version: u64) {
        self.note.preview = text.lines().next().unwrap_or_default().chars().take(80).collect();
        self.note.version = format!("v_{version}");
        self.text = text;
    }

    fn put(&mut self, place: NotePlace) {
        self.note.place_name = match &place {
            NotePlace::Repository { repository } => Some(repository.trim_start_matches("remote:").to_owned()),
            _ => None,
        };
        self.note.place = place;
    }
}

impl Memory {
    pub(crate) fn new(setup: Option<&Vec<SetupNote>>) -> Memory {
        let mut memory = Memory {
            on: setup.is_some(),
            ..Memory::default()
        };
        for SetupNote { text, place } in setup.into_iter().flatten() {
            memory.add(text.clone(), place.clone(), Some("claude"), &clock::time(0));
        }
        memory
    }

    fn add(&mut self, text: String, place: NotePlace, agent: Option<&str>, at: &str) -> &Kept {
        self.counter += 1;
        let mut kept = Kept {
            note: Note {
                id: format!("no_{}", self.counter),
                version: String::new(),
                preview: String::new(),
                name: None,
                place: NotePlace::Everywhere,
                place_name: None,
                saved_by: agent.map_or(NoteAuthor::Person, |_| NoteAuthor::Agent),
                agent: agent.map(str::to_owned),
                saved_at: Time(at.to_owned()),
            },
            text: String::new(),
        };
        kept.write(text, self.counter);
        kept.put(place);
        self.notes.push(kept);
        &self.notes[self.notes.len() - 1]
    }

    /// An agent saves a note, or rewrites the one with the text `was`.
    pub(crate) fn agent_writes(&mut self, note: &Value, at: &str) {
        let written = text(note, "text");
        match self.notes.iter_mut().find(|kept| kept.text == note["was"]) {
            Some(kept) => {
                self.counter += 1;
                kept.write(written, self.counter);
            }
            None => {
                self.add(written, NotePlace::Everywhere, Some("claude"), at);
            }
        }
    }

    fn told(&self) -> Told {
        let shown = self.notes.iter().rev().filter(|_| self.on);
        Told {
            on: self.on,
            notes: shown.map(|kept| kept.note.clone()).collect(),
        }
    }

    fn open(&self) -> Result<(), ErrorObject> {
        match self.on {
            true => Ok(()),
            false => Err(ErrorObject::new("shared_memory_off", "Shared memory is off.")),
        }
    }

    fn at(&self, id: &str) -> Result<usize, ErrorObject> {
        self.notes
            .iter()
            .position(|kept| kept.note.id == id)
            .ok_or_else(missing)
    }

    fn within(&self, place: Option<&NotePlace>) -> usize {
        let inside = |kept: &&Kept| place.is_none_or(|place| *place == kept.note.place);
        self.notes.iter().filter(inside).count()
    }

    fn set(&mut self, args: &Value) -> Answer {
        let args: SetSharedMemoryArgs = parse(args)?;
        if self.on && !args.on && !args.confirmed && !self.notes.is_empty() {
            return Err(unconfirmed(self.notes.len()));
        }
        self.on = args.on;
        Ok(json!({}))
    }

    fn list(&self, args: &Value) -> Answer {
        let args: ListNotesArgs = parse(args)?;
        let place = args.place.map(|place| kept_place(place, "place")).transpose()?;
        let query = args.query.unwrap_or_default().to_lowercase();
        let mut found: Vec<&Note> = Vec::new();
        for kept in self.notes.iter().rev() {
            let text = kept.text.to_lowercase();
            let has = query.split_whitespace().all(|word| text.contains(word));
            if has && place.as_ref().is_none_or(|place| *place == kept.note.place) {
                found.push(&kept.note);
            }
        }
        let start = match &args.cursor {
            None => 0,
            Some(cursor) => cursor
                .parse()
                .map_err(|_| refused("cursor", "cursor is not the next of a page."))?,
        };
        let limit = args.limit.map_or(PAGE, |limit| (limit as usize).clamp(1, PAGE));
        let page: Vec<&&Note> = found.iter().skip(start).take(limit).collect();
        let next = Some(start + limit).filter(|end| *end < found.len());
        let mut answer = json!({"notes": page, "total": found.len()});
        if let Some(next) = next {
            answer["next"] = next.to_string().into();
        }
        Ok(answer)
    }

    /// The notes that go with a cloud session: the repository's first, and never the person's own.
    fn for_cloud(&self, args: &Value) -> Answer {
        let ReadNotesForCloudArgs { repository } = parse(args)?;
        let repository = repository.map(|url| {
            let path = url.split_once("://").map_or(url.as_str(), |(_, path)| path);
            format!("remote:{}", path.trim_end_matches('/').trim_end_matches(".git"))
        });
        let (mut own, mut shared) = (Vec::new(), Vec::new());
        for Kept { note, text } in self.notes.iter().rev().filter(|_| self.on) {
            let list = match &note.place {
                NotePlace::Repository { repository: at } if Some(at) == repository.as_ref() => &mut own,
                NotePlace::Everywhere if note.saved_by != NoteAuthor::Person => &mut shared,
                _ => continue,
            };
            list.push(CloudNote {
                id: note.id.clone(),
                version: note.version.clone(),
                text: text.clone(),
                name: note.name.clone(),
                description: None,
                place: note.place.clone(),
                saved_by: note.saved_by.clone(),
                agent: note.agent.clone(),
                saved_at: note.saved_at.clone(),
            });
        }
        own.append(&mut shared);
        let mut answer = CloudNotes::default();
        let mut bytes = 0;
        for note in own {
            if answer.notes.len() == CLOUD_NOTES || bytes + note.text.len() > CLOUD_NOTE_BYTES {
                answer.left_out += 1;
                continue;
            }
            bytes += note.text.len();
            answer.notes.push(note);
        }
        Ok(json!(answer))
    }

    fn repositories(&self) -> Answer {
        let mut repositories: Vec<Value> = Vec::new();
        for Kept { note, .. } in &self.notes {
            if let NotePlace::Repository { repository } = &note.place
                && !repositories.iter().any(|known| known["repository"] == **repository)
            {
                let notes = self.within(Some(&note.place));
                repositories.push(json!({"repository": repository, "name": note.place_name, "notes": notes}));
            }
        }
        Ok(json!({ "repositories": repositories }))
    }

    fn change(&mut self, args: &Value) -> Answer {
        let args: ChangeNoteArgs = parse(args)?;
        let place = self.at(&args.note)?;
        if self.notes[place].note.version != args.version {
            let error = ErrorObject::new("note_changed", "The note changed.").with_param("version");
            return Err(error.with_detail("current", self.notes[place].answer()));
        }
        let changed = match args.change {
            NoteChange::Edit { text } => {
                let text = kept_text(&text)?;
                self.counter += 1;
                self.notes[place].write(text, self.counter);
                &self.notes[place]
            }
            NoteChange::Move { place: to } => {
                let to = kept_place(to, "place")?;
                self.counter += 1;
                let kept = &mut self.notes[place];
                kept.put(to);
                kept.note.version = format!("v_{}", self.counter);
                kept
            }
            NoteChange::Copy { place: to } => {
                let Kept { note, text } = self.notes[place].clone();
                self.add(text, kept_place(to, "place")?, note.agent.as_deref(), &note.saved_at.0)
            }
        };
        Ok(json!({"note": changed.note.id, "version": changed.note.version}))
    }

    fn delete(&mut self, args: &Value) -> Answer {
        let DeleteNotesArgs { notes, .. } = parse(args)?;
        let named = |kept: &Kept| notes.iter().find(|named| named.note == kept.note.id);
        let stale = |kept: &&Kept| named(kept).is_some_and(|named| named.version != kept.note.version);
        let changed: Vec<&Note> = self.notes.iter().filter(stale).map(|kept| &kept.note).collect();
        if !changed.is_empty() {
            let error = ErrorObject::new("note_changed", "Some of the notes changed.").with_param("notes");
            return Err(error.with_detail("changed", json!(changed)));
        }
        self.notes.retain(|kept| named(kept).is_none());
        Ok(json!({}))
    }

    fn clear(&mut self, args: &Value) -> Answer {
        let ClearNotesArgs { place, count, .. } = parse(args)?;
        let place = place.map(|place| kept_place(place, "place")).transpose()?;
        let there = self.within(place.as_ref());
        if there != count as usize {
            return Err(unconfirmed(there));
        }
        self.notes
            .retain(|kept| place.as_ref().is_some_and(|place| *place != kept.note.place));
        Ok(json!({}))
    }
}

impl FakeServer {
    pub(crate) fn watch_notes(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let Empty {} = parse(args)?;
        let sub = self.new_sub()?;
        after.push(Effect::Notes { sub });
        Ok(json!({"sub": sub}))
    }

    /// The first push of a watch on the notes.
    pub(crate) fn start_notes(&mut self, sub: u32) {
        let watch = Watch {
            session: String::new(),
            follows: Follows::Notes(Told::default()),
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.tell_notes(sub, true);
    }

    pub(crate) fn send_notes(&mut self) {
        for sub in self.watches.keys().copied().collect::<Vec<u32>>() {
            self.tell_notes(sub, false);
        }
    }

    fn tell_notes(&mut self, sub: u32, first: bool) {
        let now = self.memory.told();
        let Some(Follows::Notes(before)) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) else {
            return;
        };
        let before = std::mem::replace(before, now.clone());
        if !first && before == now {
            return;
        }
        // Turned on or off: the app starts over.
        let reset = first || before.on != now.on;
        let changed = now.notes.iter().filter(|note| reset || !before.notes.contains(note));
        let gone = |note: &&Note| !reset && !now.notes.iter().any(|other| other.id == note.id);
        let removed = before.notes.iter().filter(gone).map(|note| &note.id);
        let payload = json!({
            "reset": reset, "more": false, "on": now.on, "unreadable": 0,
            "notes": changed.collect::<Vec<_>>(), "removed": removed.collect::<Vec<_>>(),
        });
        self.send_to(sub, "sharedMemoryChanged", payload, None);
    }

    pub(crate) fn read_notes(&self, name: &str, args: &Value) -> Answer {
        if name == "readNotesForCloud" {
            return self.memory.for_cloud(args);
        }
        self.memory.open()?;
        match name {
            "listNotes" => self.memory.list(args),
            "getNote" => {
                let GetNoteArgs { note } = parse(args)?;
                Ok(self.memory.notes[self.memory.at(&note)?].answer())
            }
            _ => self.memory.repositories(),
        }
    }

    pub(crate) fn change_notes(&mut self, name: &str, args: &Value) -> Answer {
        let at = self.now();
        let memory = &mut self.memory;
        if name == "setSharedMemory" {
            return memory.set(args);
        }
        memory.open()?;
        match name {
            "addNote" => {
                let AddNoteArgs { text, place, .. } = parse(args)?;
                let note = &memory
                    .add(kept_text(&text)?, kept_place(place, "place")?, None, &at)
                    .note;
                Ok(json!({"note": note.id, "version": note.version}))
            }
            "changeNote" => memory.change(args),
            "deleteNotes" => memory.delete(args),
            "clearNotes" => memory.clear(args),
            "moveNotes" => {
                let MoveNotesArgs { folder, .. } = parse(args)?;
                kept_place(NotePlace::Folder { folder }, "folder")?;
                Ok(json!({"notes": 0}))
            }
            "importNotes" => {
                let ImportNotesArgs { agent, folder, .. } = parse(args)?;
                native(&agent, folder)?;
                Ok(json!({"notes": 0}))
            }
            _ => {
                let place = match parse::<ExportNotesArgs>(args)?.to {
                    NoteExport::Agent { agent, folder } => {
                        native(&agent, folder)?;
                        Some(NotePlace::Everywhere)
                    }
                    NoteExport::File { place, .. } => place.map(|place| kept_place(place, "to")).transpose()?,
                };
                Ok(json!({"notes": memory.within(place.as_ref())}))
            }
        }
    }
}
