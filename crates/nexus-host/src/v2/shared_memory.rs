//! The `sharedMemory` operations: the notes that the person's agents share on this computer
//! ([`nexus_agent_memory::Store`]), as the app's Shared memory page shows and changes them.
//!
//! Only a client on this computer has them, as the app actions: the notes are the person's own. An agent keeps to the
//! notes of its session, through its own tools. A server has no store, and a cloud machine has a copy that nobody edits.

mod for_cloud;
mod told;

use std::path::{Path, PathBuf};
use std::time::Duration;

use nexus_agent_memory::{
    Changed, Destination, Entry, NoteChange as Change, Repository, Scope, Source, Store, Uuid, checkout_gone,
    scope_label,
};
use nexus_client::agent_entries::Agent;
use nexus_client::local_agents::native_memory::{ExchangeScope, export_scoped, import_scoped};
use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::shared_memory::{
    AddNoteArgs, ChangeNoteArgs, ClearNotesArgs, DeleteNotesArgs, ExportNotesArgs, GetNoteArgs, ImportNotesArgs,
    ListNoteRepositoriesAnswer, ListNotesAnswer, ListNotesArgs, MoveNotesArgs, NoteChange, NoteCount, NoteExport,
    NotePlace, NoteRepository, NoteSaved, NoteVersion, SetSharedMemoryArgs,
};
use nexus_workbench::Workbench;
use nexus_workbench::event::SessionAgent;

use self::told::{ROWS, TEXT, Told, changes, count, row, whole};
use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};
use crate::server::{Peer, Server};

pub(super) const READS: &[&str] = &[
    ops::ListNotes::INFO.name,
    ops::GetNote::INFO.name,
    ops::ListNoteRepositories::INFO.name,
    ops::ReadNotesForCloud::INFO.name,
];

pub(super) const COMMANDS: &[&str] = &[
    ops::SetSharedMemory::INFO.name,
    ops::AddNote::INFO.name,
    ops::ChangeNote::INFO.name,
    ops::DeleteNotes::INFO.name,
    ops::ClearNotes::INFO.name,
    ops::MoveNotes::INFO.name,
    ops::ImportNotes::INFO.name,
    ops::ExportNotes::INFO.name,
];

/// How often a watch looks whether somebody else changed the notes: agents and the CLI write them from their own
/// processes.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The notes that a client at `peer` may read and change.
fn store(server: &Server, peer: Peer) -> Option<Store> {
    server.local.as_ref().filter(|_| peer == Peer::Local)?;
    server.api.workbench().shared_memory()
}

pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    store(server, peer).is_some()
}

fn wrong(param: &str, reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", reason).with_param(param)
}

fn missing() -> ErrorObject {
    ErrorObject::new("note_not_found", "There is no such note.").with_param("note")
}

fn unconfirmed(notes: usize) -> ErrorObject {
    let error = ErrorObject::new("confirmation_required", "The person did not agree to this many notes.");
    error.with_detail("notes", count(notes).into())
}

/// Why the store did not do it.
fn refused(store: &Store, error: &std::io::Error) -> ErrorObject {
    let reason = error.to_string();
    match store.enabled() {
        Ok(false) => ErrorObject::new("shared_memory_off", reason),
        _ => failed(reason),
    }
}

/// A folder that an app names. Any other path would be read from this process's own folder.
fn folder(path: &str, param: &str) -> Answer<PathBuf> {
    match Path::new(path).is_absolute() {
        true => Ok(PathBuf::from(path)),
        false => Err(wrong(param, format!("{path} is not a full path."))),
    }
}

fn repository(path: &str, param: &str) -> Answer<Repository> {
    let found = Repository::discover(&folder(path, param)?);
    found.ok_or_else(|| wrong(param, "Choose a folder in a Git repository."))
}

/// Runs `git` for a folder, so off the async threads only.
fn destination(place: NotePlace, param: &str) -> Answer<Destination> {
    match place {
        NotePlace::Everywhere => Ok(Destination::AllProjects),
        NotePlace::Folder { folder } => Ok(Destination::Repository(repository(&folder, param)?.key().to_owned())),
        NotePlace::Repository { repository } => {
            let ours = ["remote:", "git:", "file:"]
                .iter()
                .any(|kind| repository.starts_with(kind));
            match ours {
                true => Ok(Destination::Repository(repository)),
                false => Err(wrong(param, "This is no repository from this server.")),
            }
        }
    }
}

/// Where the notes of a place are. The person's own notes and the ones that agents share count in every project.
fn scopes(place: NotePlace, param: &str) -> Answer<Vec<Scope>> {
    Ok(match destination(place, param)? {
        Destination::AllProjects => vec![Scope::Personal, Scope::Shared],
        Destination::Repository(key) => vec![Scope::Repository(key)],
    })
}

fn find(store: &Store, id: &str) -> Answer<Entry> {
    let id = Uuid::parse_str(id).map_err(|_| missing())?;
    let mut all = store.all_entries().map_err(|error| refused(store, &error))?.entries;
    let at = all.iter().position(|entry| entry.id == id).ok_or_else(missing)?;
    Ok(all.swap_remove(at))
}

fn list(store: &Store, args: ListNotesArgs) -> Answer<ListNotesAnswer> {
    let scopes = args.place.map(|place| scopes(place, "place")).transpose()?;
    let mut found = store.all_entries().map_err(|error| refused(store, &error))?.entries;
    let query = args.query.unwrap_or_default();
    found.retain(|entry| scopes.as_ref().is_none_or(|scopes| scopes.contains(&entry.scope)) && entry.matches(&query));
    let total = count(found.len());
    let page = told::page(found, args.cursor.as_deref(), args.limit);
    let (notes, next) = page.ok_or_else(|| wrong("cursor", "cursor is not the next of a page."))?;
    Ok(ListNotesAnswer { notes, total, next })
}

/// The repositories of the notes and of the projects here, by name. It runs `git` for each project.
fn repositories(store: &Store, workbench: &Workbench) -> Answer<Vec<NoteRepository>> {
    let notes = store.all_entries().map_err(|error| refused(store, &error))?.entries;
    let mut all: Vec<NoteRepository> = Vec::new();
    let mut add = |key: String, notes: u32, folder: Option<String>| {
        let at = all.iter().position(|known| known.repository == key).unwrap_or_else(|| {
            let scope = Scope::Repository(key.clone());
            all.push(NoteRepository {
                name: scope_label(&scope).title,
                gone: checkout_gone(&scope),
                repository: key,
                notes: 0,
                folders: Vec::new(),
            });
            all.len() - 1
        });
        all[at].notes += notes;
        all[at].folders.extend(folder);
    };
    for entry in notes {
        if let Scope::Repository(key) = entry.scope {
            add(key, 1, None);
        }
    }
    for project in workbench.projects().map_err(failed)? {
        if let Some(repository) = Repository::discover(Path::new(&project.path)) {
            add(repository.key().to_owned(), 0, Some(project.path.clone()));
        }
    }
    all.sort_by_key(|repository| repository.name.to_lowercase());
    Ok(all)
}

fn set(store: &Store, args: &SetSharedMemoryArgs) -> Answer<Empty> {
    let problem = |error| failed(std::io::Error::to_string(&error));
    if args.on || args.confirmed {
        store.set_enabled(args.on).map_err(problem)?;
    } else if !store.disable_if_empty().map_err(problem)? {
        let there = store.all_entries().map_err(problem)?;
        return Err(unconfirmed(there.entries.len()));
    }
    Ok(Empty {})
}

/// The text of a note, as the store takes it.
fn text(text: String) -> Answer<String> {
    match text.trim().is_empty() {
        true => Err(wrong("text", "Enter text for the memory.")),
        false => Ok(text),
    }
}

fn add(store: &Store, args: AddNoteArgs) -> Answer<NoteSaved> {
    let scope = match destination(args.place, "place")? {
        Destination::AllProjects => Scope::Personal,
        Destination::Repository(key) => Scope::Repository(key),
    };
    let added = store.remember(scope, Source::Person, &text(args.text)?);
    Ok(saved(&added.map_err(|error| refused(store, &error))?))
}

/// No text of the note, and nothing of it: the answers of commands stay in the store of the sessions, also after the
/// person deletes the note.
fn saved(entry: &Entry) -> NoteSaved {
    NoteSaved {
        note: entry.id.to_string(),
        version: entry.version(),
    }
}

fn change(store: &Store, args: ChangeNoteArgs) -> Answer<NoteSaved> {
    let id = Uuid::parse_str(&args.note).map_err(|_| missing())?;
    let change = match args.change {
        NoteChange::Edit { text: new } => {
            // The app saw only a part of a longer one, and an edit would drop the rest.
            if find(store, &args.note)?.text.len() > TEXT {
                return Err(wrong("note", "This note is too long to edit here."));
            }
            Change::Edit(text(new)?)
        }
        NoteChange::Move { place } => Change::Move(destination(place, "place")?),
        NoteChange::Copy { place } => Change::Copy(destination(place, "place")?),
    };
    let changed = store.change_note(id, Some(&args.version), &change);
    match changed.map_err(|error| refused(store, &error))? {
        Changed::Done(entry) => Ok(saved(&entry)),
        Changed::Missing => Err(missing()),
        Changed::Stale(entry) => {
            let current = serde_json::to_value(whole(&entry)).unwrap_or_default();
            let error = ErrorObject::new("note_changed", "The note changed after the person saw it.");
            Err(error.with_param("version").with_detail("current", current))
        }
    }
}

fn delete(store: &Store, notes: Vec<NoteVersion>) -> Answer<Empty> {
    // What is no id of ours names no note, so there is nothing to delete.
    let known = notes
        .into_iter()
        .filter_map(|named| Some((Uuid::parse_str(&named.note).ok()?, named.version)));
    let deleted = store.forget_notes(&known.collect::<Vec<_>>());
    match deleted.map_err(|error| refused(store, &error))? {
        Ok(()) => Ok(Empty {}),
        Err(changed) => {
            let changed: Vec<_> = changed.iter().take(ROWS).map(row).collect();
            let changed = serde_json::to_value(changed).unwrap_or_default();
            let error = ErrorObject::new("note_changed", "Some of the notes changed after the person saw them.");
            Err(error.with_param("notes").with_detail("changed", changed))
        }
    }
}

fn clear(store: &Store, args: ClearNotesArgs) -> Answer<Empty> {
    let scopes = args.place.map(|place| scopes(place, "place")).transpose()?;
    let cleared = store.forget_counted(scopes.as_deref(), args.count as usize);
    let cleared = cleared.map_err(|error| refused(store, &error))?;
    cleared.map(|()| Empty {}).map_err(unconfirmed)
}

/// Gives the notes of `from` to the repository that a folder is in.
fn reconnect(store: &Store, args: MoveNotesArgs) -> Answer<NoteCount> {
    let from = NotePlace::Repository {
        repository: args.repository,
    };
    let (from, to) = (scopes(from, "repository")?, repository(&args.folder, "folder")?.scope());
    let moved = from.first().map_or(Ok(0), |from| store.reconnect(from, &to));
    Ok(NoteCount {
        notes: count(moved.map_err(|error| refused(store, &error))?),
    })
}

/// An agent whose own memory Nexus reads and writes, and the folder of its login.
struct Native {
    agent: Agent,
    named: SessionAgent,
    own: PathBuf,
    checkout: Option<PathBuf>,
}

impl Native {
    fn new(server: &Server, name: &str, checkout: Option<&str>) -> Answer<Native> {
        let none = || wrong("agent", "This agent keeps no memory that Nexus reads.");
        let named = SessionAgent::parse(name).ok_or_else(none)?;
        let agent = named
            .coding()
            .filter(|agent| [Agent::Claude, Agent::Codex].contains(agent));
        let own = server.hub.agents.programs.own_folder(server, named);
        Ok(Native {
            agent: agent.ok_or_else(none)?,
            named,
            own: own.ok_or_else(none)?,
            checkout: match checkout {
                Some(path) => {
                    repository(path, "folder")?;
                    Some(PathBuf::from(path))
                }
                None => None,
            },
        })
    }

    fn scope(&self) -> ExchangeScope<'_> {
        self.checkout
            .as_deref()
            .map_or(ExchangeScope::Shared, ExchangeScope::Checkout)
    }

    /// The folder of its login, and of each extra account that the person added.
    fn profiles(&self, workbench: &Workbench) -> Vec<PathBuf> {
        let accounts = workbench.accounts(self.named).into_iter();
        let extra = accounts.filter_map(|account| workbench.account_dir(self.named, &account).ok());
        std::iter::once(self.own.clone()).chain(extra).collect()
    }
}

/// `git` or an agent's own files said no, in words for the person.
fn exchanged(store: &Store, notes: std::io::Result<usize>) -> Answer<NoteCount> {
    let notes = notes.map_err(|error| {
        let refusal = refused(store, &error);
        match refusal.code.as_str() {
            "shared_memory_off" => refusal,
            _ => ErrorObject::new("invalid_request", refusal.message),
        }
    })?;
    Ok(NoteCount { notes: count(notes) })
}

fn import(server: &Server, store: &Store, args: &ImportNotesArgs) -> Answer<NoteCount> {
    let native = Native::new(server, &args.agent, args.folder.as_deref())?;
    let profiles = native.profiles(server.api.workbench());
    exchanged(store, import_scoped(store, native.agent, &profiles, native.scope()))
}

fn export(server: &Server, store: &Store, to: NoteExport) -> Answer<NoteCount> {
    match to {
        NoteExport::Agent { agent, folder } => {
            let native = Native::new(server, &agent, folder.as_deref())?;
            exchanged(store, export_scoped(store, native.agent, &native.own, native.scope()))
        }
        NoteExport::File { path, place } => {
            let file = folder(&path, "to")?;
            if file.file_name().is_none() {
                return Err(wrong("to", format!("{path} is no file.")));
            }
            let scopes = place.map(|place| scopes(place, "to")).transpose()?;
            let written = match scopes.as_deref().and_then(<[Scope]>::first) {
                Some(scope) => store.export_scope_markdown(scope, &file),
                None => store.export_all_markdown(&file),
            };
            exchanged(store, written)
        }
    }
}

impl Client {
    pub(super) fn notes_here(&self, call: &str) -> Answer<Store> {
        store(&self.server, self.peer).ok_or_else(|| {
            let message = format!("This Nexus host does not offer {call} here.");
            ErrorObject::new("unknown_call", message)
        })
    }

    pub(super) async fn read_notes(&self, call: Call) -> Answer {
        let store = self.notes_here(&call.call)?;
        if call.call == ops::ListNotes::INFO.name {
            let args = args::<ops::ListNotes>(call.args)?;
            return ok::<ops::ListNotes>(&read(self.workbench(), move |_| list(&store, args)).await?);
        }
        if call.call == ops::GetNote::INFO.name {
            let GetNoteArgs { note } = args::<ops::GetNote>(call.args)?;
            let note = read(self.workbench(), move |_| Ok(whole(&find(&store, &note)?)));
            return ok::<ops::GetNote>(&note.await?);
        }
        if call.call == ops::ReadNotesForCloud::INFO.name {
            let args = args::<ops::ReadNotesForCloud>(call.args)?;
            let notes = read(self.workbench(), move |workbench| {
                for_cloud::read(&store, workbench, &args)
            });
            return ok::<ops::ReadNotesForCloud>(&notes.await?);
        }
        let Empty {} = args::<ops::ListNoteRepositories>(call.args)?;
        let repositories = read(self.workbench(), move |workbench| repositories(&store, workbench)).await?;
        ok::<ops::ListNoteRepositories>(&ListNoteRepositoriesAnswer { repositories })
    }

    pub(super) async fn change_notes(&self, call: Call) -> Answer {
        let store = self.notes_here(&call.call)?;
        let (workbench, server) = (self.workbench(), self.server.clone());
        match call.call.as_str() {
            name if name == ops::SetSharedMemory::INFO.name => {
                let args = args::<ops::SetSharedMemory>(call.args)?;
                ok::<ops::SetSharedMemory>(&read(workbench, move |_| set(&store, &args)).await?)
            }
            name if name == ops::AddNote::INFO.name => {
                let args = args::<ops::AddNote>(call.args)?;
                ok::<ops::AddNote>(&read(workbench, move |_| add(&store, args)).await?)
            }
            name if name == ops::ChangeNote::INFO.name => {
                let args = args::<ops::ChangeNote>(call.args)?;
                ok::<ops::ChangeNote>(&read(workbench, move |_| change(&store, args)).await?)
            }
            name if name == ops::DeleteNotes::INFO.name => {
                let DeleteNotesArgs { notes, .. } = args::<ops::DeleteNotes>(call.args)?;
                ok::<ops::DeleteNotes>(&read(workbench, move |_| delete(&store, notes)).await?)
            }
            name if name == ops::ClearNotes::INFO.name => {
                let args = args::<ops::ClearNotes>(call.args)?;
                ok::<ops::ClearNotes>(&read(workbench, move |_| clear(&store, args)).await?)
            }
            name if name == ops::MoveNotes::INFO.name => {
                let args = args::<ops::MoveNotes>(call.args)?;
                ok::<ops::MoveNotes>(&read(workbench, move |_| reconnect(&store, args)).await?)
            }
            name if name == ops::ImportNotes::INFO.name => {
                let args = args::<ops::ImportNotes>(call.args)?;
                ok::<ops::ImportNotes>(&read(workbench, move |_| import(&server, &store, &args)).await?)
            }
            _ => {
                let ExportNotesArgs { to, .. } = args::<ops::ExportNotes>(call.args)?;
                ok::<ops::ExportNotes>(&read(workbench, move |_| export(&server, &store, to)).await?)
            }
        }
    }
}

/// What the store has now, and the stamp it had just before. None: it still has `stamp`.
fn look(store: &Store, stamp: Option<&str>) -> std::io::Result<Option<(String, Told)>> {
    let now = store.stamp()?;
    if stamp == Some(now.as_str()) {
        return Ok(None);
    }
    let told = match store.enabled()? {
        true => told::told(&store.all_entries()?),
        false => Told::default(),
    };
    Ok(Some((now, told)))
}

async fn looks(client: &Client, store: &Store, stamp: Option<String>) -> Answer<Option<(String, Told)>> {
    let store = store.clone();
    read(client.workbench(), move |_| {
        look(&store, stamp.as_deref())
            // Turned off between the two reads: that is a change, and the next look says it.
            .or_else(|error| {
                store
                    .enabled()
                    .and_then(|on| if on { Err(error) } else { look(&store, None) })
            })
            .map_err(|error| failed(error.to_string()))
    })
    .await
}

pub(super) async fn watch(client: &Client, call: Call, pushes: &Pushes) -> Result<(), Over> {
    let Call { id, args: given, call } = call;
    let mut commands = client.running.note_commands();
    let opened = async {
        client.reachable()?;
        let store = client.notes_here(&call)?;
        let Empty {} = args::<ops::WatchSharedMemory>(given)?;
        let first = looks(client, &store, None).await?;
        Ok((store, first.unwrap_or_default()))
    };
    let (store, (mut stamp, mut told)) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchSharedMemory>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    for push in changes(None, &told) {
        pushes.send("sharedMemoryChanged", &push).await?;
    }
    loop {
        tokio::select! {
            changed = commands.changed() => changed.map_err(|_| Over)?,
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
        let now = match looks(client, &store, Some(stamp.clone())).await {
            Ok(Some((now, next))) => {
                stamp = now;
                next
            }
            Ok(None) => continue,
            Err(error) => return Err(pushes.end(error).await),
        };
        // An app gets the answer to its command before what the command did.
        client.running.answered_on_notes().await;
        for push in changes(Some(&told), &now) {
            pushes.send("sharedMemoryChanged", &push).await?;
        }
        told = now;
    }
}
