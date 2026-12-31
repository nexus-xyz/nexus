//! A cloud machine's start that waits until the person signs its agent in (`src/sign_in_prompt.rs`): the session asks for
//! it, the machine may sleep meanwhile, and the message reaches the agent once.

use crate::support;

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use nexus_protocol::turns::PromptKind;
use nexus_workbench::event::{
    Decision, NoticeKind, PermissionMode, SessionAgent, StoredEvent, ThreadStatus, TurnStatus, Via, WbEvent,
};
use nexus_workbench::lease::Work;
use nexus_workbench::machine_awake::MachineAwake;
use nexus_workbench::schedules::{ScheduleInput, When};
use nexus_workbench::store::Store;
use nexus_workbench::{Config, NewThread, Workbench};
use support::*;

const HOLDS_MS: i64 = 15 * 60 * 1000;

/// A cloud machine whose session waits for its person.
struct Machine {
    s: Setup,
    id: String,
}

fn cloud(config: Config) -> Config {
    let folder = config.worktrees.clone().unwrap_or_else(std::env::temp_dir);
    Config {
        resume_cut_turns: true,
        machine_awake: Some(Arc::new(MachineAwake::load(&folder.join("no-keep-awake.json")))),
        ..config
    }
}

/// The ids of the prompts that opened, and the ends that prompts had.
fn asked(events: &[StoredEvent]) -> (Vec<String>, Vec<(String, Decision)>) {
    let opened = events.iter().filter_map(|stored| match stored.event.notice_kind() {
        Some(NoticeKind::SignInWait { request_id, .. }) => Some(request_id),
        _ => None,
    });
    let ended = events.iter().filter_map(|stored| match &stored.event {
        WbEvent::ApprovalResolved {
            request_id, decision, ..
        } => Some((request_id.clone(), *decision)),
        _ => None,
    });
    (opened.collect(), ended.collect())
}

/// Starts a session, and answers once its agent's launch waits. `config`: the machine's.
async fn starts(agent: SessionAgent, config: impl FnOnce(Config) -> Config) -> Machine {
    let s = setup_with("sign-in-prompt", bounded(), false, config);
    let log = s.root.join("read").to_string_lossy().into_owned();
    s.host.extra.lock().expect("extra").insert("FAKE_READ_LOG".into(), log);
    s.host.nobody_signs_in.store(true, SeqCst);
    let new = NewThread {
        agent,
        ..new_root(&s.project, "hello there")
    };
    let workbench = s.workbench.clone();
    // Without a prompt it answers after the launch, which waits.
    nexus_task::spawn(async move { workbench.create_thread(new).await });
    let launches = || s.host.launches.lock().expect("launches").clone();
    until("the launch", || launches().len() == 1).await;
    let id = launches()[0].thread_id.clone();
    Machine { s, id }
}

impl Machine {
    async fn waits(agent: SessionAgent) -> Machine {
        let machine = starts(agent, cloud).await;
        machine
            .s
            .wait_for_event(&machine.id, |events| asked(events).0.len() == 1)
            .await;
        machine
    }

    /// The machine sleeps under `workbench`, and wakes with a host in `scope`.
    async fn sleeps(&self, workbench: &Workbench, scope: &str) -> Workbench {
        self.sleeps_and_holds(workbench, scope, Duration::from_millis(HOLDS_MS as u64))
            .await
    }

    /// [`Machine::sleeps`], and a prompt holds the machine for `sign_in_holds` from then on.
    async fn sleeps_and_holds(&self, workbench: &Workbench, scope: &str, sign_in_holds: Duration) -> Workbench {
        workbench.shutdown_machine().await;
        until_stopped(workbench, &self.id).await;
        let store = Store::open(&self.s.root.join("workbench.sqlite3")).expect("store");
        let config = cloud(Config {
            scope: scope.into(),
            sign_in_holds,
            worktrees: Some(self.s.root.join("worktrees")),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        });
        Workbench::new(store, self.s.host.clone(), config).expect("wakes")
    }

    fn launches(&self) -> usize {
        self.s.host.launches.lock().expect("launches").len()
    }

    /// How many times the agent read the message.
    fn read(&self) -> usize {
        let text = std::fs::read_to_string(self.s.root.join("read")).unwrap_or_default();
        let given = |line: &&str| !line.contains("\"method\"") || line.contains("\"turn/start\"");
        text.lines()
            .filter(given)
            .filter(|line| line.contains("hello there"))
            .count()
    }

    async fn end(self, workbench: Workbench) {
        workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

fn events(workbench: &Workbench, id: &str) -> Vec<StoredEvent> {
    workbench.events(id, 0).expect("events")
}

#[tokio::test]
async fn a_start_that_waits_for_its_person_shows_a_prompt_and_stays_a_start() {
    let machine = Machine::waits(SessionAgent::Codex).await;
    let (workbench, id) = (&machine.s.workbench, &machine.id);
    let prompts = workbench.open_prompts(id).expect("prompts");
    assert_eq!(prompts.len(), 1);
    let prompt = &prompts[0];
    assert_eq!(
        (&prompt.kind, prompt.agent.as_deref(), prompt.options.len()),
        (&PromptKind::SignIn, Some("codex"), 0)
    );
    assert_eq!(prompt.summary, "Sign in to ChatGPT to start this session.");
    assert!(prompt.request_id.starts_with("signin_turn_"), "{}", prompt.request_id);
    assert_eq!(thread(workbench, id).status, ThreadStatus::Starting);
    let begun = |stored: &StoredEvent| matches!(stored.event, WbEvent::TurnStart { .. });
    assert!(events(workbench, id).iter().any(begun), "its turn runs");
    assert!(turn_ends(&events(workbench, id)).is_empty());

    // It holds the machine for a while, and not for good.
    let lease = workbench.lease();
    let claim = lease
        .claims()
        .iter()
        .find(|claim| claim.thread == *id)
        .expect("a claim");
    assert_eq!(claim.work, Work::Turn);
    let until = claim.until.expect("an end");
    assert!((lease.now()..=lease.now() + HOLDS_MS).contains(&until), "{until}");
    assert!(lease.held());

    // Nothing answers it but the sign-in.
    let answer = workbench.approve(id, &prompt.request_id, Decision::Allow, None, None, None);
    assert!(answer.is_err());
    assert!(asked(&events(workbench, id)).1.is_empty());
    let workbench = workbench.clone();
    machine.end(workbench).await;
}

/// The machine sleeps twice while nobody signs in, and then somebody does. The agent gets the message once, under the one
/// prompt that was there all along.
#[tokio::test]
async fn a_start_goes_on_after_the_machine_slept_and_asks_no_second_time() {
    for agent in [SessionAgent::Claude, SessionAgent::Codex] {
        let machine = Machine::waits(agent).await;
        let id = &machine.id;
        let request = asked(&events(&machine.s.workbench, id)).0.remove(0);

        let again = machine.sleeps(&machine.s.workbench, "gw|org").await;
        until("the second launch", || machine.launches() == 2).await;
        assert_eq!(again.open_prompts(id).expect("prompts").len(), 1, "{agent:?}");
        assert!(
            again.lease().held(),
            "{agent:?}: the person has just come back, so it waits for them again"
        );

        machine.s.host.nobody_signs_in.store(false, SeqCst);
        let last = machine.sleeps(&again, "gw|org").await;
        until("the turn's end", || {
            turn_ends(&events(&last, id)).last() == Some(&TurnStatus::Completed)
        })
        .await;
        let log = events(&last, id);
        assert_eq!(
            asked(&log),
            (vec![request.clone()], vec![(request, Decision::Allow)]),
            "{agent:?}: {log:#?}"
        );
        assert_eq!(
            turn_ends(&log),
            [TurnStatus::Interrupted, TurnStatus::Interrupted, TurnStatus::Completed],
            "{agent:?}"
        );
        assert_eq!((machine.read(), machine.launches()), (1, 3), "{agent:?}");
        let mine = |stored: &&StoredEvent| matches!(stored.event, WbEvent::User { .. });
        assert_eq!(log.iter().filter(mine).count(), 1, "{agent:?}");
        machine.end(last).await;
    }
}

/// A run every `minutes`, saved now.
fn schedules(s: &Setup, workbench: &Workbench, minutes: u32) {
    let input = ScheduleInput {
        project_id: s.project.clone(),
        title: Some("Triage".into()),
        prompt: "Triage the new issues".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Subscription,
        worktree: true,
        repo: None,
        when: When::Interval { minutes },
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    };
    let saved = workbench.save_schedule(None, input, None).expect("a schedule");
    assert!(saved.schedule.next_run_at.is_some());
}

/// Schedules wake a machine again and again. The prompt of one that woke for a run holds it no longer than its first time;
/// one that somebody woke has the whole time again, also when a schedule is hours away.
#[tokio::test]
async fn a_wake_for_a_scheduled_run_gives_the_prompt_no_new_time() {
    let brief = Duration::from_secs(5);
    for (minutes, fresh) in [(10, false), (600, true)] {
        let machine = Machine::waits(SessionAgent::Codex).await;
        let (id, workbench) = (&machine.id, &machine.s.workbench);
        schedules(&machine.s, workbench, minutes);
        let log = events(workbench, id);
        let opened = log
            .iter()
            .find(|stored| matches!(stored.event.notice_kind(), Some(NoticeKind::SignInWait { .. })))
            .expect("the prompt")
            .at;
        // The two times are apart.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let slept = nexus_workbench::now_ms();
        let again = machine.sleeps_and_holds(workbench, "gw|org", brief).await;
        until("the second launch", || machine.launches() == 2).await;
        let lease = again.lease();
        let claim = lease
            .claims()
            .iter()
            .find(|claim| claim.thread == *id && claim.work == Work::Turn)
            .expect("the start");
        let until = claim.until.expect("an end");
        let brief = brief.as_millis() as i64;
        if fresh {
            assert!(until >= slept + brief, "somebody is there: {until} {slept}");
        } else {
            assert_eq!(until, opened + brief, "the run is why it woke");
        }
        machine.end(again).await;
    }
}

/// The app stops a cloud session's turn with `wb_interrupt`, and ends the agent with `wb_stop`: each ends the wait. Until
/// then the turn runs, so the app can offer it.
#[tokio::test]
async fn a_stop_closes_the_prompt_awake_or_asleep() {
    type Stops = fn(&Workbench, &str) -> nexus_workbench::Result<()>;
    for stop in [Workbench::stop as Stops, Workbench::interrupt] {
        let awake = Machine::waits(SessionAgent::Codex).await;
        let workbench = awake.s.workbench.clone();
        stop(&workbench, &awake.id).expect("stopped");
        until_stopped(&workbench, &awake.id).await;
        let (opened, ended) = asked(&events(&workbench, &awake.id));
        assert_eq!(ended, [(opened[0].clone(), Decision::Expired)]);
        awake.end(workbench).await;

        // The host is up again, and does not know its person yet: nothing goes on, and the Stop comes first.
        let asleep = Machine::waits(SessionAgent::Codex).await;
        let id = asleep.id.clone();
        let again = asleep.sleeps(&asleep.s.workbench, "local").await;
        again.set_scope("gw|org");
        again.hold_cut_turns();
        assert!(asked(&events(&again, &id)).1.is_empty(), "a sleep closes nothing");
        stop(&again, &id).expect("stopped");
        let (opened, ended) = asked(&events(&again, &id));
        assert_eq!(ended, [(opened[0].clone(), Decision::Expired)]);
        again.resume_cut_turns();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!((asleep.launches(), asleep.read()), (1, 0));
        asleep.end(again).await;
    }
}

/// On the person's own computer the wait keeps its limit, and nothing new shows.
#[tokio::test]
async fn only_a_cloud_machines_session_asks() {
    let machine = starts(SessionAgent::Codex, |config| config).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let workbench = machine.s.workbench.clone();
    assert_eq!(asked(&events(&workbench, &machine.id)).0, [] as [String; 0]);
    let lease = workbench.lease();
    assert!(lease.claims().iter().all(|claim| claim.until.is_none()));
    machine.end(workbench).await;
}
