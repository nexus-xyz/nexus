//! A session as the core protocol shows it (docs/protocol, "Session rows"): its row, its open prompts, its current
//! turn, and its log in pages.
//!
//! note: a session here never ends for good, because its next message starts its agent again. So a row's `state` is
//! `starting` or `running`, also after the person stopped the agent. `busy` says whether a turn runs.

use std::collections::{BTreeMap, HashMap};

use nexus_protocol::args::{GetSessionAnswer, ListSessionEventsAnswer, ListSessionsArgs, WatchSessionsArgs};
use nexus_protocol::facts::LastTurn;
use nexus_protocol::rows::{
    AgentModels, Background, BackgroundWork, HandoffFrom, Limited, Listing, Model, Place, SessionKind, SessionRow,
    SessionState, Wake,
};
use nexus_protocol::session::{EventBody, StoredEvent};
use nexus_protocol::turn_events::{self, Failure};
use nexus_protocol::turns::{OpenPrompt, Turn, TurnState};
use nexus_protocol::wire::Seq;

use crate::api::AgentInfo;
use crate::event::{self, ThreadStatus, WbEvent};
use crate::running_work::RunningWork;
use crate::session_log::{Kept, Log};
use crate::session_scope::SessionScope;
use crate::store::ThreadRecord;
use crate::turn_results::wire_time;
use crate::{Result, Workbench, driver, open_prompts};

mod details;
mod facts;
pub(crate) mod own;

pub use facts::SessionFacts;
pub use own::{Names, OwnRows};

/// The most rows in one page of `listSessions`, and the page when the app names none.
const ROWS: (usize, usize) = (200, 100);

/// The most a page of a session's log holds. One event larger than `bytes` still goes, alone.
#[derive(Debug, Clone, Copy)]
pub struct PageSize {
    pub events: usize,
    pub bytes: usize,
    /// A larger event goes as `omitted`: an app could not read a message that holds it.
    pub event_bytes: usize,
}

impl Default for PageSize {
    fn default() -> Self {
        PageSize {
            events: 100,
            bytes: 512 << 10,
            event_bytes: 32 << 20,
        }
    }
}

/// Why a page of a session's log has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    /// `after` is past the last event: this one.
    Ahead(i64),
    Store(String),
}

impl From<String> for PageError {
    fn from(error: String) -> Self {
        PageError::Store(error)
    }
}

/// The organization in a session's scope (`<gateway>|<org>`).
fn org(scope: &str) -> Option<String> {
    let (_, org) = scope.split_once('|')?;
    (!org.is_empty()).then(|| org.to_owned())
}

/// What a row says that the store's record does not hold.
#[derive(Debug, Default)]
struct Around {
    open_prompts: usize,
    queued: usize,
    work: RunningWork,
    /// The sessions its agent waits on.
    sessions: Vec<String>,
    wake: Option<event::Wake>,
    last_turn: Option<LastTurn>,
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn limited(stop: event::LimitStop) -> Limited {
    Limited {
        resets_at: stop.resets_at.map(wire_time),
        scheduled: stop.scheduled,
        credits: stop.credits,
    }
}

/// What the agent left running past its turn. None while a turn runs, and when nothing does.
fn background(busy: bool, work: RunningWork, sessions: Vec<String>) -> Option<Background> {
    let waiting = work.waiting + sessions.len();
    let waits = work.agent_holds || waiting > 0;
    if busy || (!waits && work.total == 0) {
        return None;
    }
    Some(Background {
        waits,
        waiting: count(waiting),
        running: count(work.total - work.waiting),
        work: work
            .listed
            .into_iter()
            .map(|work| BackgroundWork {
                kind: match work.kind {
                    event::BackgroundKind::Agent => "agent".into(),
                    event::BackgroundKind::Shell => "shell".into(),
                },
                title: work.title,
                started_at: work.started_at.map(wire_time),
                waits: work.waits,
            })
            .collect(),
        sessions,
    })
}

/// `no_projects`: the store's projects that mean no project ([`crate::no_project`]).
fn row(record: ThreadRecord, around: Around, place: &Place, no_projects: &[String]) -> SessionRow {
    let summary = record.summary;
    let busy = summary.status.busy();
    SessionRow {
        incognito: crate::incognito::is(&summary.id),
        id: summary.id,
        kind: SessionKind::Code,
        title: summary.title,
        state: match summary.status {
            ThreadStatus::Starting => SessionState::Starting,
            _ => SessionState::Running,
        },
        busy,
        open_prompts: count(around.open_prompts),
        queued: count(around.queued),
        place: place.clone(),
        org: org(&record.scope),
        project: Some(summary.project_id).filter(|id| !id.is_empty() && !no_projects.contains(id)),
        fast: driver::fast_allowed(summary.agent, summary.via).then_some(summary.fast),
        agent: Some(summary.agent.as_str().to_owned()),
        model: summary.model,
        parent: summary.parent_thread_id,
        archived: summary.archived,
        created_at: wire_time(summary.created_at),
        updated_at: wire_time(summary.updated_at),
        acted_at: summary.acted_at.map(wire_time),
        attention_at: summary.listed_at.map(wire_time),
        listing: Some(Listing {
            pinned: summary.pinned,
            settled: summary.aside.settled_at.is_some(),
            snoozed_until: summary.aside.snoozed_until.map(wire_time),
        }),
        effort: summary.effort.map(|effort| effort.as_str().to_owned()),
        mode: Some(summary.permission_mode.as_str().to_owned()),
        name: Some(summary.name.unwrap_or_default()),
        last_turn: around.last_turn,
        fork_of: summary.source_thread_id.filter(|_| !summary.side_chat),
        limited: summary.limited.map(limited),
        background: background(busy, around.work, around.sessions),
        wake: around.wake.map(|wake| Wake {
            at: wire_time(wake.at),
            set_at: wire_time(wake.set_at),
            reason: wake.reason,
        }),
        handoff_from: summary.handoff_from.map(|from| HandoffFrom {
            session: from.thread_id,
            title: from.title,
            agent: from.agent.as_str().to_owned(),
        }),
        custom_agent: None,
        details: None,
    }
}

/// Whether a list with `filter` shows `row`.
pub fn shows(filter: &WatchSessionsArgs, row: &SessionRow) -> bool {
    filter
        .project
        .as_ref()
        .is_none_or(|id| row.project.as_ref() == Some(id))
        && (filter.state.is_empty() || filter.state.contains(&row.state))
        && filter.archived.is_none_or(|archived| row.archived == archived)
}

/// The page of `rows` after `cursor`, and the cursor of the next one. A cursor names the last row of its page by time
/// and id, so a row that changes between two pages moves no other. None: `cursor` is not one of ours.
fn page(
    mut rows: Vec<(i64, SessionRow)>,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> Option<(Vec<SessionRow>, Option<String>)> {
    rows.sort_by(|(at, row), (other_at, other)| other_at.cmp(at).then_with(|| row.id.cmp(&other.id)));
    if let Some(cursor) = cursor {
        let (at, id) = cursor.split_once('.')?;
        let at: i64 = at.parse().ok()?;
        rows.retain(|(other, row)| *other < at || (*other == at && row.id.as_str() > id));
    }
    let limit = limit.map_or(ROWS.1, |limit| (limit as usize).clamp(1, ROWS.0));
    let next = (rows.len() > limit).then(|| format!("{}.{}", rows[limit - 1].0, rows[limit - 1].1.id));
    rows.truncate(limit);
    Some((rows.into_iter().map(|(_, row)| row).collect(), next))
}

/// The protocol's events of one session, from the store's. `open`: the turn under way before the first of them.
/// `failure`: what the events before them say of a turn that failed.
fn on_the_wire(
    events: Vec<event::StoredEvent>,
    mut open: Option<String>,
    mut failure: Failure,
    size: PageSize,
) -> Vec<StoredEvent> {
    let (mut page, mut bytes) = (Vec::new(), 0);
    for mut stored in events {
        let length = serde_json::to_string(&stored.event).map_or(0, |text| text.len());
        if page.len() == size.events || (!page.is_empty() && bytes + length > size.bytes) {
            break;
        }
        bytes += length;
        let explains = failure.next(&stored.event);
        let whom = stored.event.notice_audience();
        if let WbEvent::Notice { audience, .. } = &mut stored.event {
            *audience = whom;
        }
        let turn = match &stored.event {
            WbEvent::TurnStart { turn_id } => {
                open = Some(turn_id.clone());
                open.clone()
            }
            WbEvent::TurnEnd { turn_id, .. } => {
                open = None;
                Some(turn_id.clone())
            }
            _ => explains.or_else(|| open.clone()),
        };
        page.push(StoredEvent {
            seq: Seq(stored.seq.unsigned_abs()),
            at: wire_time(stored.at),
            turn,
            message_id: None,
            event: if length > size.event_bytes {
                EventBody::Omitted {
                    bytes: u32::try_from(length).unwrap_or(u32::MAX),
                    reason: "This event is too large to send.".to_owned(),
                }
            } else {
                EventBody::Known(Box::new(stored.event))
            },
        });
    }
    page
}

/// The events of `log` after `after`, and its last seq.
pub(crate) fn read_page(
    log: &impl Log,
    after: u64,
    size: PageSize,
) -> std::result::Result<ListSessionEventsAnswer, PageError> {
    // Before the events, so the answer never names a head that its own events are past.
    let head = log.head()?;
    let after = i64::try_from(after).unwrap_or(i64::MAX);
    if after > head {
        return Err(PageError::Ahead(head));
    }
    // A watch asks this before each piece of streamed text. The turn before an empty page is a search for nothing.
    if after == head {
        return Ok(ListSessionEventsAnswer {
            events: Vec::new(),
            head: Seq(head.unsigned_abs()),
        });
    }
    let events = log.from(after, size.events)?;
    let mark = log.turn_mark(after)?;
    let failure = failure_after(log, mark.as_ref(), after)?;
    let open = mark.and_then(|mark| turn_started(&mark.event));
    Ok(ListSessionEventsAnswer {
        events: on_the_wire(events, open, failure, size),
        head: Seq(head.unsigned_abs()),
    })
}

/// What the events up to `after` say of a turn that failed. `mark`: the last of them that started or ended a turn.
fn failure_after(log: &impl Log, mark: Option<&event::StoredEvent>, after: i64) -> Result<Failure> {
    let mut failure = Failure::default();
    let Some(mark) = mark else {
        return Ok(failure);
    };
    failure.next(&mark.event);
    if failed(&mark.event) {
        for stored in log.of_kinds(Failure::KINDS, mark.seq, after.saturating_add(1))? {
            failure.next(&stored.event);
        }
    }
    Ok(failure)
}

fn failed(event: &WbEvent) -> bool {
    matches!(event, WbEvent::TurnEnd { status, .. } if *status == event::TurnStatus::Error)
}

/// How the latest turn of a session at rest ended. None: it had none.
fn last_turn(log: &impl Log) -> Result<Option<LastTurn>> {
    let Some(mark) = log.turn_mark(i64::MAX)? else {
        return Ok(None);
    };
    let after = match failed(&mark.event) {
        true => log.of_kinds(Failure::KINDS, mark.seq, i64::MAX)?,
        false => Vec::new(),
    };
    Ok(turn_events::last_turn(
        &mark.event,
        after.iter().map(|stored| &stored.event),
    ))
}

fn turn_started(event: &WbEvent) -> Option<String> {
    match event {
        WbEvent::TurnStart { turn_id } => Some(turn_id.clone()),
        _ => None,
    }
}

/// The turn under way in the session of `log`, if any.
pub(crate) fn current_turn(log: &impl Log) -> Result<Option<Turn>> {
    let mark = log.turn_mark(i64::MAX)?;
    Ok(mark.and_then(|mark| turn_of(mark.at, &mark.event)))
}

/// The turn under way after `mark`, an event of time `at` that started or ended one.
pub(crate) fn turn_of(at: i64, mark: &WbEvent) -> Option<Turn> {
    turn_started(mark).map(|id| Turn {
        id,
        state: TurnState::Running,
        started_at: Some(wire_time(at)),
        ended_at: None,
        result: None,
    })
}

impl Workbench {
    /// Whether session `thread_id` is here and this host's clients may see it.
    pub fn holds_session(&self, thread_id: &str) -> Result<bool> {
        Ok(self.held_session(thread_id)?.is_some())
    }

    /// Whether this host's clients may see session `thread_id`, and it is of the person who is signed in or of no account.
    pub fn is_the_signed_ins(&self, thread_id: &str) -> bool {
        let held = self.held_session(thread_id).ok().flatten();
        held.is_some_and(|record| crate::wake::kept::of_nobody_else(self, &record))
    }

    /// Whether the store has the session, also one this computer does not show.
    pub fn has_session(&self, thread_id: &str) -> Result<bool> {
        Ok(self.reader().thread(thread_id)?.is_some())
    }

    fn held_session(&self, thread_id: &str) -> Result<Option<ThreadRecord>> {
        let record = self.reader().thread(thread_id)?;
        Ok(record.filter(|record| self.emits_scope(&record.scope)))
    }

    /// The prompts of a session an answer can still reach. With no agent and no turn, none can.
    pub(crate) fn answerable_prompts(&self, record: &ThreadRecord) -> Result<Vec<OpenPrompt>> {
        let id = &record.summary.id;
        if let Some(live) = self.live(id) {
            let seqs = live.marks().prompts();
            if seqs.is_empty() {
                return Ok(Vec::new());
            }
            let has_parent = open_prompts::has_parent(self.reader(), id)?;
            return open_prompts::opened_at(&Kept(self.reader(), id), has_parent, &seqs);
        }
        match record.summary.status.busy() {
            // Another process runs its agent. Only the log says what that one asked.
            true => open_prompts::of(self.reader(), id),
            false => Ok(Vec::new()),
        }
    }

    /// The turn under way in a session, if any.
    pub(crate) fn current_turn(&self, record: &ThreadRecord) -> Result<Option<Turn>> {
        let id = &record.summary.id;
        if let Some(turn) = self.live(id).and_then(|live| live.marks().turn()) {
            return Ok(turn);
        }
        current_turn(&Kept(self.reader(), id))
    }

    fn around(&self, record: &ThreadRecord, open_prompts: usize, queued: usize) -> Result<Around> {
        let thread_id = &record.summary.id;
        Ok(Around {
            open_prompts,
            queued,
            work: self.running_work(thread_id),
            sessions: self.waits_on(thread_id),
            wake: self.wake_of(thread_id),
            last_turn: match record.summary.status.busy() {
                true => None,
                false => last_turn(&Kept(self.reader(), thread_id))?,
            },
        })
    }

    /// The rows of every session this host shows, with when each last changed. A side chat is part of the session it
    /// is shown beside, so it has no row in a list.
    fn rows_by_time(&self, filter: &WatchSessionsArgs, place: &Place) -> Result<Vec<(i64, SessionRow)>> {
        let scope = self.config().scope;
        let mut records = self.reader().threads(&scope)?;
        if !SessionScope::decode(&scope).is_local() && self.emits_scope(&SessionScope::local_text().into()) {
            records.extend(self.reader().threads(SessionScope::local_text())?);
        }
        let viewer = self.viewer();
        records.retain(|record| self.sees(&viewer, &record.scope));
        self.rows_of(records, filter, place)
    }

    fn rows_of(
        &self,
        records: Vec<ThreadRecord>,
        filter: &WatchSessionsArgs,
        place: &Place,
    ) -> Result<Vec<(i64, SessionRow)>> {
        let queued: HashMap<String, usize> = self.reader().owed_counts()?;
        let no_projects = self.no_project_ids()?;
        let mut rows = Vec::new();
        for record in records {
            // It is part of the session it is beside.
            if record.summary.side_chat {
                continue;
            }
            let summary = filter.details.then(|| record.summary.clone());
            let prompts = self.answerable_prompts(&record)?.len();
            let waiting = queued.get(&record.summary.id).copied().unwrap_or_default();
            let at = record.summary.updated_at;
            let around = self.around(&record, prompts, waiting)?;
            let mut row = row(record, around, place, &no_projects);
            if !shows(filter, &row) {
                continue;
            }
            if let Some(summary) = summary {
                let sides = self.reader().side_chats(&row.id)?;
                let sides = sides.into_iter().map(|side| side.summary).filter(|side| !side.archived);
                row.details = Some(Box::new(self.details_of(summary, sides.collect())));
            }
            rows.push((at, row));
        }
        Ok(rows)
    }

    /// The whole list a `watchSessions` call covers, the latest change first.
    /// `own`: the rows of the sessions on the person's own agents.
    pub fn every_session_row(
        &self,
        filter: &WatchSessionsArgs,
        place: &Place,
        own: OwnRows,
    ) -> Result<Vec<SessionRow>> {
        let mut rows = self.rows_by_time(filter, place)?;
        rows.extend(own);
        rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        Ok(rows.into_iter().map(|(_, row)| row).collect())
    }

    /// The rows of `ids`, without those the list leaves out or this host no longer has.
    pub fn session_rows_of<'a>(
        &self,
        ids: impl Iterator<Item = &'a String>,
        filter: &WatchSessionsArgs,
        place: &Place,
    ) -> Result<Vec<SessionRow>> {
        let mut records: BTreeMap<String, ThreadRecord> = BTreeMap::new();
        for id in ids {
            let mut record = self.held_session(id)?;
            // A change of a side chat is a change of the session it is beside.
            if let Some(side) = record
                .as_ref()
                .filter(|record| filter.details && record.summary.side_chat)
            {
                record = match &side.summary.source_thread_id {
                    Some(source) => self.held_session(source)?,
                    None => None,
                };
            }
            records.extend(record.map(|record| (record.summary.id.clone(), record)));
        }
        let rows = self.rows_of(records.into_values().collect(), filter, place)?;
        Ok(rows.into_iter().map(|(_, row)| row).collect())
    }

    /// `listSessions`: a page of rows, the latest change first, and the next page's cursor. None: the cursor is not
    /// one this gave. `own`: as in [`Self::every_session_row`].
    pub fn session_rows(
        &self,
        args: &ListSessionsArgs,
        place: &Place,
        own: OwnRows,
    ) -> Result<Option<(Vec<SessionRow>, Option<String>)>> {
        let mut rows = self.rows_by_time(&args.filter, place)?;
        rows.extend(own);
        Ok(page(rows, args.cursor.as_deref(), args.limit))
    }

    /// `getSession`: the row, the open prompts and the current turn. None: this host shows no such session.
    pub fn session_now(&self, thread_id: &str, place: &Place) -> Result<Option<GetSessionAnswer>> {
        let Some(record) = self.held_session(thread_id)? else {
            return Ok(None);
        };
        let prompts = self.answerable_prompts(&record)?;
        let asks = self.session_asks(thread_id);
        let queued = self.reader().owed_counts()?.get(thread_id).copied().unwrap_or_default();
        let around = self.around(&record, prompts.len(), queued)?;
        let no_projects = self.no_project_ids()?;
        let turn = self.current_turn(&record)?;
        Ok(Some(GetSessionAnswer {
            row: row(record, around, place, &no_projects),
            prompts,
            turn,
            requests: Some(asks.requests),
            actions: Some(asks.actions),
            first_message: None,
        }))
    }

    /// `listSessionEvents`: a page of the session's log after event `after`. The caller checks [`Self::holds_session`].
    pub fn session_page(
        &self,
        thread_id: &str,
        after: u64,
        size: PageSize,
    ) -> std::result::Result<ListSessionEventsAnswer, PageError> {
        read_page(&Kept(self.reader(), thread_id), after, size)
    }
}

/// `listModels`: the agents installed here, and the models each reports.
pub fn agents_to_pick(found: Vec<AgentInfo>) -> Vec<AgentModels> {
    let installed = found.into_iter().filter(|info| info.path.is_some());
    installed
        .map(|info| AgentModels {
            agent: info.agent.as_str().to_owned(),
            name: crate::harness::harness(info.agent).label().to_owned(),
            models: info
                .models
                .unwrap_or_default()
                .into_iter()
                .map(|model| Model {
                    id: model.id,
                    name: model.name,
                    default: model.synthetic_default,
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
#[path = "session_rows_tests.rs"]
mod tests;
