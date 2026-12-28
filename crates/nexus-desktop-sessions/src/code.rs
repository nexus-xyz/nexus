//! Code sessions, read from the Nexus app's own event log (`workbench.sqlite3`, through `nexus-workbench`'s store), so
//! the sidebar and the transcript show the same sessions as the Nexus app, live while it runs them.
//!
//! Reading needs no lock. Running sessions does: `code_run.rs` takes the store's lock (`run/workbench.lock`) when the
//! Nexus app does not hold it, and this reader then follows what this build's own agents write.

use std::collections::{BTreeMap, HashMap};

use nexus_workbench::crew_fold::{CrewCounts, fold_crew};
#[cfg(test)]
use nexus_workbench::event::Decision;
use nexus_workbench::event::{SessionAgent, StoredEvent, WbEvent};
use nexus_workbench::interrupt::interrupted_since_message;
use nexus_workbench::queued_delivery::Queue;
use nexus_workbench::session_owner::{SessionOwner, Viewer};
use nexus_workbench::session_scope::SessionScope;
use nexus_workbench::store::Store;

pub mod cloud_children;
pub mod cloud_rows;
mod engine_rows;
#[cfg(test)]
mod overview_tests;
mod source_memo;

use crate::services::auto_preview::{self, Signal};

/// How many events the transcript reads at a time: the latest ones as a session opens, then a page more each time the
/// reader scrolls near its top (the Nexus app's `wb_thread_page` pages, `store.ts`'s `loadOlder`).
pub const EVENTS: usize = 600;

/// The local machine name used by Workbench surfaces.
pub use nexus_desktop_values::THIS_COMPUTER;

/// The Desktop label when a custom session has no approved profile name.
pub const CUSTOM_AGENT_LABEL: &str = "Custom agent";

/// A session's transcript as read: its blocks from event `start` to the end.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    pub queue: Queue,
    /// When the agent read each of the person's messages, by its `User` event (`WbEvent::Read`): the bubble's "Read".
    /// A message sent while nothing ran is read too; the Nexus agent and older logs say nothing.
    pub reads: BTreeMap<i64, i64>,
    pub context_estimate: nexus_workbench::context_breakdown::Estimate,
    pub blocks: Vec<Block>,
    /// The event each block starts at, by block: where a jump to an event lands ([`locate`]).
    pub starts: Vec<i64>,
    /// The last event's number, to tell when it changed.
    pub last: i64,
    /// The first event read; None while the session has none.
    pub start: Option<i64>,
    /// Older events exist before `start`.
    pub more: bool,
    /// What the turn still running has cost so far; None when no turn runs.
    pub turn_cost: Option<f64>,
    /// How long the session's prompt cache stays warm, from its usage events (`nexus_workbench::prompt_cache`).
    pub cache: nexus_workbench::prompt_cache::CacheClock,
    /// How much of the input the session's own calls read from the prompt cache, and its misses
    /// (`nexus_workbench::cache_report`).
    pub cache_use: nexus_workbench::cache_report::CacheReport,
    /// Server-start signals from the same event snapshot, for the local session's Browser.
    pub signals: Vec<Signal>,
    /// A turn ended interrupted since the person's last message (`nexus_workbench::interrupt`).
    pub interrupted: bool,
    /// What its sub-agents and background commands do, as the events read show (`nexus_workbench::crew_fold`).
    pub crew: CrewCounts,
    /// The person's messages that are versions of one message (an edit's), by their `User` events, oldest first
    /// ([`versions::message_versions`]).
    pub versions: Vec<Vec<i64>>,
}

impl Transcript {
    /// The transcript of `events`, oldest first, that hold every event from the first one's to the session's end.
    pub fn of(events: Vec<(i64, i64, WbEvent)>) -> Transcript {
        Self::for_agent(events, None)
    }

    /// Fold the transcript with the session's agent for commands before the first recorded switch.
    pub fn for_agent(events: Vec<(i64, i64, WbEvent)>, agent: Option<SessionAgent>) -> Transcript {
        Self::fold(events, true, agent)
    }

    /// Custom ACP records each prompt only when its runtime takes it from the queue.
    pub(crate) fn of_delivered(events: Vec<(i64, i64, WbEvent)>) -> Transcript {
        Self::fold(events, false, Some(SessionAgent::Acp))
    }

    fn fold(events: Vec<(i64, i64, WbEvent)>, track_queue: bool, agent: Option<SessionAgent>) -> Transcript {
        let queue = if track_queue {
            Queue::of(&events)
        } else {
            Queue::default()
        };
        let reads = reads(&events);
        let context_estimate =
            nexus_workbench::context_breakdown::Estimate::of(events.iter().map(|(_, _, event)| event));
        let cache = nexus_workbench::prompt_cache::CacheClock::of(events.iter().map(|(_, at, event)| (*at, event)));
        let cache_use =
            nexus_workbench::cache_report::CacheReport::of(events.iter().map(|(_, at, event)| (*at, event)));
        let start = events.first().map(|event| event.0);
        let last = events.last().map(|event| event.0).unwrap_or(0);
        let signals = auto_preview::signals(events.iter().map(|(seq, _, event)| (*seq, event)));
        let versions = versions::message_versions(events.iter().map(|(seq, _, event)| (*seq, event)));
        let stored: Vec<StoredEvent> = events
            .into_iter()
            .map(|(seq, at, event)| StoredEvent {
                thread_id: String::new(),
                seq,
                at,
                event,
            })
            .collect();
        // The agent only names the lead and its controls; the counts read the same for each.
        let crew = fold_crew(&stored, SessionAgent::Claude).counts;
        let interrupted = interrupted_since_message(&stored);
        let (blocks, starts, turn_cost) = read_blocks_for_agent(
            stored.into_iter().map(|stored| (stored.seq, stored.at, stored.event)),
            track_queue,
            agent,
        );
        Transcript {
            queue,
            reads,
            signals,
            context_estimate,
            blocks,
            starts,
            turn_cost,
            cache,
            cache_use,
            last,
            start,
            // Event numbers start at 1 in each session.
            more: start.is_some_and(|start| start > 1),
            interrupted,
            crew,
            versions,
        }
    }
}

/// The messages that wait behind the running turn, by their numbers, in their order.
pub fn queued(blocks: &[Block]) -> impl Iterator<Item = (i64, &str)> {
    blocks.iter().filter_map(|block| match block {
        Block::Queued { seq, text } => Some((*seq, text.as_str())),
        _ => None,
    })
}

pub struct CodeStore {
    data: std::path::PathBuf,
    store: Store,
    scope: SessionScope,
    /// The fingerprint of the sign-in whose sessions it shows ([`CodeStore::seen_by`]).
    sign_in: Option<String>,
    include_local: bool,
    /// What [`CodeStore::is_local_session`] and [`CodeStore::local_source`] read, until another connection writes the store.
    sources: source_memo::SourceMemo,
}

pub use crate::models::code_sessions::{Aside, CodeProject, CodeSession, SideChatActivity, Status};

/// Where a session works: its worktree, or its project's folder.
pub use nexus_workbench::reader::SessionFolder;

impl CodeStore {
    /// The concrete local reader's immutable locator, independent of the visible route or current runner.
    pub fn store_source(&self) -> (&std::path::Path, &str) {
        (&self.data, self.scope.as_str())
    }
    /// The store for the sessions of `scope` (`<gateway>|<org>`), or `None` when the Nexus app has none on this computer.
    pub fn open(scope: impl Into<SessionScope>) -> Result<Option<CodeStore>, String> {
        match crate::paths::data_dir() {
            Some(dir) => Self::open_in(&dir, scope),
            None => Ok(None),
        }
    }

    /// [`CodeStore::open`] on the store in the data folder `dir`. For reads only (`local_store.rs`): it neither migrates
    /// nor writes, so it never waits for a running session's write lock.
    pub fn open_in(dir: &std::path::Path, scope: impl Into<SessionScope>) -> Result<Option<CodeStore>, String> {
        Ok(crate::local_store::open_in(dir)?.map(|store| CodeStore {
            data: dir.to_path_buf(),
            sources: source_memo::SourceMemo::new(&store),
            store,
            scope: scope.into(),
            sign_in: None,
            include_local: false,
        }))
    }

    /// The same store for the person signed in with the credential of this fingerprint. Without one it shows the
    /// organization's sessions that name nobody.
    pub fn seen_by(mut self, sign_in: Option<String>) -> CodeStore {
        self.sign_in = sign_in;
        self.sources.clear();
        self
    }

    fn sees(&self, owner: &SessionOwner) -> bool {
        self.reader().sees(owner)
    }

    /// The desktop may show its own account-free ledger alongside the current organization.
    pub fn include_local(&mut self) {
        self.include_local = !self.scope.is_local();
        self.sources.clear();
    }

    /// Where session `thread_id` works, when it is a stored session of this scope that is not account-free: the
    /// store's part of a detached Files or Commands key. Read again only after another connection writes the store.
    pub fn local_source(&self, thread_id: &str) -> Option<SessionFolder> {
        self.sources.source(&self.store, thread_id, || {
            if self.is_local_session(thread_id) {
                return None;
            }
            self.summary(thread_id).ok()??;
            self.folder(thread_id).ok()
        })
    }

    /// Read again only after another connection writes the store.
    pub fn is_local_session(&self, thread: &str) -> bool {
        self.sources.local(&self.store, thread, || {
            self.store
                .owner_of(thread)
                .ok()
                .flatten()
                .is_some_and(|owner| SessionScope::decode(owner.scope()).is_local())
        })
    }

    /// Session `thread_id` as it is stored, when it is in this scope, with the live fields the workbench last pushed
    /// (`live_fields.rs`). One indexed row, so it may run on the UI thread.
    pub fn summary(&self, thread_id: &str) -> Result<Option<nexus_workbench::event::ThreadSummary>, String> {
        Ok(self
            .store
            .thread(thread_id)
            .map_err(|error| error.to_string())?
            .filter(|record| self.sees(&record.scope))
            .map(|record| live(record.summary)))
    }

    /// Scoped, indexed sequence baseline for a newly admitted Files owner; no event bodies are read.
    pub fn event_sequence(&self, thread_id: &str) -> Result<Option<i64>, String> {
        if self.summary(thread_id)?.is_none() {
            return Ok(None);
        }
        self.store
            .reader()
            .latest_event_seq(thread_id)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    /// Where a session works, as the Nexus app finds it (`nexus_workbench::reader::folder`).
    pub fn folder(&self, thread_id: &str) -> Result<SessionFolder, String> {
        nexus_workbench::reader::folder(&self.store, thread_id)
    }

    /// The pull request linked to a session, as its topbar shows it: a review's, else the one opened from the app.
    pub fn pull_request(&self, thread_id: &str) -> Option<String> {
        let record = self.store.thread(thread_id).ok()??;
        CodeSession::of(record.summary).pull_request
    }

    /// A project's own folder, for the Workbench on the New session screen.
    pub fn project_folder(&self, project_id: &str) -> Result<std::path::PathBuf, String> {
        self.store
            .project(project_id)
            .map_err(|error| error.to_string())?
            .map(|project| project.path.into())
            .ok_or_else(|| "This project is gone.".to_string())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn projects(&self) -> Result<Vec<CodeProject>, String> {
        self.reader().projects()
    }

    /// A Send reader for the store's scans: transcripts, projects and search. Use it on the background executor only;
    /// debug builds assert that (`ui_thread`). The single-row reads above may run on the UI thread.
    pub fn reader(&self) -> CodeReader {
        CodeReader {
            reader: self.store.reader(),
            scope: self.scope.clone(),
            sign_in: self.sign_in.clone(),
            include_local: self.include_local,
        }
    }
}

/// A stored summary with the live fields the workbench last pushed for it (`live_fields.rs`).
fn live(mut thread: nexus_workbench::event::ThreadSummary) -> nexus_workbench::event::ThreadSummary {
    crate::live_fields::apply(&mut thread);
    thread
}

pub struct CodeReader {
    scope: SessionScope,
    sign_in: Option<String>,
    include_local: bool,
    reader: nexus_workbench::store::Reader,
}

impl CodeReader {
    fn viewer(&self) -> Viewer {
        self.reader.viewer(self.sign_in.as_deref())
    }

    /// Whether the session of `owner` is one that this list shows.
    fn sees(&self, owner: &SessionOwner) -> bool {
        self.in_scope(owner) || (self.include_local && SessionScope::decode(owner).is_local())
    }

    /// The same, without the sessions that were made with no account.
    fn in_scope(&self, owner: &SessionOwner) -> bool {
        owner.scope() == self.scope.as_str() && self.reader.sees(&self.viewer(), owner)
    }

    /// The person's sessions in `scope`.
    fn threads_in(&self, scope: &str) -> Result<Vec<nexus_workbench::store::ThreadRecord>, String> {
        let mut records = self.store().threads(scope)?;
        let viewer = self.viewer();
        records.retain(|record| self.reader.sees(&viewer, &record.scope));
        Ok(records)
    }

    /// Point validation against this concrete scoped reader. No replacement store or runner is resolved.
    pub fn matches_session(&self, session: &str, created: i64, project: &str, folder: &SessionFolder) -> bool {
        let Some(record) = self.reader.thread(session).ok().flatten() else {
            return false;
        };
        if !self.in_scope(&record.scope) || record.summary.created_at != created || record.summary.project_id != project
        {
            return false;
        }
        let worktree = if record.summary.side_chat {
            let Some(source) = record.summary.source_thread_id.as_deref() else {
                return false;
            };
            let Some(parent) = self
                .reader
                .thread(source)
                .ok()
                .flatten()
                .filter(|parent| self.in_scope(&parent.scope))
            else {
                return false;
            };
            parent.summary.worktree
        } else {
            record.summary.worktree
        };
        match worktree {
            Some(worktree) => {
                !worktree.removed
                    && std::path::Path::new(&worktree.path) == folder.path
                    && folder.base.as_deref() == Some(worktree.base.as_str())
            }
            None => {
                folder.base.is_none()
                    && self
                        .reader
                        .project_path(project)
                        .ok()
                        .flatten()
                        .is_some_and(|path| std::path::Path::new(&path) == folder.path)
            }
        }
    }

    /// The side conversations belonging to one parent, read on the background executor.
    pub fn side_chats(&self, parent: &str) -> Result<Vec<nexus_workbench::event::ThreadSummary>, String> {
        Ok(self
            .threads_in(self.scope.as_str())?
            .into_iter()
            .map(|record| record.summary)
            .filter(|summary| summary.side_chat && summary.source_thread_id.as_deref() == Some(parent))
            .collect())
    }

    /// The store, for a read that scans: every read here may take milliseconds, so it never runs on the UI thread.
    #[track_caller]
    fn store(&self) -> &nexus_workbench::store::Reader {
        crate::ui_thread::assert_off("A Code store scan");
        &self.reader
    }

    /// The sessions whose prompts or answers hold every word of `typed` (3+ letters each), as (session id, the event, a line
    /// around the match with the match between `\u{2}` and `\u{3}`), the latest first (`wb_search`).
    pub fn search(&self, typed: &str, limit: usize) -> Result<Vec<(String, i64, String)>, String> {
        let additional_scope = self.include_local.then_some(SessionScope::local_text());
        Ok(self
            .store()
            .search_scopes(self.scope.as_str(), additional_scope, &self.viewer(), typed, limit)?
            .into_iter()
            .map(|hit| (hit.thread_id, hit.seq, hit.snippet))
            .collect())
    }

    fn visible_threads(&self) -> Result<Vec<nexus_workbench::store::ThreadRecord>, String> {
        let mut records = self.threads_in(self.scope.as_str())?;
        if self.include_local {
            records.extend(self.threads_in(SessionScope::local_text())?);
        }
        Ok(records)
    }

    /// The archived projects, by name: the sidebar's "Archived" group offers each one back.
    pub fn archived_projects(&self) -> Result<Vec<ArchivedProject>, String> {
        let projects = self.store().projects().map_err(|error| error.to_string())?;
        Ok(archived_projects(projects))
    }

    /// The sidebar's active projects and archived sessions, from one scoped thread snapshot.
    /// A project read failure still leaves the archived sessions available.
    pub fn overview(&self) -> (Result<Vec<CodeProject>, String>, Result<Vec<CodeSession>, String>) {
        self.overview_from(self.sidebar_threads(), HashMap::new())
    }

    /// [`CodeReader::overview`] from what `engine` says of the sessions while it says it, with the custom agents' own.
    pub async fn sidebar_overview(
        &self,
        engine: Option<&std::sync::Arc<crate::code_run::session_logs::SessionLogs>>,
        local: Option<&crate::code_run::LocalSessions>,
    ) -> (Result<Vec<CodeProject>, String>, Result<Vec<CodeSession>, String>) {
        let epoch = local.and_then(|local| local.sidebar_epoch(self.scope.as_str()));
        let Some((local, epoch)) = local.zip(epoch) else {
            return self.overview_from(self.told_threads(engine), HashMap::new());
        };
        let threads = match self.told_threads(engine) {
            Ok(threads) => threads,
            Err(error) => return (Err(error.clone()), Err(error)),
        };
        let sessions = local.list_from(threads, Some(epoch)).await;
        let admitted = local.sidebar_epoch(self.scope.as_str()) == Some(epoch);
        let mut profiles = HashMap::new();
        let threads = sessions
            .into_iter()
            .filter_map(|session| {
                if let Some(name) = session.profile_name {
                    if !admitted {
                        return None;
                    }
                    profiles.insert(session.summary.id.clone(), (name, session.profile_icon));
                }
                Some(session.summary)
            })
            .collect();
        self.overview_from(Ok(threads), profiles)
    }

    /// Every session, from the engine while it tells the list and from the store else.
    fn told_threads(
        &self,
        engine: Option<&std::sync::Arc<crate::code_run::session_logs::SessionLogs>>,
    ) -> Result<Vec<nexus_workbench::event::ThreadSummary>, String> {
        let told = engine
            .and_then(|engine| engine.sessions(|rows| engine_rows::summaries(rows, &self.scope, self.include_local)));
        match told {
            Some(threads) => {
                let mut threads: Vec<_> = threads.into_iter().map(live).collect();
                self.file_no_project(&mut threads)?;
                Ok(threads)
            }
            None => self.sidebar_threads(),
        }
    }

    /// The protocol names no project for a session that has none. The sidebar lists it under its folder.
    fn file_no_project(&self, threads: &mut [nexus_workbench::event::ThreadSummary]) -> Result<(), String> {
        if threads.iter().all(|thread| !thread.project_id.is_empty()) {
            return Ok(());
        }
        let mut projects = self.store().projects_of_threads()?;
        for thread in threads.iter_mut().filter(|thread| thread.project_id.is_empty()) {
            thread.project_id = projects.remove(&thread.id).unwrap_or_default();
        }
        Ok(())
    }

    fn sidebar_threads(&self) -> Result<Vec<nexus_workbench::event::ThreadSummary>, String> {
        Ok(self
            .visible_threads()?
            .into_iter()
            .map(|record| live(record.summary))
            .collect())
    }

    fn overview_from(
        &self,
        threads: Result<Vec<nexus_workbench::event::ThreadSummary>, String>,
        mut profiles: HashMap<String, (String, Option<nexus_desktop_ui::profile_mark::ProfileImage>)>,
    ) -> (Result<Vec<CodeProject>, String>, Result<Vec<CodeSession>, String>) {
        let threads = match threads {
            Ok(threads) => threads,
            Err(error) => return (Err(error.clone()), Err(error)),
        };
        let (archived, active): (Vec<_>, Vec<_>) = threads.into_iter().partition(|thread| thread.archived);
        let mut row = |thread| {
            let mut session = CodeSession::of(thread);
            if let Some((name, icon)) = profiles.remove(&session.id) {
                session.profile_name = Some(name);
                session.profile_icon = icon;
            }
            session
        };
        let mut archived: Vec<_> = archived
            .into_iter()
            .filter(|thread| !thread.side_chat)
            .map(&mut row)
            .collect();
        archived.sort_by(list_order);
        let projects = self
            .store()
            .projects()
            .map(|projects| group_rows(projects, active, None, row))
            .map_err(|error| error.to_string());
        (projects, Ok(archived))
    }

    /// The cloud children this computer's sessions started ([`cloud_children::adopt`] files them).
    pub fn cloud_children(&self) -> Vec<nexus_workbench::linked::cloud::CloudChild> {
        self.store().cloud_children().unwrap_or_default()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn projects(&self) -> Result<Vec<CodeProject>, String> {
        self.overview().0
    }

    /// The agent's slash commands, as it last reported them (its `commands` event, carried past any page): None until
    /// it has.
    pub fn commands(&self, thread_id: &str) -> Option<Vec<String>> {
        let page = self.store().events_page(thread_id, None, Some(1)).ok()?;
        page.carried
            .into_iter()
            .chain(page.events)
            .rev()
            .find_map(|stored| match stored.event {
                WbEvent::Commands { commands } => Some(commands),
                _ => None,
            })
    }

    /// The session as the store keeps it and its latest page with the events carried past it: what the Connection pane
    /// reads while the Nexus app runs the sessions (`nexus_workbench::connection_view`).
    pub fn connection_read(
        &self,
        thread_id: &str,
    ) -> Result<
        (
            Option<nexus_workbench::event::ThreadSummary>,
            Vec<nexus_workbench::event::StoredEvent>,
        ),
        String,
    > {
        let page = self
            .store()
            .events_page(thread_id, None, Some(1))
            .map_err(|error| error.to_string())?;
        let summary = self
            .reader
            .thread(thread_id)?
            .filter(|record| self.sees(&record.scope))
            .map(|record| record.summary);
        Ok((summary, page.carried.into_iter().chain(page.events).collect()))
    }

    /// One bounded, metadata-only completion page from the original scoped session, on a worker.
    pub fn completed_turn_page(
        &self,
        thread_id: &str,
        after: i64,
    ) -> Result<Option<nexus_workbench::store::TurnEndPage>, String> {
        let store = self.store();
        if store
            .thread(thread_id)
            .map_err(|error| error.to_string())?
            .is_none_or(|record| !self.in_scope(&record.scope))
        {
            return Ok(None);
        }
        store
            .turn_end_page(thread_id, after)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    /// Whether the session logged an event after number `seq`: an indexed read of at most the new events, so the poll
    /// can skip reading and parsing the transcript when nothing happened.
    pub fn has_events_after(&self, thread_id: &str, seq: i64) -> bool {
        // A read that fails counts as news: the full read then shows why.
        self.store()
            .events_after(thread_id, seq)
            .map_or(true, |events| !events.is_empty())
    }

    /// Agent events for the read-only Workbench, read off the UI thread.
    pub fn agent_events(
        &self,
        id: &str,
        after: i64,
    ) -> Result<
        (
            Vec<nexus_workbench::event::StoredEvent>,
            Option<nexus_workbench::event::ThreadSummary>,
        ),
        String,
    > {
        let (events, summaries) = self.agent_tree_events(id, after)?;
        Ok((events, summaries.into_iter().find(|summary| summary.id == id)))
    }

    /// The crew needs every summary from the same scoped snapshot, without reading child transcripts.
    pub fn agent_tree_events(
        &self,
        id: &str,
        after: i64,
    ) -> Result<
        (
            Vec<nexus_workbench::event::StoredEvent>,
            Vec<nexus_workbench::event::ThreadSummary>,
        ),
        String,
    > {
        let events = self.store().events_after(id, after).map_err(|e| e.to_string())?;
        let owner = self
            .store()
            .owner_of(id)?
            .filter(|owner| self.include_local && SessionScope::decode(owner.scope()).is_local());
        let summaries = self
            .threads_in(owner.as_ref().map_or(self.scope.as_str(), |owner| owner.scope()))?
            .into_iter()
            .map(|record| record.summary)
            .collect();
        Ok((events, summaries))
    }

    /// The session's transcript from event `start` to its end. With no `start`, the latest page; with `older`, the
    /// page before `start` too. A fixed start keeps the blocks above the reader in place as new events arrive.
    pub fn transcript(&self, thread_id: &str, start: Option<i64>, older: bool) -> Result<Transcript, String> {
        self.fold_transcript(thread_id, self.events(thread_id, start, older)?)
    }

    pub(crate) fn fold_transcript(
        &self,
        thread_id: &str,
        events: Vec<(i64, i64, WbEvent)>,
    ) -> Result<Transcript, String> {
        let agent = self
            .reader
            .thread(thread_id)
            .map_err(|error| error.to_string())?
            .map(|record| record.summary.agent);
        Ok(Transcript::for_agent(events, agent))
    }

    /// The events of [`CodeReader::transcript`], with their numbers and times.
    pub(crate) fn events(
        &self,
        thread_id: &str,
        start: Option<i64>,
        older: bool,
    ) -> Result<Vec<(i64, i64, WbEvent)>, String> {
        let events = match start {
            None => self.reader.events_page(thread_id, None, Some(EVENTS))?.events,
            Some(start) => {
                let from = if older {
                    let page = self.reader.events_page(thread_id, Some(start), Some(EVENTS))?;
                    page.events.first().map_or(start, |event| event.seq)
                } else {
                    start
                };
                self.reader.events_after(thread_id, from - 1)?
            }
        };
        crate::stream::settle(
            &crate::stream::DraftStore::Local,
            thread_id,
            events.iter().map(|stored| &stored.event),
        );
        Ok(events
            .into_iter()
            .map(|stored| (stored.seq, stored.at, stored.event))
            .collect())
    }
}

/// Newest attention first, with a stable tie-breaker across store refreshes.
pub fn list_order(a: &CodeSession, b: &CodeSession) -> std::cmp::Ordering {
    b.list_activity().cmp(&a.list_activity()).then_with(|| a.id.cmp(&b.id))
}

/// A project's sessions in the sidebar: pinned first, then the one the person last made or wrote to.
/// What the agent does (a finished turn, an approval, an error) never moves a row. The id breaks a tie.
pub fn place_order(a: &CodeSession, b: &CodeSession) -> std::cmp::Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then_with(|| b.acted_at.cmp(&a.acted_at))
        .then_with(|| a.id.cmp(&b.id))
}

/// The projects in the sidebar: pinned first, then the newest added. Activity never moves one. The id
/// breaks a tie, so this computer's, the servers' and the cloud's projects keep one order however they arrive.
pub fn project_order(a: &CodeProject, b: &CodeProject) -> std::cmp::Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then_with(|| b.added_at.cmp(&a.added_at))
        .then_with(|| a.id.cmp(&b.id))
}

/// An archived project, as the sidebar's "Archived" group lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct ArchivedProject {
    pub id: String,
    pub name: String,
}

/// The archived ones of `projects`, by name (then id, so equal names keep one order).
pub fn archived_projects(projects: Vec<nexus_workbench::event::Project>) -> Vec<ArchivedProject> {
    let mut archived: Vec<ArchivedProject> = projects
        .into_iter()
        .filter(|project| project.archived)
        .map(|project| ArchivedProject {
            id: project.id,
            name: project.name,
        })
        .collect();
    archived.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    archived
}

/// Whether a project at `path` is the empty workspace a session with no project runs in (`wb_project_default`): a
/// folder named `nexus` right in a home folder (`/home/<name>`, `/Users/<name>`, `/root` or `C:\Users\<name>`), on this
/// computer, a server or a cloud machine alike. A repository cloned there (it has a remote) stays a project.
pub fn is_empty_workspace(path: &str, remotes: &[String]) -> bool {
    if !remotes.is_empty() {
        return false;
    }
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        ["root", "nexus"] => true,
        ["home" | "Users", _, "nexus"] => true,
        [drive, users, _, "nexus"] => drive.ends_with(':') && users.eq_ignore_ascii_case("users"),
        _ => false,
    }
}

/// `projects` with their sessions out of `threads`, in [`project_order`] with their sessions in [`place_order`];
/// archived ones left out. `machine`: the server they are on (None: this computer).
pub fn group(
    projects: Vec<nexus_workbench::event::Project>,
    threads: impl IntoIterator<Item = nexus_workbench::event::ThreadSummary>,
    machine: Option<&str>,
) -> Vec<CodeProject> {
    group_rows(projects, threads, machine, CodeSession::of)
}

fn group_rows(
    projects: Vec<nexus_workbench::event::Project>,
    threads: impl IntoIterator<Item = nexus_workbench::event::ThreadSummary>,
    machine: Option<&str>,
    mut row: impl FnMut(nexus_workbench::event::ThreadSummary) -> CodeSession,
) -> Vec<CodeProject> {
    let mut sessions: HashMap<String, Vec<CodeSession>> = HashMap::new();
    let mut sides: HashMap<String, Vec<SideChatActivity>> = HashMap::new();
    for thread in threads {
        if thread.archived {
            continue;
        }
        if thread.side_chat {
            if let Some(parent) = thread.source_thread_id.as_deref() {
                sides
                    .entry(parent.to_string())
                    .or_default()
                    .push(SideChatActivity::of(&thread));
            }
            continue;
        }
        let mut session = row(thread);
        session.machine = machine.map(str::to_string);
        sessions.entry(session.project_id.clone()).or_default().push(session);
    }
    for list in sessions.values_mut() {
        for session in list.iter_mut() {
            session.side_chats = sides.remove(&session.id).unwrap_or_default();
        }
        list.sort_by(place_order);
    }
    let mut projects: Vec<CodeProject> = projects
        .into_iter()
        .filter(|project| !project.archived)
        .map(|project| CodeProject {
            empty_workspace: is_empty_workspace(&project.path, &project.remotes),
            sessions: sessions.remove(&project.id).unwrap_or_default(),
            id: project.id,
            name: project.name,
            branch: project.branch,
            pinned: project.pinned,
            remotes: project.remotes,
            machine: machine.map(str::to_string),
            added_at: project.added_at,
        })
        .collect();
    projects.sort_by(project_order);
    projects
}

pub use crate::services::clock::now_ms;

pub use crate::models::code_picker::is_default_entry;

/// The model "Default" runs, by name ("Opus 5.5"), as the Nexus app's chip shows it: what the agent's default entry
/// resolves to, else the agent's first model. A resolved id the agent also lists under its own name keeps that name
/// (agy's "gemini-3.8-flash" is "Gemini 3.8 Flash"); [`model_label`] spells Claude's ids only.
pub fn default_model_name(models: &[nexus_workbench::agent_models::Model]) -> Option<String> {
    let resolved = models
        .iter()
        .find(|model| is_default_entry(model))
        .and_then(|model| model.resolved_id.clone());
    match resolved {
        Some(id) if model_label(&id) == id => Some(
            models
                .iter()
                .find(|model| !is_default_entry(model) && model.id == id)
                .map_or(id, |model| model.name.clone()),
        ),
        Some(id) => Some(model_label(&id)),
        None => models
            .iter()
            .find(|model| !is_default_entry(model))
            .map(|model| model.name.clone()),
    }
}

/// What the transcript shows, and how the log's events make it, at their old path.
pub use nexus_desktop_transcript::read::*;

#[cfg(test)]
mod inbox_queue_tests;
#[cfg(test)]
mod notice_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn the_empty_workspace_is_nexus_right_in_a_home_folder_with_no_remote() {
        use super::is_empty_workspace;
        let none: &[String] = &[];
        assert!(is_empty_workspace("/home/ana/nexus", none));
        assert!(is_empty_workspace("/Users/ana/nexus/", none));
        assert!(is_empty_workspace("/root/nexus", none));
        assert!(is_empty_workspace(r"C:\Users\ana\nexus", none));
        assert!(!is_empty_workspace("/home/ana/code/nexus", none));
        assert!(!is_empty_workspace("/home/ana/nexus-desktop", none));
        assert!(!is_empty_workspace("/srv/ana/nexus", none));
        // A repository cloned at ~/nexus stays a project.
        assert!(!is_empty_workspace(
            "/home/ana/nexus",
            &["git@github.com:org/nexus.git".to_string()]
        ));
    }

    #[test]
    fn setup_updates_keep_one_row_before_the_queued_user_message() {
        let setup = |status: &str, output: &str, exit: Option<i32>| {
            serde_json::from_value(serde_json::json!({"kind":"setup","id":"setup_t","command":"npm ci","status":status,"output":output,"exitCode":exit,"durationMs":4200})).unwrap()
        };
        let user = serde_json::from_value(serde_json::json!({"kind":"user","text":"Fix it"})).unwrap();
        let blocks = super::blocks_at(vec![
            (1, 1, setup("running", "", None)),
            (2, 2, user),
            (3, 3, setup("running", "added packages\n", None)),
            (4, 4, setup("failed", "oops\n", Some(1))),
        ]);
        assert_eq!(blocks.len(), 2);
        let super::Block::Setup(row) = &blocks[0] else {
            panic!("setup stays first")
        };
        assert_eq!(row.output, "added packages\noops\n");
        assert_eq!(row.status, nexus_workbench::event::SetupStatus::Failed);
        assert!(matches!(blocks[1], super::Block::User { .. }));
    }

    /// The user messages and agent texts, in the order the transcript shows them.
    fn reading_order(transcript: &super::Transcript) -> Vec<String> {
        transcript
            .blocks
            .iter()
            .filter_map(|block| match block {
                super::Block::User { text, .. } => Some(format!("user:{text}")),
                super::Block::Text(text) => Some(format!("agent:{text}")),
                _ => None,
            })
            .collect()
    }

    fn event(value: serde_json::Value) -> nexus_workbench::event::WbEvent {
        serde_json::from_value(value).expect("the event fixtures follow the wire contract")
    }

    #[test]
    fn a_message_sent_into_the_turn_shows_where_the_agent_read_it() {
        use nexus_workbench::event::WbEvent;
        let mut events = vec![
            (1, 1, event(json!({"kind":"user","text":"start"}))),
            (2, 2, event(json!({"kind":"turnStart","turnId":"t"}))),
            (3, 3, event(json!({"kind":"text","id":"m","text":"working on it"}))),
            (4, 4, event(json!({"kind":"user","text":"use staging"}))),
            (5, 5, WbEvent::QueueSteer { seq: 4 }),
            (
                6,
                6,
                event(json!({"kind":"text","id":"m","text":"still on the last step"})),
            ),
        ];
        // Not read yet: last, after the work it was sent during.
        assert_eq!(
            reading_order(&super::Transcript::of(events.clone())),
            [
                "user:start",
                "agent:working on it",
                "agent:still on the last step",
                "user:use staging"
            ]
        );
        events.push((7, 7, WbEvent::Read { seq: 4 }));
        events.push((
            8,
            8,
            event(json!({"kind":"text","id":"m","text":"switching to staging"})),
        ));
        // Read: where the agent took it in, before what it did with it.
        assert_eq!(
            reading_order(&super::Transcript::of(events)),
            [
                "user:start",
                "agent:working on it",
                "agent:still on the last step",
                "user:use staging",
                "agent:switching to staging"
            ]
        );
    }

    #[test]
    fn a_queued_message_handed_the_next_turn_shows_after_the_turn_before() {
        use nexus_workbench::event::WbEvent;
        let end =
            json!({"kind":"turnEnd","turnId":"t","status":"completed","durationMs":1,"costUsd":null,"error":null});
        let transcript = super::Transcript::of(vec![
            (1, 1, event(json!({"kind":"user","text":"start"}))),
            (2, 2, event(json!({"kind":"turnStart","turnId":"t"}))),
            (3, 3, event(json!({"kind":"text","id":"m","text":"first answer"}))),
            (4, 4, event(json!({"kind":"user","text":"then the changelog"}))),
            (5, 5, event(json!({"kind":"text","id":"m","text":"first answer, more"}))),
            (6, 6, event(end)),
            (7, 7, event(json!({"kind":"turnStart","turnId":"u"}))),
            (8, 8, WbEvent::Read { seq: 4 }),
            (9, 9, event(json!({"kind":"text","id":"m","text":"changelog done"}))),
        ]);
        assert_eq!(
            reading_order(&transcript),
            [
                "user:start",
                "agent:first answer",
                "agent:first answer, more",
                "user:then the changelog",
                "agent:changelog done"
            ]
        );
    }

    #[test]
    fn image_only_queued_messages_remain_visible_after_the_agent_reads_them() {
        let user: nexus_workbench::event::WbEvent =
            serde_json::from_value(serde_json::json!({"kind":"user","text":"start"})).unwrap();
        let image: nexus_workbench::event::WbEvent = serde_json::from_value(
            serde_json::json!({"kind":"user","text":"","images":[{"mediaType":"image/png","data":"","name":null}]}),
        )
        .unwrap();
        let transcript = super::Transcript::of(vec![
            (1, 1, user),
            (2, 2, image),
            (3, 3, nexus_workbench::event::WbEvent::QueueSteer { seq: 2 }),
            (4, 4, nexus_workbench::event::WbEvent::Read { seq: 2 }),
        ]);
        assert!(
            transcript
                .blocks
                .iter()
                .any(|block| matches!(block, super::Block::User { seq: 2, images: 1, .. }))
        );
        assert_eq!(
            transcript.queue.delivery[&2],
            nexus_workbench::queued_delivery::Delivery::Read { at: 4 }
        );
    }

    #[test]
    fn every_message_the_agent_read_has_its_first_read_time() {
        use nexus_workbench::event::WbEvent;
        let transcript = super::Transcript::of(vec![
            (1, 100, event(json!({"kind":"user","text":"start"}))),
            (2, 200, event(json!({"kind":"turnStart","turnId":"t"}))),
            (3, 300, WbEvent::Read { seq: 1 }),
            (4, 400, event(json!({"kind":"user","text":"also this"}))),
            (5, 500, WbEvent::QueueSteer { seq: 4 }),
            (6, 600, event(json!({"kind":"user","text":"not read yet"}))),
            (7, 700, WbEvent::Read { seq: 4 }),
            (8, 800, WbEvent::Read { seq: 4 }),
        ]);
        // A message sent while nothing ran is read too, not only one sent into a turn; a second Read keeps the first time.
        assert_eq!(transcript.reads, BTreeMap::from([(1, 300), (4, 700)]));
        assert!(!transcript.queue.sending.iter().any(|message| message.seq == 4));
    }

    use super::*;
    use nexus_workbench::event::TurnStatus;
    use serde_json::{Value, json};

    fn ordered_thread(
        id: &str,
        project: &str,
        updated: i64,
        listed: Option<i64>,
    ) -> nexus_workbench::event::ThreadSummary {
        serde_json::from_value(json!({
            "id": id, "projectId": project, "title": id, "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "running", "costUsd": 0.0,
            "nexusSessions": [], "contextTokens": null, "contextWindow": null,
            "createdAt": 1, "updatedAt": updated, "listedAt": listed, "archived": false
        }))
        .unwrap()
    }

    fn ordered_project(id: &str) -> nexus_workbench::event::Project {
        serde_json::from_value(json!({ "id": id, "name": id, "path": ".", "branch": null, "addedAt": 1 })).unwrap()
    }

    #[test]
    fn archived_projects_leave_the_list_and_wait_in_the_archive_by_name() {
        let project = |id: &str, name: &str, archived: bool| -> nexus_workbench::event::Project {
            serde_json::from_value(
                json!({ "id": id, "name": name, "path": ".", "branch": null, "addedAt": 1, "archived": archived }),
            )
            .unwrap()
        };
        let projects = || {
            vec![
                project("p1", "web", true),
                project("p2", "api", false),
                project("p3", "Docs", true),
            ]
        };
        let listed: Vec<String> = group(projects(), [], None).into_iter().map(|p| p.id).collect();
        assert_eq!(listed, ["p2"]);
        assert_eq!(
            archived_projects(projects()),
            [
                ArchivedProject {
                    id: "p3".into(),
                    name: "Docs".into()
                },
                ArchivedProject {
                    id: "p1".into(),
                    name: "web".into()
                },
            ]
        );
    }

    #[test]
    fn a_side_chat_never_lists_but_its_parent_keeps_its_state() {
        use nexus_workbench::event::ThreadStatus;
        let parent = ordered_thread("parent", "p", 10, Some(10));
        let mut side = ordered_thread("side", "p", 20, Some(20));
        side.side_chat = true;
        side.source_thread_id = Some("parent".into());
        side.status = ThreadStatus::Approval;
        let mut archived = ordered_thread("old-side", "p", 5, Some(5));
        archived.side_chat = true;
        archived.archived = true;
        archived.source_thread_id = Some("parent".into());
        let projects = group(vec![ordered_project("p")], [parent, side, archived], None);
        let sessions = &projects[0].sessions;
        assert_eq!(sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["parent"]);
        assert_eq!(sessions[0].side_chats.len(), 1);
        let kept = sessions[0].side_chat_activity("side").expect("the side chat's state");
        assert_eq!(kept.activity.status, ThreadStatus::Approval);
        assert_eq!(kept.activity.updated_at, 20);
        assert!(sessions[0].side_chat_activity("old-side").is_none());
    }

    fn added_project(id: &str, added_at: i64) -> nexus_workbench::event::Project {
        let mut project = ordered_project(id);
        project.added_at = added_at;
        project
    }

    #[test]
    fn agent_work_never_moves_a_session_but_a_sent_message_and_a_pin_do() {
        use nexus_workbench::event::ThreadStatus;
        let mut a = ordered_thread("a", "p", 20, Some(20));
        a.acted_at = Some(20);
        let mut b = ordered_thread("b", "p", 10, Some(10));
        b.acted_at = Some(10);
        let ids = |a: &nexus_workbench::event::ThreadSummary, b: &nexus_workbench::event::ThreadSummary| {
            group(vec![ordered_project("p")], [a.clone(), b.clone()], None)[0]
                .sessions
                .iter()
                .map(|s| s.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&a, &b), ["a", "b"]);
        // b's agent streams, finishes its turn, asks for approval, fails and is interrupted: b stays where it is.
        for status in [
            ThreadStatus::Running,
            ThreadStatus::Idle,
            ThreadStatus::Approval,
            ThreadStatus::Error,
            ThreadStatus::Interrupted,
        ] {
            b.status = status;
            b.updated_at += 100;
            b.listed_at = Some(b.updated_at);
            assert_eq!(ids(&a, &b), ["a", "b"], "{status:?} moved it");
        }
        // The person sends b a message: it goes to the top.
        b.acted_at = Some(30);
        assert_eq!(ids(&a, &b), ["b", "a"]);
        // A pin still comes first.
        a.pinned = true;
        assert_eq!(ids(&a, &b), ["a", "b"]);
    }

    #[test]
    fn project_order_ignores_activity_and_keeps_pinned_projects_first() {
        // p has the newer work and the newer message; q was added later.
        let mut a = ordered_thread("a", "p", 999, Some(999));
        a.acted_at = Some(999);
        let b = ordered_thread("b", "q", 5, Some(5));
        let projects = || vec![added_project("p", 1), added_project("q", 2)];
        let ids = |p| {
            group(p, [a.clone(), b.clone()], None)
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(projects()), ["q", "p"]);
        let mut pinned = projects();
        pinned[0].pinned = true;
        assert_eq!(ids(pinned), ["p", "q"]);
    }

    #[test]
    fn an_open_settled_session_stays_settled_and_an_open_snoozed_one_comes_back() {
        let mut session = CodeSession::of(ordered_thread("a", "p", 10, None));
        assert_eq!(session.shown_aside(100, true), None, "an active session");
        session.settled = true;
        assert_eq!(session.shown_aside(100, false), Some(Aside::Settled));
        assert_eq!(
            session.shown_aside(100, true),
            Some(Aside::Settled),
            "open, still settled"
        );
        session.snoozed_until = Some(200);
        assert_eq!(session.shown_aside(100, false), Some(Aside::Snoozed));
        assert_eq!(
            session.shown_aside(100, true),
            None,
            "open, a snoozed one is in its project"
        );
    }

    #[test]
    fn older_hosts_fall_back_to_creation_and_equal_times_have_stable_ids() {
        // No actedAt on the wire: the session was made at 1, whatever its agent did since.
        let a = CodeSession::of(ordered_thread("a", "p", 10, None));
        let b = CodeSession::of(ordered_thread("b", "p", 20, None));
        assert_eq!((a.acted_at, b.acted_at), (1, 1));
        assert_eq!(place_order(&a, &b), std::cmp::Ordering::Less);
        // Recents and the archive still list the latest attention first.
        assert_eq!(a.list_activity(), 10);
        assert_eq!(list_order(&a, &b), std::cmp::Ordering::Greater);
        let mut tied = b.clone();
        tied.activity.listed_at = Some(10);
        assert_eq!(list_order(&a, &tied), std::cmp::Ordering::Less);
        let q = group(vec![ordered_project("q"), ordered_project("p")], [], None);
        assert_eq!(q.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p", "q"]);
    }

    #[test]
    fn a_folder_session_shows_the_latest_pull_request_its_agent_opened() {
        let mut thread = ordered_thread("a", "p", 10, None);
        assert!(thread.worktree.is_none());
        assert_eq!(CodeSession::of(thread.clone()).pull_request, None);
        thread.pull_requests = vec![
            "https://github.com/o/r/pull/1".into(),
            "https://github.com/o/r/pull/2".into(),
        ];
        assert_eq!(
            CodeSession::of(thread).pull_request.as_deref(),
            Some("https://github.com/o/r/pull/2")
        );
    }

    #[test]
    fn a_transcript_keeps_preview_signals_and_main_event_positions_from_one_snapshot() {
        let read = Transcript::of(vec![
            (
                1,
                0,
                WbEvent::User {
                    text: "Start the server".into(),
                    images: Vec::new(),
                    from: None,
                    inbox_ids: vec![],
                },
            ),
            (2, 0, WbEvent::TurnStart { turn_id: "t".into() }),
            (
                3,
                0,
                WbEvent::Tool {
                    id: "server".into(),
                    name: "Bash".into(),
                    input: json!({"command": "npm run dev"}),
                    parent: None,
                },
            ),
            (
                4,
                0,
                WbEvent::ToolResult {
                    id: "server".into(),
                    output: "Local: http://localhost:5173".into(),
                    images: Vec::new(),
                    is_error: false,
                    truncated: false,
                    parent: None,
                },
            ),
            (
                5,
                0,
                WbEvent::TurnEnd {
                    turn_id: "t".into(),
                    status: TurnStatus::Interrupted,
                    cost_usd: None,
                    duration_ms: 1,
                    error: None,
                    cursor: None,
                },
            ),
        ]);
        assert_eq!(
            read.signals,
            [
                Signal::Turn(2),
                Signal::Server {
                    seq: 4,
                    url: "http://localhost:5173/".into()
                },
            ]
        );
        assert_eq!(read.starts, [1, 3, 5]);
        assert_eq!(read.blocks.len(), read.starts.len());
        assert!(read.interrupted);
    }

    #[test]
    fn a_jump_lands_on_the_block_that_holds_its_event() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let text = |text: &str| WbEvent::Text {
            id: "m".into(),
            text: text.into(),
            parent: None,
        };
        let end = || -> WbEvent {
            serde_json::from_value(json!({
                "kind": "turnEnd", "turnId": "t", "status": "completed", "costUsd": null, "durationMs": 1, "error": null
            }))
            .unwrap()
        };
        let events = vec![
            (3, 0, user("deploy the gateway")),
            (4, 0, WbEvent::TurnStart { turn_id: "t".into() }),
            (5, 0, text("Deploying.")),
            (6, 0, text("Deployed.")),
            (7, 0, end()),
        ];
        let (blocks, starts) = blocks_and_starts(events);
        assert_eq!(blocks.len(), starts.len());
        assert_eq!(starts, [3, 5, 7]);
        // The message, an answer's first text, and its later text merged into the same block.
        assert_eq!(locate(&starts, 3), Some(0));
        assert_eq!(locate(&starts, 5), Some(1));
        assert_eq!(locate(&starts, 6), Some(1));
        // An event that draws nothing lands on the block before it; none before the first.
        assert_eq!(locate(&starts, 4), Some(0));
        assert_eq!(locate(&starts, 2), None);
    }

    #[test]
    fn empty_turn_after_an_answer_draws_no_second_footer() {
        let end = |status, cost: f64, duration_ms| WbEvent::TurnEnd {
            turn_id: "t".into(),
            status,
            cost_usd: Some(cost),
            duration_ms,
            error: None,
            cursor: None,
        };
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        // Each footer's cost.
        let footers = |events: Vec<WbEvent>| {
            let read = Transcript::of(
                events
                    .into_iter()
                    .enumerate()
                    .map(|(i, event)| (i as i64 + 1, 0, event))
                    .collect(),
            );
            read.blocks
                .iter()
                .filter_map(|block| match block {
                    Block::Turn { cost_usd, .. } => Some(cost_usd.unwrap_or(0.)),
                    _ => None,
                })
                .collect::<Vec<f64>>()
        };
        let answer = || WbEvent::Text {
            id: "m".into(),
            text: "Here's the plan.".into(),
            parent: None,
        };
        // The answer, then the empty result Claude Code sends for a sub-agent's late notice: one footer. When the
        // notice carries the sub-agent's late cost, the answer's footer takes it.
        let answer_then = |late: f64| {
            footers(vec![
                start(),
                answer(),
                end(TurnStatus::Completed, 3.5, 11_351),
                start(),
                end(TurnStatus::Completed, late, 0),
            ])
        };
        assert_eq!(answer_then(0.), vec![3.5]);
        assert_eq!(answer_then(0.25), vec![3.75]);
        // An empty turn with no footer before it keeps its own when it cost something; one that did not complete
        // always does: the footer says so.
        assert_eq!(footers(vec![start(), end(TurnStatus::Completed, 0.2, 900)]), vec![0.2]);
        assert_eq!(footers(vec![start(), end(TurnStatus::Interrupted, 0., 0)]), vec![0.]);
        // A person's message that drew no answer and cost nothing keeps its footer.
        let ask = WbEvent::User {
            text: "go".into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        assert_eq!(footers(vec![ask, start(), end(TurnStatus::Completed, 0., 0)]), vec![0.]);
    }

    #[test]
    fn a_transcript_knows_an_interrupt_since_the_message_and_what_still_runs() {
        let end = |status| WbEvent::TurnEnd {
            turn_id: "t".into(),
            status,
            cost_usd: None,
            duration_ms: 1,
            error: None,
            cursor: None,
        };
        let user = || WbEvent::User {
            text: "go".into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let task = WbEvent::Task {
            task_id: "a1".into(),
            tool_use_id: None,
            task_type: Some("local_agent".into()),
            agent_type: Some("Explore".into()),
            status: nexus_workbench::event::TaskStatus::Running,
            description: "Look around".into(),
            tool_count: None,
            total_tokens: None,
            duration_ms: None,
            detail: None,
        };
        let read = |events: Vec<WbEvent>| {
            Transcript::of(
                events
                    .into_iter()
                    .enumerate()
                    .map(|(i, event)| (i as i64 + 1, 0, event))
                    .collect(),
            )
        };
        let stopped = read(vec![
            user(),
            WbEvent::TurnStart { turn_id: "t".into() },
            task.clone(),
            end(TurnStatus::Interrupted),
        ]);
        assert!(stopped.interrupted);
        assert_eq!((stopped.crew.agents_running, stopped.crew.shells_running), (1, 0));
        let moved_on = read(vec![user(), end(TurnStatus::Interrupted), user()]);
        assert!(!moved_on.interrupted);
        assert!(!read(vec![user(), end(TurnStatus::Completed)]).interrupted);
    }

    #[test]
    fn the_plan_shows_while_open_or_finished_this_turn() {
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let end = || -> WbEvent {
            serde_json::from_value(json!({
                "kind": "turnEnd", "turnId": "t", "status": "completed", "costUsd": null, "durationMs": 1, "error": null
            }))
            .unwrap()
        };
        let todo = |statuses: &[&str]| WbEvent::Tool {
            id: "w".into(),
            name: "TodoWrite".into(),
            input: json!({ "todos": statuses.iter().enumerate().map(|(ix, status)| json!({
                "content": format!("step {ix}"), "status": status, "activeForm": format!("doing {ix}")
            })).collect::<Vec<_>>() }),
            parent: None,
        };
        let plan = |events: Vec<WbEvent>| {
            blocks(events.into_iter().enumerate().map(|(ix, event)| (ix as i64, event)))
                .into_iter()
                .find_map(|block| match block {
                    Block::Plan(todos) => Some(todos),
                    _ => None,
                })
        };
        let open = plan(vec![start(), todo(&["completed", "in_progress", "pending"])]).unwrap();
        assert_eq!(open.len(), 3);
        assert_eq!(open[1].status, TodoStatus::InProgress);
        assert_eq!(open[1].active_form.as_deref(), Some("doing 1"));
        // Finished in the running turn: still shown; once that turn ends, hidden.
        assert!(plan(vec![start(), todo(&["completed"])]).is_some());
        assert!(plan(vec![start(), todo(&["completed"]), end()]).is_none());
        assert!(plan(vec![start(), todo(&["completed"]), end(), start()]).is_none());
        // Unfinished, it stays through later turns.
        assert!(plan(vec![start(), todo(&["pending"]), end(), start()]).is_some());
        assert!(plan(vec![start()]).is_none());
    }

    #[test]
    fn a_tools_images_stay_on_its_row_whether_it_failed_or_not() {
        const PIXEL: &str =
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let call = |id: &str| WbEvent::Tool {
            id: id.into(),
            name: "mcp__playwright__browser_take_screenshot".into(),
            input: json!({}),
            parent: None,
        };
        let result = |id: &str, is_error: bool| WbEvent::ToolResult {
            id: id.into(),
            output: "shot".into(),
            images: vec![nexus_workbench::event::Image {
                media_type: "image/png".into(),
                data: PIXEL.into(),
                name: None,
            }],
            is_error,
            truncated: false,
            parent: None,
        };
        let shown = blocks(vec![
            (1, call("a")),
            (2, result("a", false)),
            (3, call("b")),
            (4, result("b", true)),
        ]);
        let images: Vec<_> = shown
            .iter()
            .map(|block| match block {
                Block::Tool { images, error, .. } => (images.len(), error.is_some()),
                _ => panic!("only tool rows"),
            })
            .collect();
        assert_eq!(images, [(1, false), (1, true)]);
        // The call keeps its id, input and result for its opened row.
        let Block::Tool { call, .. } = &shown[1] else {
            panic!("a tool row")
        };
        assert_eq!(call.id, "b");
        assert_eq!(
            call.output.as_ref().map(|output| (output.text.as_str(), output.error)),
            Some(("shot", true))
        );
    }

    #[test]
    fn a_thought_says_how_long_it_took_and_a_running_turn_what_it_cost() {
        let start = WbEvent::TurnStart { turn_id: "t".into() };
        let thought = WbEvent::Thinking {
            id: "h".into(),
            text: "Look in src first.".into(),
            parent: None,
        };
        let usage: WbEvent = serde_json::from_value(json!({
            "kind": "usage", "model": "m", "inputTokens": 10, "outputTokens": 5, "cacheReadTokens": 0,
            "cacheWriteTokens": 0, "costUsd": 0.84
        }))
        .unwrap();
        let end: WbEvent = serde_json::from_value(json!({
            "kind": "turnEnd", "turnId": "t", "status": "completed", "costUsd": null, "durationMs": 1, "error": null
        }))
        .unwrap();
        let mut events = vec![(1, 1_000, start), (2, 15_200, thought), (3, 15_300, usage)];
        let running = Transcript::of(events.clone());
        assert_eq!(
            running.blocks[0],
            Block::Thinking("Look in src first.".into(), Some(14_200))
        );
        assert_eq!(running.turn_cost, Some(0.84));
        events.push((4, 16_000, end));
        let ended = Transcript::of(events);
        assert_eq!(ended.turn_cost, None);
    }

    #[test]
    fn ages_read_short() {
        let now = 10_000_000_000;
        assert_eq!(age(now, now), "now");
        assert_eq!(age(now - 5 * 60_000, now), "5m");
        assert_eq!(age(now - 3 * 3_600_000, now), "3h");
        assert_eq!(age(now - 2 * 86_400_000, now), "2d");
        // Older than a week: the local date, whose day depends on the time zone.
        assert!(age(now - 30 * 86_400_000, now).contains(char::is_alphabetic));
    }

    fn tool(id: &str, name: &str) -> WbEvent {
        WbEvent::Tool {
            id: id.into(),
            name: name.into(),
            input: json!({}),
            parent: None,
        }
    }

    fn result(id: &str, output: &str, is_error: bool) -> WbEvent {
        WbEvent::ToolResult {
            id: id.into(),
            output: output.into(),
            images: Vec::new(),
            is_error,
            truncated: false,
            parent: None,
        }
    }

    fn answer(text: &str) -> WbEvent {
        WbEvent::Text {
            id: "a".into(),
            text: text.into(),
            parent: None,
        }
    }

    fn wrote(id: &str, title: &str) -> String {
        json!({ "page": { "id": id, "title": title }, "version": { "version": 1 } }).to_string()
    }

    fn card(page_id: &str, title: Option<&str>, turn: i64, seq: i64, written: bool) -> Block {
        Block::Page {
            page_id: page_id.into(),
            title: title.map(str::to_string),
            turn,
            seq,
            written,
        }
    }

    fn cards(blocks: &[Block]) -> Vec<Block> {
        blocks
            .iter()
            .filter(|block| matches!(block, Block::Page { .. }))
            .cloned()
            .collect()
    }

    #[test]
    fn inserted_and_deduplicated_page_cards_keep_later_event_starts_aligned() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let events = vec![
            (1, 0, user("Make a page")),
            (2, 0, WbEvent::TurnStart { turn_id: "t".into() }),
            (3, 0, answer("[Draft](https://gw.example.com/app/acme/pages/pag_1)")),
            (4, 0, tool("p", "mcp__nexus__createPage")),
            (5, 0, result("p", &wrote("pag_1", "Published"), false)),
            (
                6,
                0,
                WbEvent::TurnEnd {
                    turn_id: "t".into(),
                    status: TurnStatus::Completed,
                    cost_usd: None,
                    duration_ms: 1,
                    error: None,
                    cursor: None,
                },
            ),
            (7, 0, user("Next task")),
        ];
        let (blocks, starts) = blocks_and_starts(events);
        assert_eq!(blocks.len(), starts.len());
        assert_eq!(starts, [1, 3, 3, 4, 6, 7]);
        assert_eq!(cards(&blocks), [card("pag_1", Some("Published"), 2, 5, true)]);
        assert!(matches!(
            blocks[locate(&starts, 6).unwrap()],
            Block::Turn { seq: 6, .. }
        ));
        assert!(matches!(
            blocks[locate(&starts, 7).unwrap()],
            Block::User { seq: 7, .. }
        ));
    }

    #[test]
    fn a_page_a_call_wrote_shows_as_a_card_after_it() {
        let start = WbEvent::TurnStart { turn_id: "t".into() };
        let blocks = blocks(vec![
            (1, start),
            (2, tool("c", "mcp__nexus__createPage")),
            (3, result("c", &wrote("pag_1", "Q3 spend"), false)),
            (4, tool("b", "Bash")),
            (
                5,
                result(
                    "b",
                    "Published.\nView it: https://gw.example.com/app/acme/pages/pag_2\n",
                    false,
                ),
            ),
            // A failed call and another tool's answer write nothing.
            (6, tool("x", "mcp__nexus__createPage")),
            (7, result("x", &wrote("pag_3", "x"), true)),
            (8, tool("y", "mcp__nexus__listTeams")),
            (9, result("y", &wrote("pag_4", "x"), false)),
        ]);
        assert!(matches!(&blocks[0], Block::Tool { name, .. } if name == "mcp__nexus__createPage"));
        assert_eq!(blocks[1], card("pag_1", Some("Q3 spend"), 1, 3, true));
        assert_eq!(blocks[3], card("pag_2", None, 1, 5, true));
        assert_eq!(cards(&blocks).len(), 2);
    }

    #[test]
    fn a_later_version_in_the_turn_updates_the_first_card() {
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let end = || -> WbEvent {
            serde_json::from_value(json!({
                "kind": "turnEnd", "turnId": "t", "status": "completed", "costUsd": null, "durationMs": 1, "error": null
            }))
            .unwrap()
        };
        let blocks = blocks(vec![
            (1, start()),
            (2, tool("a", "mcp__nexus__createPage")),
            (3, result("a", &wrote("pag_1", "Draft"), false)),
            (4, tool("b", "mcp__nexus__writePageVersion")),
            (5, result("b", &wrote("pag_1", "Final"), false)),
            (6, end()),
            // The next turn shows its own card.
            (7, start()),
            (8, tool("c", "mcp__nexus__writePageVersion")),
            (9, result("c", &wrote("pag_1", "Final, v3"), false)),
        ]);
        assert_eq!(
            cards(&blocks),
            vec![
                card("pag_1", Some("Final"), 1, 5, true),
                card("pag_1", Some("Final, v3"), 7, 9, true)
            ]
        );
        assert_eq!(blocks[1], card("pag_1", Some("Final"), 1, 5, true));
    }

    /// A compaction, automatic or `/compact`, shows as a divider where it happened, as any notice does. An
    /// empty notice shows nothing.
    #[test]
    fn a_notice_shows_at_its_place_in_the_conversation() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let end = || WbEvent::TurnEnd {
            turn_id: "t".into(),
            status: TurnStatus::Completed,
            cost_usd: None,
            duration_ms: 1,
            error: None,
            cursor: None,
        };
        let notice = |text: &str| WbEvent::notice(text);
        let compacted = "Claude Code compacted the conversation to fit its context window.";
        let bypass = format!(
            "{}native_execution_unintercepted): The provider bypassed shared terminal routing; the cause is unknown.",
            nexus_workbench::terminal::BYPASS_NOTICE
        );
        let blocks = blocks(vec![
            (1, user("Refactor the parser")),
            (2, start()),
            (3, answer("Done.")),
            (4, end()),
            (5, notice(compacted)),
            (6, notice("  ")),
            // The first bypass of a code shows; its repeats do not.
            (7, notice(&bypass)),
            (8, notice(&bypass)),
            (9, user("Now add tests")),
            (10, start()),
        ]);
        let at = |found: &dyn Fn(&Block) -> bool| blocks.iter().position(found);
        let answered = at(&|block| matches!(block, Block::Text(text) if text == "Done.")).expect("the answer");
        let divider = at(&|block| block == &Block::Notice(compacted.into())).expect("the notice");
        let next = at(&|block| matches!(block, Block::User { text, .. } if text == "Now add tests"))
            .expect("the next message");
        assert!(answered < divider && divider < next, "{blocks:#?}");
        assert_eq!(
            blocks.iter().filter(|block| matches!(block, Block::Notice(_))).count(),
            2,
            "the compaction and one bypass: {blocks:#?}"
        );
    }

    /// A mode change shows as one divider in the words the composer's picker used, not the shared `text`.
    #[test]
    fn a_mode_change_reads_as_the_picker_named_it() {
        use nexus_workbench::event::PermissionMode;
        let changed = |agent, mode| WbEvent::ModeChanged {
            agent,
            mode,
            text: nexus_workbench::connection_view::mode_notice(mode),
        };
        let blocks = blocks(vec![
            (1, changed(SessionAgent::Claude, PermissionMode::Default)),
            (2, changed(SessionAgent::Claude, PermissionMode::BypassPermissions)),
            (3, changed(SessionAgent::Codex, PermissionMode::Auto)),
        ]);
        assert_eq!(
            blocks,
            vec![
                Block::Notice("Mode: Manual".into()),
                Block::Notice("Mode: Bypass permissions".into()),
                Block::Notice("Mode: Approve for me".into()),
            ]
        );
    }

    /// An agent that exits ends its turn as failed, with no words, then says why (`Workbench::finish`): the reason and
    /// what the agent printed show after the failed turn.
    #[test]
    fn failed_agent_shows_its_reason_and_what_it_printed() {
        let reason = "Antigravity could not start (exit 1).";
        let printed = "bwrap: Can't chdir to /home/ada/src/app: No such file or directory";
        let blocks = blocks(vec![
            (
                1,
                WbEvent::User {
                    text: "Fix the build".into(),
                    images: Vec::new(),
                    from: None,
                    inbox_ids: vec![],
                },
            ),
            (2, WbEvent::TurnStart { turn_id: "t".into() }),
            (
                3,
                WbEvent::TurnEnd {
                    turn_id: "t".into(),
                    status: TurnStatus::Error,
                    cost_usd: None,
                    duration_ms: 0,
                    error: None,
                    cursor: None,
                },
            ),
            (
                4,
                WbEvent::Error {
                    text: reason.into(),
                    detail: Some(printed.into()),
                    code: None,
                },
            ),
        ]);
        let failed = blocks
            .iter()
            .position(|block| {
                matches!(
                    block,
                    Block::Turn {
                        status: TurnStatus::Error,
                        ..
                    }
                )
            })
            .expect("the failed turn");
        let error = blocks
            .iter()
            .position(|block| block == &Block::Error(reason.into(), Some(printed.into())))
            .expect("the reason, with what the agent printed");
        assert!(failed < error, "{blocks:#?}");
    }

    /// An error with no detail (a refused sign-in, say) shows its text alone. A blank detail counts as none.
    #[test]
    fn error_without_detail_shows_its_text() {
        let error = |detail: Option<&str>| WbEvent::Error {
            text: "Antigravity is not signed in. Run `agy` to sign in.".into(),
            detail: detail.map(Into::into),
            code: None,
        };
        for detail in [None, Some(" \n ")] {
            assert_eq!(
                blocks(vec![(1, error(detail))]),
                vec![Block::Error(
                    "Antigravity is not signed in. Run `agy` to sign in.".into(),
                    None
                )]
            );
        }
    }

    /// A launch that fails ends its turn with the reason, then records the same reason with what the agent printed
    /// (`Workbench::start`'s `fail`): it shows once, with the detail. The same words show again in a later turn, or
    /// after a message of the person's: only notices may come between a turn's error and the event that joins it.
    #[test]
    fn turn_error_and_error_event_with_the_same_words_show_once() {
        let reason = "Codex could not start: the folder is gone.";
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let end = || WbEvent::TurnEnd {
            turn_id: "t".into(),
            status: TurnStatus::Error,
            cost_usd: None,
            duration_ms: 0,
            error: Some(reason.into()),
            cursor: None,
        };
        let error = || WbEvent::Error {
            text: reason.into(),
            detail: Some("exit 1".into()),
            code: None,
        };
        let blocks = blocks(vec![
            (1, start()),
            (2, end()),
            (
                3,
                WbEvent::notice("The agent could not start, so it did not read your last message."),
            ),
            (4, error()),
            (5, start()),
            (6, error()),
            (7, end()),
            (
                8,
                WbEvent::User {
                    text: "Try again".into(),
                    images: Vec::new(),
                    from: None,
                    inbox_ids: vec![],
                },
            ),
            (9, error()),
            (10, start()),
            (11, end()),
            (
                12,
                nexus_workbench::event::NoticeKind::Omitted.notice(crate::machines::OMITTED),
            ),
            (13, error()),
        ]);
        let errors: Vec<&Block> = blocks
            .iter()
            .filter(|block| matches!(block, Block::Error(..)))
            .collect();
        let shown = Block::Error(reason.into(), Some("exit 1".into()));
        let alone = Block::Error(reason.into(), None);
        assert_eq!(
            errors,
            vec![&shown, &shown, &alone, &shown, &alone, &shown],
            "{blocks:#?}"
        );
        assert_eq!(blocks[blocks.len() - 2..], [Block::Omitted, shown]);
    }

    #[test]
    fn an_answer_shows_a_card_for_each_page_it_links_to() {
        let start = WbEvent::TurnStart { turn_id: "t".into() };
        let blocks = blocks(vec![
            (1, start),
            (2, tool("a", "mcp__nexus__createPage")),
            (3, result("a", &wrote("pag_1", "Q3 spend"), false)),
            (
                4,
                answer("Done: [the chart](https://gw.example.com/app/acme/pages/pag_1)."),
            ),
            (
                5,
                answer("Also https://gw.example.com/app/acme/pages/pag_2 and https://example.com/"),
            ),
        ]);
        // Consecutive text still reads as one answer; the page the call wrote keeps its one card and its title.
        assert!(matches!(&blocks[2], Block::Text(text) if text.contains("Also")));
        assert_eq!(blocks[3], card("pag_2", None, 0, 0, false));
        assert_eq!(
            cards(&blocks),
            vec![
                card("pag_1", Some("Q3 spend"), 1, 3, true),
                card("pag_2", None, 0, 0, false)
            ]
        );
    }

    #[test]
    fn messages_sent_during_a_turn_wait_in_the_dock() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let end: WbEvent = serde_json::from_value(json!({
            "kind": "turnEnd", "turnId": "t", "status": "completed", "costUsd": null, "durationMs": 1, "error": null
        }))
        .unwrap();
        let events = vec![
            (1, user("first")),
            (2, start()),
            (3, user("second")),
            (4, user("third")),
            (5, user("fourth")),
            (6, WbEvent::QueueCancel { seq: 4 }),
            (
                7,
                WbEvent::QueueEdit {
                    seq: 5,
                    text: "fourth, rewritten".into(),
                },
            ),
            (8, end),
            (9, start()),
        ];
        assert_eq!(
            blocks(events),
            // "second" took the next turn: it shows after the turn it waited for, not in the middle of it.
            vec![
                said(1, "first"),
                Block::Turn {
                    seq: 8,
                    at: 0,
                    status: TurnStatus::Completed,
                    duration_ms: 1,
                    cost_usd: None,
                    tokens: 0,
                    model: None,
                    agent: None,
                    reverted: false,
                },
                said(3, "second"),
                Block::Queued {
                    seq: 5,
                    text: "fourth, rewritten".into()
                },
            ]
        );
    }

    fn said(seq: i64, text: &str) -> Block {
        Block::User {
            seq,
            at: 0,
            text: text.into(),
            from: None,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        }
    }

    #[test]
    fn image_only_user_events_keep_their_source_images() {
        let image = nexus_workbench::event::Image {
            media_type: "image/png".into(),
            data: "aGVsbG8=".into(),
            name: Some("shot.png".into()),
        };
        let blocks = blocks(vec![(
            1,
            WbEvent::User {
                text: String::new(),
                from: None,
                images: vec![image.clone()],
                inbox_ids: vec![],
            },
        )]);
        assert!(
            matches!(&blocks[..], [Block::User { text, images: 1, image_data, .. }] if text.is_empty() && image_data == &vec![image])
        );
    }

    #[test]
    fn a_linked_sessions_message_keeps_its_sender() {
        let from = nexus_workbench::event::Sender::Session {
            thread_id: "t_child".into(),
            title: "Builder".into(),
        };
        let blocks = blocks([(
            3,
            WbEvent::User {
                text: "The work is ready.".into(),
                images: Vec::new(),
                from: Some(from.clone()),
                inbox_ids: vec![],
            },
        )]);
        assert!(matches!(&blocks[..], [Block::User { from: Some(sender), .. }] if *sender == from));
    }

    #[test]
    fn a_rewind_marks_the_messages_it_took_back() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let events = vec![
            (1, user("first")),
            (2, user("second")),
            (3, user("third")),
            (
                4,
                WbEvent::Rewind {
                    before: 2,
                    cursor: None,
                    files: None,
                },
            ),
            (5, user("again")),
        ];
        let rewound: Vec<(i64, bool)> = blocks(events)
            .into_iter()
            .filter_map(|block| match block {
                Block::User { seq, rewound, .. } => Some((seq, rewound)),
                _ => None,
            })
            .collect();
        assert_eq!(rewound, vec![(1, false), (2, true), (3, true), (5, false)]);
    }

    #[test]
    fn turns_end_with_their_line_and_a_revert_marks_the_ones_it_undid() {
        let user = |text: &str| WbEvent::User {
            text: text.into(),
            images: Vec::new(),
            from: None,
            inbox_ids: vec![],
        };
        let start = || WbEvent::TurnStart { turn_id: "t".into() };
        let usage = |model: &str, cost: f64, parent: Option<&str>| WbEvent::Usage {
            model: model.into(),
            input_tokens: 30_000,
            output_tokens: 11_000,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cache_writes: None,
            cost_usd: cost,
            parent: parent.map(str::to_string),
        };
        let end = |status: &str| -> WbEvent {
            serde_json::from_value(json!({
                "kind": "turnEnd", "turnId": "t", "status": status, "costUsd": null, "durationMs": 2400, "error": null
            }))
            .unwrap()
        };
        let events = vec![
            (1, 1_000, user("first")),
            (2, 1_001, start()),
            (3, 1_002, usage("anthropic/claude-opus-5-5", 0.18, None)),
            (4, 1_003, usage("claude-haiku-5-5", 0.0, Some("task"))),
            (5, 1_004, end("completed")),
            (6, 2_000, user("second")),
            (7, 2_001, start()),
            (8, 2_002, end("interrupted")),
            (9, 3_000, WbEvent::Revert { turn: 5, files: 2 }),
        ];
        let blocks = blocks_at(events);
        type TurnFacts = (i64, TurnStatus, u64, Option<f64>, u64, Option<String>, bool);
        let turns: Vec<TurnFacts> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Turn {
                    seq,
                    at: _,
                    status,
                    duration_ms,
                    cost_usd,
                    tokens,
                    model,
                    reverted,
                    ..
                } => Some((
                    *seq,
                    *status,
                    *duration_ms,
                    *cost_usd,
                    *tokens,
                    model.clone(),
                    *reverted,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            turns,
            vec![
                (
                    5,
                    TurnStatus::Completed,
                    2400,
                    Some(0.18),
                    82_000,
                    Some("anthropic/claude-opus-5-5".into()),
                    false
                ),
                (8, TurnStatus::Interrupted, 2400, None, 0, None, true),
            ]
        );
        // An answer's time is when its turn ended.
        let ended: Vec<i64> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Turn { at, .. } => Some(*at),
                _ => None,
            })
            .collect();
        assert_eq!(ended, vec![1_004, 2_002]);
        assert!(matches!(
            blocks[0],
            Block::User {
                at: 1_000,
                rewound: false,
                ..
            }
        ));
        assert!(matches!(
            blocks[2],
            Block::User {
                at: 2_000,
                rewound: true,
                ..
            }
        ));
    }

    #[test]
    fn a_plan_moved_to_a_new_session_says_so() {
        let ask = WbEvent::Approval {
            request_id: "r".into(),
            tool_use_id: None,
            tool: "ExitPlanMode".into(),
            input: json!({ "plan": "# Plan" }),
            description: None,
            suggestions: Vec::new(),
            parent: None,
            feature: None,
        };
        let moved = |message: Option<&str>| {
            let resolved = WbEvent::ApprovalResolved {
                request_id: "r".into(),
                decision: Decision::Deny,
                message: message.map(str::to_string),
            };
            blocks(vec![(1, ask.clone()), (2, resolved)])
                .into_iter()
                .find_map(|block| match block {
                    Block::Approval { moved, .. } => Some(moved),
                    _ => None,
                })
        };
        assert_eq!(moved(Some(MOVED_ON)), Some(true));
        assert_eq!(moved(Some("not like this")), Some(false));
        assert_eq!(moved(None), Some(false));
    }

    #[test]
    fn message_times_read_as_the_nexus_app_shows_them() {
        let now = 10_000_000_000;
        assert_eq!(message_time(now - 20_000, now), "Just now");
        assert_eq!(message_time(now - 60_000, now), "1 minute ago");
        assert_eq!(message_time(now - 5 * 60_000, now), "5 minutes ago");
        assert_eq!(message_time(now - 3 * 3_600_000, now), "3 hours ago");
        assert_eq!(message_time(now - 86_400_000, now), "1 day ago");
        assert_eq!(message_time(now - 40 * 86_400_000, now), "1 month ago");
        assert_eq!(message_time(now + 5_000, now), "Just now");
        assert!(message_time_exact(now).contains(" at "));
    }

    fn folded_approval_summary(agent: SessionAgent, event: WbEvent) -> String {
        blocks(vec![
            (1, event),
            (
                2,
                WbEvent::AgentSwitched {
                    from: agent,
                    to: SessionAgent::Claude,
                    text: String::new(),
                    left: None,
                },
            ),
        ])
        .into_iter()
        .find_map(|block| match block {
            Block::Approval { summary, .. } => Some(summary),
            _ => None,
        })
        .expect("folded approval")
    }

    fn approval(tool: &str, input: Value) -> WbEvent {
        WbEvent::Approval {
            request_id: "fixture".into(),
            tool_use_id: None,
            tool: tool.into(),
            input,
            description: Some("Review this request".into()),
            suggestions: Vec::new(),
            parent: None,
            feature: None,
        }
    }

    #[test]
    fn approval_summaries_keep_edit_paths_and_leave_questions_to_their_prompt() {
        for (agent, tool, arguments, expected) in [
            (
                SessionAgent::Claude,
                "Edit",
                json!({"file_path":"src/fixture.rs","old_string":"old","new_string":"new"}),
                "src/fixture.rs",
            ),
            (
                SessionAgent::Claude,
                "Write",
                json!({"file_path":"src/fixture.rs","content":"updated"}),
                "src/fixture.rs",
            ),
            (
                SessionAgent::Claude,
                "Read",
                json!({"file_path":"src/fixture.rs","offset":20}),
                "src/fixture.rs",
            ),
            (
                SessionAgent::Claude,
                "Bash",
                json!({"command":"make check","run_in_background":true}),
                "make check",
            ),
            (
                SessionAgent::Codex,
                "Edit",
                json!({"path":"src/fixture.rs","diff":"updated"}),
                "src/fixture.rs",
            ),
        ] {
            assert_eq!(
                folded_approval_summary(agent, approval(tool, arguments)),
                expected,
                "{agent:?} {tool}"
            );
        }
        let question = approval(
            "AskUserQuestion",
            json!({"questions":[{"question":"Choose an option"}]}),
        );
        assert_eq!(folded_approval_summary(SessionAgent::Claude, question), "");
    }

    #[test]
    fn approval_summaries_keep_the_recorded_codex_command_compact() {
        use nexus_workbench::driver::{Out, Start};
        use nexus_workbench::event::PermissionMode;
        let fixture = include_str!("../../nexus-workbench/tests/fixtures/codex-0.164.0-nested-spawn.jsonl")
            .lines()
            .find(|line| line.contains(r#""method":"item/commandExecution/requestApproval""#))
            .expect("recorded approval");
        let request: Value = serde_json::from_str(fixture).expect("recorded request");
        let mut protocol = nexus_workbench::driver::protocol(
            SessionAgent::Codex,
            &Start {
                on_subscription: true,
                mode: PermissionMode::Default,
                model: None,
                effort: None,
                fast: false,
                native_id: "fixture",
                resume: false,
                fork: false,
                cwd: "/work/session",
                rewind: None,
                rewind_required: false,
                instructions: None,
                prompt: None,
                name: None,
            },
        );
        let approval = protocol
            .read(fixture)
            .into_iter()
            .find_map(|out| match out {
                Out::Event(event @ WbEvent::Approval { .. }) => Some(event),
                _ => None,
            })
            .expect("Codex approval");
        let expected = request["params"]["command"].as_str().expect("recorded command");
        let store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        let mut summary = ordered_thread("thread", "p", 1, None);
        summary.agent = SessionAgent::Codex;
        store
            .store
            .insert_thread(&nexus_workbench::store::ThreadRecord {
                summary,
                native_id: "native".into(),
                native_started: true,
                scope: "gateway|org".into(),
                fork_from: None,
                seed: None,
                automatic_title: false,
                delivered_seq: 0,
                halt: None,
            })
            .unwrap();
        store.store.append("thread", 1, &approval).unwrap();
        let transcript = store.reader().transcript("thread", None, false).unwrap();
        assert!(
            matches!(&transcript.blocks[..], [Block::Approval { summary, .. }] if summary == expected.lines().next().unwrap())
        );
    }

    #[test]
    fn model_labels() {
        assert_eq!(model_label("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_label("claude-haiku-5-5-20261101"), "Haiku 5.5");
        assert_eq!(model_label("gpt-5"), "Gpt 5");
        assert_eq!(model_label("sonnet"), "sonnet");
    }

    #[test]
    fn a_transcript_snapshot_keeps_browser_signals_with_its_page_bounds() {
        let event = serde_json::from_value(json!({
            "kind": "text", "id": "ready", "text": "Local: http://localhost:5173/", "parent": null
        }))
        .unwrap();
        let read = Transcript::of(vec![(700, 0, event)]);
        assert_eq!((read.start, read.last, read.more), (Some(700), 700, true));
        assert_eq!(
            read.signals,
            vec![Signal::Server {
                seq: 700,
                url: "http://localhost:5173/".into()
            }]
        );
        assert_eq!(read.blocks.len(), 1);
    }

    #[test]
    fn a_long_session_opens_at_its_end_reads_older_pages_and_keeps_its_start() {
        let store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        // A message and its turn's end: a page starts at a message after a finished turn (`page.rs`'s quiet start).
        let turn = |text: String| {
            store
                .store
                .append(
                    "thread",
                    1,
                    &WbEvent::User {
                        text,
                        from: None,
                        images: Vec::new(),
                        inbox_ids: vec![],
                    },
                )
                .unwrap();
            store
                .store
                .append(
                    "thread",
                    1,
                    &WbEvent::TurnEnd {
                        turn_id: "turn".into(),
                        status: TurnStatus::Completed,
                        cost_usd: None,
                        duration_ms: 10,
                        error: None,
                        cursor: None,
                    },
                )
                .unwrap()
        };
        let turns = EVENTS + 25;
        for n in 1..=turns {
            turn(format!("Message {n}"));
        }
        let reader = store.reader();
        let text = |block: &Block| match block {
            Block::User { text, .. } => text.clone(),
            _ => String::new(),
        };

        // It opens at its end: the latest page, with more before it.
        let latest = reader.transcript("thread", None, false).unwrap();
        assert_eq!(latest.blocks.len(), EVENTS);
        assert!(latest.more);
        let start = latest.start.unwrap();
        assert_eq!(text(&latest.blocks[0]), format!("Message {}", (start + 1) / 2));

        // A new turn keeps the start: the blocks above the reader stay where they are.
        let added = turn("New".into());
        let grown = reader.transcript("thread", Some(start), false).unwrap();
        assert_eq!((grown.start, grown.last), (Some(start), added.seq));
        assert_eq!(&grown.blocks[..EVENTS], &latest.blocks[..]);

        // Each older read adds the page before, down to the first message.
        let older = reader.transcript("thread", Some(start), true).unwrap();
        assert!(older.start.unwrap() < start);
        assert!(older.more);
        assert_eq!(
            &older.blocks[older.blocks.len() - grown.blocks.len()..],
            &grown.blocks[..]
        );
        let first = reader.transcript("thread", older.start, true).unwrap();
        assert_eq!(first.start, Some(1));
        assert!(!first.more);
        assert_eq!(first.blocks.len(), (turns + 1) * 2);
        assert_eq!(text(&first.blocks[0]), "Message 1");
    }

    #[test]
    fn reader_runs_off_thread_and_sees_new_writes() {
        let store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        let append = |text: &str| {
            store
                .store
                .append(
                    "thread",
                    1,
                    &WbEvent::User {
                        text: text.into(),
                        from: None,
                        images: Vec::new(),
                        inbox_ids: vec![],
                    },
                )
                .unwrap()
        };
        let first = append("First message");
        let reader = store.reader();
        let (reader, Transcript { blocks, last: seq, .. }) = std::thread::spawn(move || {
            let read = reader.transcript("thread", None, false).unwrap();
            (reader, read)
        })
        .join()
        .unwrap();
        assert_eq!(seq, first.seq);
        assert!(matches!(&blocks[..], [Block::User { text, .. }] if text == "First message"));
        let second = append("Second message");
        store
            .store
            .append(
                "thread",
                2,
                &WbEvent::Commands {
                    commands: vec!["review".into()],
                },
            )
            .unwrap();
        let end = store
            .store
            .append(
                "thread",
                3,
                &WbEvent::TurnEnd {
                    turn_id: "turn".into(),
                    status: TurnStatus::Interrupted,
                    cost_usd: None,
                    duration_ms: 10,
                    error: None,
                    cursor: None,
                },
            )
            .unwrap();
        std::thread::spawn(move || {
            assert!(reader.has_events_after("thread", seq));
            let (events, summary) = reader.agent_events("thread", seq).unwrap();
            assert_eq!(events.first().unwrap().seq, second.seq);
            assert_eq!(events.last().unwrap().seq, end.seq);
            assert!(summary.is_none());
            let Transcript { blocks, last, .. } = reader.transcript("thread", None, false).unwrap();
            assert_eq!(last, end.seq);
            // The second message was sent during the turn and takes the next one: it shows after the turn's end.
            assert!(matches!(&blocks[..], [Block::User { .. }, Block::Turn { status: TurnStatus::Interrupted, .. }, Block::User { seq, text, .. }] if *seq == second.seq && text == "Second message"));
            assert_eq!(reader.commands("thread"), Some(vec!["review".into()]));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_side_chat_reader_keeps_the_parent_and_organization_scope() {
        let store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        let insert = |id: &str, scope: &str, parent: Option<&str>, side_chat: bool| {
            let mut summary = ordered_thread(id, "p", 1, None);
            summary.side_chat = side_chat;
            summary.source_thread_id = parent.map(str::to_owned);
            store
                .store
                .insert_thread(&nexus_workbench::store::ThreadRecord {
                    summary,
                    native_id: format!("native-{id}"),
                    native_started: false,
                    scope: scope.into(),
                    fork_from: None,
                    seed: None,
                    automatic_title: false,
                    delivered_seq: 0,
                    halt: None,
                })
                .unwrap();
        };
        insert("parent", "gateway|org", None, false);
        insert("mine", "gateway|org", Some("parent"), true);
        insert("another-parent", "gateway|org", Some("other"), true);
        insert("another-org", "gateway|other-org", Some("parent"), true);
        insert("ordinary-fork", "gateway|org", Some("parent"), false);
        let reader = store.reader();
        let chats = std::thread::spawn(move || reader.side_chats("parent").unwrap())
            .join()
            .unwrap();
        assert_eq!(chats.into_iter().map(|chat| chat.id).collect::<Vec<_>>(), ["mine"]);
    }

    #[test]
    fn a_summary_is_one_row_of_this_scope_only() {
        let mut store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        let insert = |store: &CodeStore, id: &str, scope: SessionOwner| {
            let summary = serde_json::from_value(serde_json::json!({
                "id": id, "projectId": "p", "title": "Deploy the docs", "agent": "claude", "model": null,
                "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
                "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
            }))
            .unwrap();
            store
                .store
                .insert_thread(&nexus_workbench::store::ThreadRecord {
                    summary,
                    native_id: format!("native-{id}"),
                    native_started: false,
                    scope,
                    fork_from: None,
                    seed: None,
                    automatic_title: false,
                    delivered_seq: 0,
                    halt: None,
                })
                .unwrap();
        };
        insert(&store, "mine", "gateway|org".into());
        insert(&store, "theirs", "gateway|other-org".into());
        assert_eq!(
            store.summary("mine").unwrap().map(|summary| summary.title),
            Some("Deploy the docs".into())
        );
        assert_eq!(store.summary("theirs").unwrap(), None);
        assert_eq!(store.summary("gone").unwrap(), None);

        // One that names its person is only in that person's list.
        let ada = nexus_workbench::session_owner::Maker::SignIn("ada".into());
        insert(&store, "adas", SessionOwner::new("gateway|org", ada));
        for (sign_in, sees) in [(Some("ada"), true), (Some("bea"), false), (None, false)] {
            store = store.seen_by(sign_in.map(str::to_owned));
            assert_eq!(store.summary("adas").unwrap().is_some(), sees, "{sign_in:?}");
            let listed = store.reader().visible_threads().unwrap().len();
            assert_eq!(listed, 1 + usize::from(sees), "{sign_in:?}");
        }
    }

    #[test]
    fn news_is_any_event_after_the_last_one_seen() {
        let store = CodeStore {
            data: std::path::PathBuf::new(),
            store: Store::in_memory().unwrap(),
            scope: "gateway|org".into(),
            sign_in: None,
            include_local: false,
            sources: source_memo::SourceMemo::off(),
        };
        let reader = store.reader();
        let event = || WbEvent::TurnStart { turn_id: "t".into() };
        // A session with nothing stored has nothing after anything.
        assert!(!reader.has_events_after("thread", 0));
        let first = store.store.append("thread", 1, &event()).unwrap();
        assert!(reader.has_events_after("thread", 0));
        assert!(!reader.has_events_after("thread", first.seq));
        let second = store.store.append("thread", 2, &event()).unwrap();
        assert!(reader.has_events_after("thread", first.seq));
        assert!(!reader.has_events_after("thread", second.seq));
        // Another session's events are not this one's.
        assert!(!reader.has_events_after("other", 0));
    }
    #[test]
    fn nested_agent_blocks_keep_event_keys_and_running_turn_cost() {
        let event = |value| serde_json::from_value::<WbEvent>(value).expect("event");
        let transcript = Transcript::of(vec![
            (1, 1, WbEvent::TurnStart { turn_id: "t".into() }),
            (
                2,
                2,
                event(serde_json::json!({ "kind": "tool", "id": "agent", "name": "Task",
                "input": { "description": "Inspect", "prompt": "Inspect" }, "parent": null })),
            ),
            (
                3,
                3,
                event(serde_json::json!({ "kind": "text", "id": "answer", "text": "Main", "parent": null })),
            ),
            (
                4,
                4,
                event(serde_json::json!({ "kind": "text", "id": "nested", "text": "Nested", "parent": "agent" })),
            ),
            (
                5,
                5,
                event(serde_json::json!({ "kind": "usage", "inputTokens": 10,
                "outputTokens": 4, "cacheReadTokens": 0, "cacheWriteTokens": 0, "costUsd": 0.25, "model": "test" })),
            ),
        ]);
        assert_eq!(transcript.turn_cost, Some(0.25));
        let nested = locate(&transcript.starts, 4).expect("nested event");
        let main = locate(&transcript.starts, 3).expect("main event");
        assert!(nested < main, "nested text moves beneath its agent");
        assert_eq!(transcript.blocks[nested].path(), ["agent"]);
        assert!(matches!(transcript.blocks[nested].inner(), Block::Text(text) if text == "Nested"));
        assert!(matches!(transcript.blocks[main], Block::Text(ref text) if text == "Main"));
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::{HandedOff, SessionAgent};
    #[test]
    fn a_handoff_call_names_the_new_session_for_either_agent_and_nothing_else_does() {
        let answer = r#"{"session_id":"t_new","title":"Fix login","agent":"codex","status":"starting"}"#;
        let expected = Some(HandedOff {
            session_id: "t_new".into(),
            title: "Fix login".into(),
            agent: SessionAgent::Codex,
        });
        assert_eq!(
            HandedOff::parse("mcp__nexus_app__handoff_session", answer, false),
            expected
        );
        assert_eq!(HandedOff::parse("handoff_session", answer, false), expected);
        assert_eq!(HandedOff::parse("mcp__nexus_app__start_session", answer, false), None);
        assert_eq!(
            HandedOff::parse("handoff_session", answer, true),
            None,
            "a refusal is a plain row"
        );
        assert_eq!(HandedOff::parse("handoff_session", "not json", false), None);
    }

    #[test]
    fn a_start_names_its_subsession_only_when_a_new_session_was_made() {
        use super::started_subsession;
        let new = r#"{"choice":"new","session_id":"t_child","branch":"nexus/tax-a1b2","status":"starting"}"#;
        let tool = "mcp__nexus_app__start_session";
        assert_eq!(started_subsession(tool, new, false).as_deref(), Some("t_child"));
        assert_eq!(
            started_subsession("start_session", new, false).as_deref(),
            Some("t_child")
        );
        // A wrapper's text around the answer still reads.
        let wrapped = format!("Result:\n{new}\n");
        assert_eq!(started_subsession(tool, &wrapped, false).as_deref(), Some("t_child"));
        let here = r#"{"choice":"here","status":"continue_here","message":"No child session was created."}"#;
        assert_eq!(started_subsession(tool, here, false), None, "Do it here starts nothing");
        assert_eq!(started_subsession(tool, new, true), None, "a refusal keeps its row");
        assert_eq!(started_subsession("mcp__nexus_app__handoff_session", new, false), None);
        assert_eq!(started_subsession(tool, "not json", false), None);
    }

    #[test]
    fn a_cloud_start_reads_its_location_and_a_refusal_its_reason() {
        use super::{CloudStart, ToolCall, ToolOutput, cloud_start};
        use serde_json::json;
        let tool = "mcp__nexus_app__start_session";
        let call = |location: Option<&str>, text: &str, error: bool| ToolCall {
            id: "c1".into(),
            input: match location {
                Some(location) => json!({"prompt": "Run the e2e suite", "location": location}),
                None => json!({"prompt": "Run the e2e suite"}),
            },
            output: Some(ToolOutput {
                text: text.into(),
                error,
                ..ToolOutput::default()
            }),
        };
        let cloud = r#"{"choice":"new","session_id":"cs_1","location":"cloud","status":"starting","next":"wait"}"#;
        let local =
            r#"{"choice":"new","session_id":"t_1","branch":"nexus/e2e","location":"local","status":"starting"}"#;
        assert_eq!(cloud_start(tool, &call(None, cloud, false)), Some(CloudStart::Starting));
        // The person may pick This computer on the card for a cloud request: the answer says where it went.
        assert_eq!(cloud_start(tool, &call(Some("cloud"), local, false)), None);
        let refused = r#"{"code":"fan_out_limit","message":"This session can't start more subsessions."}"#;
        assert_eq!(
            cloud_start(tool, &call(None, refused, true)),
            Some(CloudStart::Refused("This session can't start more subsessions.".into())),
            "Gateway's own code marks a cloud refusal"
        );
        let failed = r#"{"code":"failed","message":"This computer can't start a cloud subsession."}"#;
        assert_eq!(
            cloud_start(tool, &call(Some("cloud"), failed, true)),
            Some(CloudStart::Refused(
                "This computer can't start a cloud subsession.".into()
            ))
        );
        // The agent asked for this computer and the person picked Cloud on the start card: the error names the place.
        let picked = r#"{"code":"failed","message":"Cloud machines are having trouble right now.","location":"cloud"}"#;
        assert_eq!(
            cloud_start(tool, &call(Some("local"), picked, true)),
            Some(CloudStart::Refused(
                "Cloud machines are having trouble right now.".into()
            ))
        );
        assert_eq!(
            cloud_start(tool, &call(Some("local"), failed, true)),
            None,
            "a local refusal keeps its row"
        );
        assert_eq!(
            cloud_start("mcp__nexus_app__handoff_session", &call(None, cloud, false)),
            None
        );
    }
}
