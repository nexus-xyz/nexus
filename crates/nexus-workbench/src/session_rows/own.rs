//! Sessions on agents of the person's own, as the core protocol shows every session. Their rows and their logs are in
//! tables of their own, and only the person who approved the agent reads them ([`History`]).

use std::collections::{BTreeSet, HashMap};

use nexus_protocol::args::{GetSessionAnswer, ListSessionEventsAnswer, WatchSessionsArgs};
use nexus_protocol::custom_agents::SessionCustomAgent;
use nexus_protocol::rows::{Place, SessionRow};
use nexus_protocol::turns::{OpenPrompt, Turn};

use super::{Around, PageError, PageSize, current_turn, last_turn, read_page, row, shows};
use crate::event::ThreadSummary;
use crate::local_acp::{History, summary};
use crate::session_log::Log;
use crate::store::custom::{CustomThread, HistoryScope};
use crate::store::{Store, ThreadRecord};
use crate::{Result, Workbench, open_prompts};

/// The names of the person's own agents by id, also of those that they revoked.
pub type Names = HashMap<String, String>;

/// Rows, with when each last changed.
pub type OwnRows = Vec<(i64, SessionRow)>;

/// One session as the store and its process have it.
struct Found {
    record: ThreadRecord,
    around: Around,
    prompts: Vec<OpenPrompt>,
    agent: SessionCustomAgent,
}

impl Found {
    fn read(wb: &Workbench, store: &Store, scope: &HistoryScope, thread: CustomThread, names: &Names) -> Result<Self> {
        let agent = SessionCustomAgent {
            id: thread.profile.clone(),
            name: names.get(&thread.profile).cloned(),
        };
        let summary = summary(thread);
        let log = store.custom_log(scope, &summary.id)?;
        let prompts = prompts(wb, store, scope, &summary.id)?;
        let around = Around {
            open_prompts: prompts.len(),
            queued: wb
                .inner
                .custom_processes
                .of(&summary.id)
                .map_or(0, |process| process.queue().len()),
            last_turn: match summary.status.busy() {
                true => None,
                false => last_turn(&log)?,
            },
            ..Around::default()
        };
        Ok(Found {
            record: record(summary, scope),
            around,
            prompts,
            agent,
        })
    }

    fn row(self, place: &Place, no_projects: &[String]) -> SessionRow {
        SessionRow {
            // It asks the person, or not, by its own rules.
            mode: None,
            custom_agent: Some(self.agent),
            ..row(self.record, self.around, place, no_projects)
        }
    }
}

/// The parts of a normal session's record that a row reads.
fn record(summary: ThreadSummary, scope: &HistoryScope) -> ThreadRecord {
    ThreadRecord {
        summary,
        native_id: String::new(),
        native_started: true,
        scope: scope.workbench().to_owned(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    }
}

/// The prompts that the session's process still takes an answer to.
pub(crate) fn prompts(wb: &Workbench, store: &Store, scope: &HistoryScope, id: &str) -> Result<Vec<OpenPrompt>> {
    let Some(process) = wb.inner.custom_processes.of(id) else {
        return Ok(Vec::new());
    };
    let open = process.pending_approvals();
    if open.is_empty() {
        return Ok(Vec::new());
    }
    // `true`: it has no "Always allow", as a session with a parent has none.
    let mut prompts = open_prompts::opened_at(&store.custom_log(scope, id)?, true, &process.prompts())?;
    prompts.retain(|prompt| open.contains(&prompt.request_id));
    Ok(prompts)
}

/// The turn under way in a session, if any.
pub(crate) fn turn(wb: &Workbench, log: &impl Log, id: &str) -> Result<Option<Turn>> {
    match wb.inner.custom_processes.of(id).and_then(|process| process.turn()) {
        Some(turn) => Ok(turn),
        None => current_turn(log),
    }
}

impl History<'_> {
    /// The rows that `filter` shows of `ids`, or of every session.
    pub fn session_rows(
        &self,
        ids: Option<&BTreeSet<String>>,
        filter: &WatchSessionsArgs,
        place: &Place,
        names: &Names,
    ) -> Result<OwnRows> {
        let no_projects = self.0.no_project_ids()?;
        let found = self.with_owner(|store, _, scope| {
            let mut threads = store.custom_threads(&scope)?;
            threads.retain(|thread| ids.is_none_or(|ids| ids.contains(&thread.id)));
            let found = threads
                .into_iter()
                .map(|thread| Found::read(self.0, store, &scope, thread, names));
            found.collect::<Result<Vec<_>>>()
        })?;
        let mut rows = Vec::new();
        for found in found {
            let at = found.record.summary.updated_at;
            let summary = filter.details.then(|| found.record.summary.clone());
            let mut row = found.row(place, &no_projects);
            if shows(filter, &row) {
                row.details = summary.map(|summary| Box::new(self.0.details_of(summary, Vec::new())));
                rows.push((at, row));
            }
        }
        Ok(rows)
    }

    /// As [`Workbench::session_now`]. None: the person has no such session.
    pub fn session_now(&self, id: &str, place: &Place, names: &Names) -> Result<Option<GetSessionAnswer>> {
        let no_projects = self.0.no_project_ids()?;
        let found = self.with_owner(|store, _, scope| {
            let mut threads = store.custom_threads(&scope)?.into_iter();
            let Some(thread) = threads.find(|thread| thread.id == id) else {
                return Ok(None);
            };
            let turn = turn(self.0, &store.custom_log(&scope, id)?, id)?;
            Ok(Some((Found::read(self.0, store, &scope, thread, names)?, turn)))
        })?;
        Ok(found.map(|(mut found, turn)| GetSessionAnswer {
            prompts: std::mem::take(&mut found.prompts),
            row: found.row(place, &no_projects),
            turn,
            requests: Some(Vec::new()),
            actions: Some(Vec::new()),
            first_message: None,
        }))
    }

    /// As [`Workbench::session_page`]. The person has the session.
    pub fn session_page(
        &self,
        id: &str,
        after: u64,
        size: PageSize,
    ) -> std::result::Result<ListSessionEventsAnswer, PageError> {
        self.with_owner(|store, _, scope| Ok(read_page(&store.custom_log(&scope, id)?, after, size)))?
    }
}
