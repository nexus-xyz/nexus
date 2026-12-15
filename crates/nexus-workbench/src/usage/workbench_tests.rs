use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use futures::future::BoxFuture;
use tokio::sync::Semaphore;

use super::*;
use crate::plans::Limit;
use crate::usage::report::{Reason, Status};
use crate::{Config, Host, Launch, LaunchRequest, ProcessEnd, Store};

struct TestHost {
    reads: AtomicUsize,
    started: Semaphore,
    replies: Arc<Semaphore>,
    used: AtomicUsize,
    empty: AtomicBool,
    panics: AtomicBool,
}

impl Host for TestHost {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        panic!("the usage report must not launch a session")
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("the usage report must not end a session")
    }
    fn price(&self, _: &str, _: &crate::Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
    fn plans(&self) -> BoxFuture<'static, Vec<PlanUsage>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.started.add_permits(1);
        assert!(!self.panics.load(Ordering::SeqCst), "private fake host failure");
        let empty = self.empty.load(Ordering::SeqCst);
        let used = self.used.load(Ordering::SeqCst);
        let replies = self.replies.clone();
        Box::pin(async move {
            replies.acquire().await.expect("the fake host can reply").forget();
            if empty {
                return vec![];
            }
            vec![PlanUsage {
                signed_in: true,
                limits: vec![Limit {
                    label: "Session".into(),
                    models: vec![],
                    used_percent: used as f64,
                    resets_at: Some(crate::now_ms() + 3_600_000),
                }],
                ..PlanUsage::signed_out(SessionAgent::Codex, None)
            }]
        })
    }
}

fn workbench() -> (Workbench, Arc<TestHost>) {
    let host = Arc::new(TestHost {
        reads: AtomicUsize::new(0),
        started: Semaphore::new(0),
        replies: Arc::new(Semaphore::new(0)),
        used: AtomicUsize::new(100),
        empty: AtomicBool::new(false),
        panics: AtomicBool::new(false),
    });
    let workbench = Workbench::attach(
        Store::in_memory().expect("open the test store"),
        host.clone(),
        Config::default(),
    )
    .expect("attach a test workbench");
    (workbench, host)
}

#[tokio::test(start_paused = true)]
async fn an_empty_host_read_keeps_the_login_list_and_counts_toward_the_cooldown() {
    let (workbench, host) = workbench();
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    tokio::time::advance(REPORT_COOLDOWN).await;
    host.empty.store(true, Ordering::SeqCst);
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    assert_eq!(host.reads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_hung_host_times_out_once_for_all_waiters_and_keeps_cached_usage() {
    let (workbench, host) = workbench();
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    tokio::time::advance(REPORT_COOLDOWN).await;
    let before = Instant::now();
    let report = || workbench.usage_report(Some(SessionAgent::Codex), None, None);
    let (first, second) = tokio::time::timeout(Duration::from_secs(31), async { tokio::join!(report(), report()) })
        .await
        .expect("reports return within their deadline");
    assert_eq!(before.elapsed(), Duration::from_secs(30));
    for report in [first, second, report().await] {
        let row = &report.expect("report cached usage").agents[0];
        assert_eq!(row.status, Status::Exhausted);
        assert!(row.note.as_deref().unwrap_or_default().contains("timed out"));
    }
    assert_eq!(host.reads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_panicking_host_records_one_attempt_without_exposing_the_panic() {
    let (workbench, host) = workbench();
    host.panics.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        let report = workbench
            .usage_report(Some(SessionAgent::Codex), None, None)
            .await
            .expect("report known usage");
        assert_eq!(report.agents[0].status, Status::Unknown(Reason::NotRead));
        let json = serde_json::to_string(&report).expect("serialize the report");
        assert!(json.contains("usage read failed"));
        assert!(!json.contains("private fake host failure"));
    }
    assert_eq!(host.reads.load(Ordering::SeqCst), 1);
}

fn reading(agent: SessionAgent, label: &str, used: f64, at: Option<i64>) -> PlanUsage {
    PlanUsage {
        signed_in: true,
        fetched_at: at,
        limits: vec![Limit {
            label: label.into(),
            models: vec![],
            used_percent: used,
            resets_at: None,
        }],
        ..PlanUsage::signed_out(agent, None)
    }
}

#[test]
fn overlapping_completions_feed_the_book_and_the_last_nonempty_batch_owns_the_list() {
    let usage = Usage::default();
    let earlier = std::time::Instant::now();
    let later = std::time::Instant::now();
    usage.accept(
        &[
            reading(SessionAgent::Claude, "Weekly", 90., Some(200)),
            reading(SessionAgent::Antigravity, "Weekly", 10., None),
        ],
        later,
    );
    let mut both = reading(SessionAgent::Claude, "Session", 10., Some(100));
    both.limits.push(Limit {
        label: "Weekly".into(),
        ..both.limits[0].clone()
    });
    usage.accept(&[both], earlier);
    let state = usage.state();
    let readings = state.book.readings(&state.plans);
    assert_eq!(readings.len(), 1);
    assert_eq!(
        readings[0]
            .limits
            .iter()
            .map(|read| read.limit.used_percent)
            .collect::<Vec<_>>(),
        [10., 90.]
    );
}

#[test]
fn reset_keeps_later_session_and_undated_probe_evidence_for_that_login() {
    let usage = Usage::default();
    let before = std::time::Instant::now();
    usage.accept(&[reading(SessionAgent::Codex, "Session", 100., None)], before);
    let boundary = ResetBoundary::capture();
    let after = std::time::Instant::now();
    usage.accept(&[reading(SessionAgent::Codex, "Session", 5., None)], after);
    let weekly = reading(SessionAgent::Codex, "Weekly", 10., None).limits;
    usage.state().book.reported(&PlanReport {
        agent: SessionAgent::Codex,
        account: None,
        at: boundary.at + 1,
        limits: weekly,
        snapshot: None,
    });
    usage.forget(SessionAgent::Codex, None, boundary);
    let state = usage.state();
    let readings = state.book.readings(&state.plans);
    assert_eq!(
        readings[0]
            .limits
            .iter()
            .map(|read| read.limit.used_percent)
            .collect::<Vec<_>>(),
        [5., 10.]
    );
}

#[test]
fn a_reset_drops_older_evidence_for_just_that_login_in_an_inflight_batch() {
    let usage = Usage::default();
    let started = std::time::Instant::now();
    let boundary = ResetBoundary::capture();
    usage.forget(SessionAgent::Codex, None, boundary);
    let mut extra = reading(SessionAgent::Codex, "Session", 20., None);
    extra.account = Some("a_1".into());
    usage.accept(&[reading(SessionAgent::Codex, "Session", 100., None), extra], started);
    let state = usage.state();
    let readings = state.book.readings(&state.plans);
    assert!(readings[0].limits.is_empty());
    assert_eq!(readings[1].limits[0].limit.used_percent, 20.);
}

#[tokio::test(start_paused = true)]
async fn active_uses_rotation_for_the_requested_model() {
    let (workbench, host) = workbench();
    let mut own = reading(SessionAgent::Claude, "Weekly · Fable", 100., None);
    own.limits.push(Limit {
        label: "Weekly".into(),
        models: vec![],
        used_percent: 5.,
        resets_at: None,
    });
    let mut extra = reading(SessionAgent::Claude, "Weekly · Fable", 10., None);
    extra.account = Some("a_1".into());
    let plans = [own, extra];
    workbench.checked_plans(&plans);
    workbench.inner.usage.accept(&plans, std::time::Instant::now());
    for (model, active) in [("claude-fable-5-2", "a_1"), ("claude-opus-5-5", "own")] {
        let report = workbench
            .usage_report(Some(SessionAgent::Claude), Some(model), None)
            .await
            .expect("report known usage");
        assert_eq!(
            report
                .agents
                .iter()
                .find(|row| row.active)
                .expect("an active account")
                .account,
            active
        );
    }
    assert_eq!(host.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn a_refusal_keeps_its_reset_when_rotation_offers_an_alternate_account() {
    use crate::driver::{Out, Protocol, Say};

    struct Silent;
    impl Protocol for Silent {
        fn open(&mut self) -> Vec<Out> {
            vec![]
        }
        fn say(&mut self, _: Say) -> Vec<Out> {
            vec![]
        }
        fn read(&mut self, _: &str) -> Vec<Out> {
            vec![]
        }
    }

    let (workbench, _) = workbench();
    let resets_at = crate::now_ms() + 3_600_000;
    let mut thread = crate::store::test_record("t_refused", &workbench.config().scope);
    thread.summary.agent = SessionAgent::Claude;
    thread.summary.via = Via::Subscription;
    thread.summary.model = Some("claude-fable-5-2".into());
    workbench
        .store()
        .insert_thread(&thread)
        .expect("save the refused thread");
    let (live, _) = crate::test_live::test_live(Silent);
    workbench
        .inner
        .live
        .lock()
        .expect("access the live producer registry")
        .insert(thread.summary.id.clone(), live.clone());
    let mut own = reading(SessionAgent::Claude, "Weekly", 65., None);
    own.limits[0].resets_at = Some(resets_at);
    let mut extra = reading(SessionAgent::Claude, "Weekly", 5., None);
    extra.account = Some("a_1".into());
    let plans = [own, extra];
    workbench.checked_plans(&plans);
    workbench.inner.usage.accept(&plans, std::time::Instant::now());
    workbench
        .handle(
            &thread.summary.id,
            &live,
            Out::RateLimit {
                session: None,
                weekly: None,
                session_resets: None,
                weekly_resets: None,
                refused: true,
                resets_at: Some(resets_at),
            },
        )
        .expect("handle the rate-limit refusal");
    assert_eq!(
        workbench
            .limit_stop(&thread.summary.id, Some(resets_at))
            .expect("compute the existing rotation stop")
            .resets_at,
        None
    );
    let report = workbench
        .usage_report(Some(SessionAgent::Claude), Some("claude-fable-5-2"), None)
        .await
        .expect("report the refusal");
    assert_eq!(report.agents[0].status, Status::Exhausted);
    assert_eq!(
        report.agents[0].resets_at.expect("a retained reset").timestamp_millis(),
        resets_at
    );
    assert_eq!(report.agents[1].status, Status::Ok);
}

async fn codex(workbench: &Workbench) -> Status {
    workbench
        .usage_report(Some(SessionAgent::Codex), None, None)
        .await
        .expect("read Codex usage")
        .agents[0]
        .status
}

#[tokio::test(start_paused = true)]
async fn concurrent_reports_share_one_host_read_and_all_filters_share_the_cooldown() {
    let (workbench, host) = workbench();
    let first = tokio::spawn({
        let wb = workbench.clone();
        async move { codex(&wb).await }
    });
    let second = tokio::spawn({
        let wb = workbench.clone();
        async move {
            wb.usage_report(Some(SessionAgent::Claude), Some("opus"), None)
                .await
                .expect("read Claude usage")
        }
    });
    host.started.acquire().await.expect("the first probe starts").forget();
    assert_eq!(host.reads.load(Ordering::SeqCst), 1);
    assert!(!first.is_finished());
    assert!(!second.is_finished());

    host.replies.add_permits(1);
    assert_eq!(first.await.expect("join the first reader"), Status::Exhausted);
    assert_eq!(
        second.await.expect("join the second reader").agents[0].status,
        Status::Unknown(Reason::NotRead)
    );
    tokio::time::advance(REPORT_COOLDOWN - Duration::from_secs(1)).await;
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    assert_eq!(host.reads.load(Ordering::SeqCst), 1);

    tokio::time::advance(Duration::from_secs(1)).await;
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);
    assert_eq!(host.reads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn reset_drops_the_old_window_and_discards_a_pre_reset_read_in_flight() {
    let (workbench, host) = workbench();
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);

    let rotation = tokio::spawn({
        let wb = workbench.clone();
        async move { wb.read_plans_for_rotation().await }
    });
    host.started
        .acquire_many(2)
        .await
        .expect("the first report and the rotation probe start")
        .forget();
    assert_eq!(host.reads.load(Ordering::SeqCst), 2);
    workbench.forget_plan_usage(SessionAgent::Codex, None);
    host.replies.add_permits(1);
    assert_eq!(
        rotation.await.expect("join the rotation reader")[0].limits[0].used_percent,
        100.0
    );
    assert_eq!(codex(&workbench).await, Status::Unknown(Reason::NotRead));
    assert_eq!(host.reads.load(Ordering::SeqCst), 2);

    tokio::time::advance(REPORT_COOLDOWN).await;
    host.used.store(5, Ordering::SeqCst);
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Ok);
    assert_eq!(host.reads.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn a_reset_ends_the_old_stop_and_a_later_refusal_can_stop_the_login_again() {
    use crate::event::{LimitStop, ThreadStatus, TurnStatus, WbEvent};

    let (workbench, host) = workbench();
    let at = crate::now_ms();
    let mut thread = crate::store::test_record("t_stopped", &workbench.config().scope);
    thread.summary.agent = SessionAgent::Codex;
    thread.summary.via = Via::Subscription;
    thread.summary.status = ThreadStatus::Error;
    thread.summary.limited = Some(LimitStop {
        resets_at: Some(at + 3_600_000),
        scheduled: false,
    });
    let id = &thread.summary.id;
    let turn = |turn_id: &str| WbEvent::TurnEnd {
        turn_id: turn_id.into(),
        status: TurnStatus::Error,
        cost_usd: None,
        duration_ms: 1000,
        error: None,
        cursor: None,
    };
    {
        let store = workbench.store();
        store.insert_thread(&thread).expect("save the stopped session");
        store
            .append(id, at - 1_000, &turn("old"))
            .expect("save an old refused turn");
    }
    host.used.store(5, Ordering::SeqCst);
    host.replies.add_permits(1);
    assert_eq!(codex(&workbench).await, Status::Exhausted);

    workbench.forget_plan_usage(SessionAgent::Codex, None);
    assert_eq!(codex(&workbench).await, Status::Unknown(Reason::NotRead));
    workbench
        .store()
        .append(id, crate::now_ms() + 1, &turn("new"))
        .expect("save a refusal after the reset");
    assert_eq!(codex(&workbench).await, Status::Exhausted);
}
