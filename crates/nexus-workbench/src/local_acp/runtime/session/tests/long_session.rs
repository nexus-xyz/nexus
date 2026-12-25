//! An app that opens a session on the person's own agent, or that shows its row, reads as much of a long session as of a
//! short one.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use nexus_protocol::args::GetSessionAnswer;
use nexus_protocol::rows::{Place, PlaceKind};
use nexus_protocol::session::SessionLive;
use nexus_protocol::turns::OpenPrompt;
use rusqlite::Connection;

use super::*;
use crate::open_prompts;
use crate::session_feed::Feed;
use crate::session_log::Log as _;
use crate::session_rows::current_turn;

fn head(wb: &Workbench, id: &str) -> u64 {
    let head = wb
        .custom_acp_history()
        .with_owner(|store, _, scope| store.custom_log(&scope, id)?.head());
    head.expect("the head").unsigned_abs()
}

/// The live state for an app that has every event. The agent's own process can write one more after the head was read:
/// the app then gets that event first.
fn live_state(wb: &Workbench, id: &str) -> SessionLive {
    let feed = wb.custom_acp_history().feed_session(id, head(wb, id));
    let (mut feed, _) = feed.expect("a read").expect("a session");
    loop {
        match feed.next(wb, true).expect("a read") {
            Feed::Events(_) => {}
            Feed::Live(live) => return *live,
            other => panic!("not the live state: {other:?}"),
        }
    }
}

fn now(wb: &Workbench, id: &str) -> GetSessionAnswer {
    let here = Place {
        kind: PlaceKind::Local,
        machine: None,
        name: None,
        online: None,
    };
    let now = wb.custom_acp_history().session_now(id, &here, &HashMap::new());
    now.expect("a read").expect("a session")
}

/// What `read` costs SQLite, in steps of its machine. It is the same on every computer, however busy.
fn steps(wb: &Workbench, read: impl Fn()) -> u64 {
    // The reads come first, so that the steps have no preparation of a statement in them.
    read();
    let steps = Arc::new(AtomicU64::new(0));
    let count = |db: &mut Connection, counter: Option<Arc<AtomicU64>>| {
        let set = match counter {
            Some(steps) => db.progress_handler(1, Some(move || steps.fetch_add(1, Ordering::Relaxed) == u64::MAX)),
            None => db.progress_handler(0, None::<fn() -> bool>),
        };
        set.expect("a counter");
    };
    let everywhere = |counter: Option<Arc<AtomicU64>>| {
        count(wb.store().db_mut(), counter.clone());
        for db in wb.reader().idle_dbs().iter_mut() {
            count(db, counter.clone());
        }
    };
    everywhere(Some(steps.clone()));
    read();
    everywhere(None);
    steps.load(Ordering::Relaxed)
}

/// `rows` pieces of text at the end of the log, as if the agent wrote them in the turn that runs.
fn writes(wb: &Workbench, id: &str, rows: usize) {
    let mut store = wb.store();
    let write = store.db_mut().execute(
        r#"with recursive n(i) as (select 1 union all select i + 1 from n where i < ?2)
           insert into custom_events (thread_id, seq, at, body)
           select ?1, (select max(seq) from custom_events where thread_id = ?1) + i, 1,
                  '{"kind":"text","id":"m_' || i || '","text":"word","parent":null}' from n"#,
        rusqlite::params![id, i64::try_from(rows).expect("a count")],
    );
    assert_eq!(write.expect("the rows"), rows);
}

#[runtime_test(flavor = "multi_thread", worker_threads = 2)]
async fn cost(rows: usize) -> (u64, u64) {
    let fixture = Fixture::new();
    fixture.approve(false);
    let wb = fixture.workbench();
    let mut process = fixture.fresh(&wb).await;
    ready(&mut process).await;
    process.prompt("missing".into()).expect("a turn that asks");
    let request = ask(&mut process).await;
    let id = process.id().to_owned();
    writes(&wb, &id, rows);
    let started = std::time::Instant::now();
    let live = live_state(&wb, &id);
    let took = started.elapsed();
    assert_eq!(live.prompts.len(), 1);
    assert_eq!(live.prompts[0].request_id, request);
    assert!(live.turn.is_some());
    let feed = steps(&wb, || drop(live_state(&wb, &id)));
    let row = steps(&wb, || drop(now(&wb, &id)));
    println!("own agent, {rows} rows: {feed} steps for the live state ({took:?}), {row} for the row");
    process.stop().await.expect("stop the peer");
    (feed, row)
}

#[test]
fn a_long_session_on_an_own_agent_reads_as_a_short_one() {
    assert_eq!(cost(11_200), cost(20));
}

/// What the process remembers is what a search of the log finds.
fn fits_the_log(wb: &Workbench, id: &str) -> (Vec<OpenPrompt>, bool) {
    let logged = wb.custom_acp_history().with_owner(|store, _, scope| {
        let log = store.custom_log(&scope, id)?;
        Ok((open_prompts::read(&log, true)?, current_turn(&log)?))
    });
    let (prompts, turn) = logged.expect("the log");
    let live = live_state(wb, id);
    assert_eq!((&live.prompts, &live.turn), (&prompts, &turn));
    let now = now(wb, id);
    assert_eq!((&now.prompts, &now.turn), (&prompts, &turn));
    assert_eq!(now.row.open_prompts as usize, prompts.len());
    (prompts, turn.is_some())
}

#[runtime_test(flavor = "multi_thread", worker_threads = 2)]
async fn follow_two_turns() {
    let fixture = Fixture::new();
    fixture.approve(false);
    let wb = fixture.workbench();
    let mut process = fixture.fresh(&wb).await;
    ready(&mut process).await;
    let id = process.id().to_owned();
    assert_eq!(fits_the_log(&wb, &id), (Vec::new(), false));
    for allow in [true, false] {
        process.prompt("missing".into()).expect("a turn that asks");
        let request = ask(&mut process).await;
        let (prompts, works) = fits_the_log(&wb, &id);
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].request_id, request);
        assert!(works);
        process.decide(request, allow).expect("an answer");
        turn(&mut process, TurnStatus::Completed).await;
        assert_eq!(fits_the_log(&wb, &id), (Vec::new(), false));
    }
    process.stop().await.expect("stop the peer");
    assert_eq!(fits_the_log(&wb, &id), (Vec::new(), false));
}

#[test]
fn the_live_state_of_an_own_agents_session_is_what_its_log_says() {
    follow_two_turns();
}
