//! Subscriptions: a session's events and text, and the list of sessions. Each is one task that reads the workbench
//! when something moved ([`Moved`]) and waits for room before it reads again.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nexus_protocol::args::{UnwatchArgs, WatchAnswer, WatchSessionAnswer, WatchSessionArgs, WatchSessionsArgs};
use nexus_protocol::envelope::{Call, Push, ServerFrame, SubId};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::rows::SessionRow;
use nexus_protocol::session::{SessionDelta, SessionEvents, SessionQueue, SessionsChanged, SubscriptionEnded};
use nexus_workbench::session_feed::{Feed, Moved};
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::calls::{Answer, Client, args, failed, no_session, ok, page_error, read};

/// Streamed text goes at most this often: the pieces between two pushes go as one.
const TEXT_EVERY: Duration = Duration::from_millis(50);
/// Changed rows of a list go at most this often.
const ROWS_EVERY: Duration = Duration::from_secs(1);
/// The same for a list with details: it is for an app on this computer, whose person waits for what they changed.
const DETAILS_EVERY: Duration = Duration::from_millis(100);
/// The most rows in one push of a list.
const ROWS: usize = 200;

/// A frame that waits for the client to read.
pub(super) struct Out {
    pub(super) frame: ServerFrame,
    /// The subscription that ends with this frame.
    ends: Option<SubId>,
}

impl Out {
    pub(super) fn answer(frame: ServerFrame) -> Out {
        Out { frame, ends: None }
    }
}

/// The subscriptions of one connection. They end with it.
pub(super) struct Watches {
    most: usize,
    last: SubId,
    open: HashMap<SubId, Option<AbortHandle>>,
}

impl Watches {
    pub(super) fn new(most: Option<u32>) -> Watches {
        Watches {
            most: most.map_or(usize::MAX, |most| most as usize),
            last: 0,
            open: HashMap::new(),
        }
    }

    /// The number of a new subscription.
    pub(super) fn open(&mut self) -> Result<SubId, ErrorObject> {
        if self.open.len() >= self.most {
            return Err(ErrorObject::new("subscription_limit", "Too many subscriptions."));
        }
        self.last += 1;
        self.open.insert(self.last, None);
        Ok(self.last)
    }

    pub(super) fn runs(&mut self, sub: SubId, task: AbortHandle) {
        self.open.insert(sub, Some(task));
    }

    pub(super) fn unwatch(&mut self, args: Map<String, Value>) -> Answer {
        let UnwatchArgs { sub } = self::args::<ops::Unwatch>(args)?;
        if let Some(Some(task)) = self.open.remove(&sub) {
            task.abort();
        }
        Ok(Map::new())
    }

    /// The frame to send. None: its subscription ended while it waited.
    pub(super) fn goes(&mut self, out: Out) -> Option<ServerFrame> {
        if let ServerFrame::Push(Push { sub: Some(sub), .. }) = &out.frame
            && !self.open.contains_key(sub)
        {
            return None;
        }
        if let Some(sub) = out.ends {
            self.open.remove(&sub);
        }
        Some(out.frame)
    }
}

impl Drop for Watches {
    fn drop(&mut self) {
        for task in self.open.values().flatten() {
            task.abort();
        }
    }
}

pub(super) fn is_watch(name: &str) -> bool {
    [
        ops::WatchSession::INFO.name,
        ops::WatchSessions::INFO.name,
        ops::WatchSessionChanges::INFO.name,
        ops::WatchTerminal::INFO.name,
        ops::WatchTerminals::INFO.name,
        ops::WatchPullRequests::INFO.name,
        ops::WatchSchedules::INFO.name,
        ops::WatchAgents::INFO.name,
        ops::WatchProjects::INFO.name,
        ops::WatchSharedMemory::INFO.name,
        ops::WatchEngineUpdate::INFO.name,
    ]
    .contains(&name)
}

/// One subscription's way to its client. An error: the client left.
pub(super) struct Pushes {
    pub(super) sub: SubId,
    outbox: mpsc::Sender<Out>,
    client: Arc<Client>,
    /// Whether the service could not tell which sessions it has when the call came.
    began_so: bool,
}

/// The client left, or the subscription ended.
pub(super) struct Over;

impl Pushes {
    pub(super) async fn answer(&self, id: u64, answer: Answer) -> Result<(), Over> {
        let answer = self.client.as_known(self.began_so, answer);
        let ends = answer.is_err().then_some(self.sub);
        let frame = super::answered(id, answer);
        self.outbox.send(Out { frame, ends }).await.map_err(|_| Over)?;
        ends.map_or(Ok(()), |_| Err(Over))
    }

    fn push(&self, event: &str, payload: &impl Serialize) -> ServerFrame {
        ServerFrame::Push(Push {
            event: event.to_owned(),
            sub: Some(self.sub),
            payload: serde_json::to_value(payload).unwrap_or_default(),
        })
    }

    pub(super) async fn send(&self, event: &str, payload: &impl Serialize) -> Result<(), Over> {
        let frame = self.push(event, payload);
        self.outbox.send(Out { frame, ends: None }).await.map_err(|_| Over)
    }

    pub(super) async fn end(&self, error: ErrorObject) -> Over {
        self.last("subscriptionEnded", &SubscriptionEnded { error }).await
    }

    /// A push that ends the subscription.
    pub(super) async fn last(&self, event: &str, payload: &impl Serialize) -> Over {
        let frame = self.push(event, payload);
        let ends = Some(self.sub);
        let _ = self.outbox.send(Out { frame, ends }).await;
        Over
    }
}

/// Answers a watch call, then runs its subscription until it ends or the client leaves.
pub(super) async fn run(client: Arc<Client>, call: Call, sub: SubId, outbox: mpsc::Sender<Out>) {
    client.knows_whose(&call.call).await;
    let pushes = Pushes {
        sub,
        outbox,
        client: client.clone(),
        began_so: client.cannot_tell(),
    };
    // Before the first read, so nothing that moves after it is missed.
    let moves = client.server.hub.moves();
    let _over = if call.call == ops::WatchSession::INFO.name {
        session(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchSessionChanges::INFO.name {
        super::workspace::watch(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchTerminal::INFO.name {
        super::terminals::watch(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchTerminals::INFO.name {
        super::terminals::watch_list(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchPullRequests::INFO.name {
        super::pull_request_watch::watch(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchSchedules::INFO.name {
        super::schedules::watch(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchAgents::INFO.name {
        super::agents::watch(&client, call, &pushes).await
    } else if call.call == ops::WatchProjects::INFO.name {
        super::projects::watch(&client, call, &pushes, moves).await
    } else if call.call == ops::WatchSharedMemory::INFO.name {
        super::shared_memory::watch(&client, call, &pushes).await
    } else if call.call == ops::WatchEngineUpdate::INFO.name {
        super::engine_update::watch(&client, call, &pushes, moves).await
    } else {
        sessions(&client, call, &pushes, moves).await
    };
}

async fn session(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let opened = async {
        client.reachable()?;
        let WatchSessionArgs { session, after } = args::<ops::WatchSession>(given)?;
        let own = client.is_own_session(&session).await?;
        read(client.workbench(), move |workbench| {
            let feed = match own {
                true => workbench.custom_acp_history().feed_session(&session, after.0),
                false => workbench.feed_session(&session, after.0),
            };
            let feed = feed.map_err(page_error)?;
            feed.ok_or_else(|| no_session(&session))
        })
        .await
    };
    let (mut feed, head) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let sub = pushes.sub;
    let answer = ok::<ops::WatchSession>(&WatchSessionAnswer { sub, head });
    pushes.answer(id, answer).await?;
    let session = feed.session().to_owned();
    // When text may go again. None: now.
    let mut text_due: Option<Instant> = None;
    loop {
        text_due = text_due.filter(|due| Instant::now() < *due);
        let text = text_due.is_none();
        let next = read(client.workbench(), move |workbench| {
            let next = feed.next(workbench, text).map_err(page_error)?;
            Ok((feed, next))
        });
        let next = match next.await {
            Ok((same, next)) => {
                feed = same;
                next
            }
            Err(error) => return Err(pushes.end(error).await),
        };
        if next != Feed::Nothing {
            client.running.answered(&session).await;
        }
        match next {
            Feed::Events(events) => {
                let session = session.clone();
                pushes.send("sessionEvents", &SessionEvents { session, events }).await?;
            }
            Feed::Live(live) => pushes.send("sessionLive", &live).await?,
            Feed::Queue(queue) => {
                let session = session.clone();
                pushes.send("sessionQueue", &SessionQueue { session, queue }).await?;
            }
            Feed::Requests(requests) => pushes.send("sessionRequests", &requests).await?,
            Feed::Deltas(deltas) => {
                for delta in deltas {
                    let session = session.clone();
                    pushes.send("sessionDelta", &SessionDelta { session, delta }).await?;
                }
                text_due = Some(Instant::now() + TEXT_EVERY);
            }
            Feed::Nothing => session_moved(&mut moves, &session, text_due).await?,
            Feed::Deleted => {
                let error = ErrorObject::new("session_deleted", "The session was deleted.");
                return Err(pushes.end(error).await);
            }
            Feed::Hidden => {
                let error = ErrorObject::new("access_revoked", "This Nexus host shows the session no more.");
                return Err(pushes.end(error).await);
            }
        }
    }
}

/// Waits until `session` has something to read, or until `text_due`: text that moved before then waits for it.
async fn session_moved(
    moves: &mut broadcast::Receiver<Moved>,
    session: &str,
    text_due: Option<Instant>,
) -> Result<(), Over> {
    loop {
        let moved = tokio::select! {
            moved = moves.recv() => moved,
            () = tokio::time::sleep_until(text_due.unwrap_or_else(Instant::now)), if text_due.is_some() => return Ok(()),
        };
        match moved {
            Ok(Moved::Session(id)) if id == session => return Ok(()),
            Ok(Moved::Text(id)) if id == session && text_due.is_none() => return Ok(()),
            Ok(Moved::Every) | Err(RecvError::Lagged(_)) => return Ok(()),
            Ok(_) => {}
            Err(RecvError::Closed) => return Err(Over),
        }
    }
}

/// Which rows of a list may have changed.
#[derive(Default)]
struct Dirty {
    every: bool,
    ids: BTreeSet<String>,
}

impl Dirty {
    fn add(&mut self, moved: Result<Moved, RecvError>) -> Result<(), Over> {
        match moved {
            Ok(Moved::Session(id)) => {
                self.ids.insert(id);
            }
            Ok(Moved::Text(_) | Moved::Projects | Moved::Clone) => {}
            Ok(Moved::Every) | Err(RecvError::Lagged(_)) => self.every = true,
            Err(RecvError::Closed) => return Err(Over),
        }
        Ok(())
    }

    fn any(&self) -> bool {
        self.every || !self.ids.is_empty()
    }
}

async fn sessions(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let opened = async {
        client.reachable()?;
        let filter = args::<ops::WatchSessions>(given)?;
        // Before the rows: a name that arrives between the two moves every row, so the list is read again.
        let unknown = client.workbench().person_unknown();
        let rows = rows(client, &filter, None).await?;
        Ok::<_, ErrorObject>((filter, rows, unknown))
    };
    let (filter, rows, mut unknown) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchSessions>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let mut shown: HashMap<String, SessionRow> = HashMap::new();
    let pages = rows.len().div_ceil(ROWS).max(1);
    let mut rows = rows.into_iter();
    for page in 1..=pages {
        let rows: Vec<SessionRow> = rows.by_ref().take(ROWS).collect();
        shown.extend(rows.iter().map(|row| (row.id.clone(), row.clone())));
        let page = SessionsChanged {
            reset: true,
            more: page < pages,
            rows,
            removed: Vec::new(),
            person_unknown: unknown,
        };
        pushes.send("sessionsChanged", &page).await?;
    }
    let every = if filter.details { DETAILS_EVERY } else { ROWS_EVERY };
    let mut sent_at: Option<Instant> = None;
    loop {
        let mut dirty = Dirty::default();
        while !dirty.any() {
            dirty.add(moves.recv().await)?;
        }
        let due = sent_at.map_or_else(Instant::now, |at| at + every);
        let wait = tokio::time::sleep_until(due);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                biased;
                moved = moves.recv() => dirty.add(moved)?,
                () = &mut wait => break,
            }
        }
        // A side chat that is gone names its session no more, so what was shown says it.
        let beside = shown.values().filter(|row| {
            let sides = row.details.iter().flat_map(|details| &details.side_chats);
            sides.into_iter().any(|side| dirty.ids.contains(&side.id))
        });
        let beside: Vec<String> = beside.map(|row| row.id.clone()).collect();
        dirty.ids.extend(beside);
        let ids = (!dirty.every).then_some(dirty.ids);
        let unknown_now = client.workbench().person_unknown();
        let now = match rows_now(client, &filter, ids.clone()).await {
            Ok(now) => now,
            Err(error) => return Err(pushes.end(error).await),
        };
        let mut pages = changes(&mut shown, now, ids.as_ref());
        // Said also with no row to go with it.
        if pages.is_empty() && unknown_now != unknown {
            pages.push(later());
        }
        unknown = unknown_now;
        for mut page in pages {
            page.person_unknown = unknown;
            pushes.send("sessionsChanged", &page).await?;
        }
        sent_at = Some(Instant::now());
    }
}

async fn rows_now(
    client: &Client,
    filter: &WatchSessionsArgs,
    ids: Option<BTreeSet<String>>,
) -> Answer<Vec<SessionRow>> {
    client.reachable()?;
    rows(client, filter, ids).await
}

/// The rows of `ids`, or every row of the list.
async fn rows(client: &Client, filter: &WatchSessionsArgs, ids: Option<BTreeSet<String>>) -> Answer<Vec<SessionRow>> {
    let (filter, place, own) = (filter.clone(), client.place.clone(), client.own_sessions());
    read(client.workbench(), move |workbench| {
        let own = own.rows(workbench, ids.as_ref(), &filter, &place)?;
        let Some(ids) = &ids else {
            return workbench.every_session_row(&filter, &place, own).map_err(failed);
        };
        let mut rows = workbench.session_rows_of(ids.iter(), &filter, &place).map_err(failed)?;
        rows.extend(own.into_iter().map(|(_, row)| row));
        Ok(rows)
    })
    .await
}

/// What a client that has `shown` misses, now that the rows of `ids` (None: every row) are `now`. `shown` then has it.
fn changes(
    shown: &mut HashMap<String, SessionRow>,
    now: Vec<SessionRow>,
    ids: Option<&BTreeSet<String>>,
) -> Vec<SessionsChanged> {
    let here: HashSet<&str> = now.iter().map(|row| row.id.as_str()).collect();
    let mut removed: Vec<String> = shown
        .keys()
        .filter(|id| ids.is_none_or(|ids| ids.contains(*id)) && !here.contains(id.as_str()))
        .cloned()
        .collect();
    removed.sort();
    for id in &removed {
        shown.remove(id);
    }
    let rows: Vec<SessionRow> = now.into_iter().filter(|row| shown.get(&row.id) != Some(row)).collect();
    shown.extend(rows.iter().map(|row| (row.id.clone(), row.clone())));
    let mut pages: Vec<SessionsChanged> = rows
        .chunks(ROWS)
        .map(|rows| SessionsChanged {
            rows: rows.to_vec(),
            ..later()
        })
        .collect();
    if !removed.is_empty() {
        match pages.first_mut() {
            Some(first) => first.removed = removed,
            None => pages.push(SessionsChanged { removed, ..later() }),
        }
    }
    pages
}

/// An empty push after the first list.
fn later() -> SessionsChanged {
    SessionsChanged {
        reset: false,
        more: false,
        rows: Vec::new(),
        removed: Vec::new(),
        person_unknown: false,
    }
}
