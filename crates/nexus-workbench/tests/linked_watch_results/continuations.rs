use super::*;
use nexus_workbench::Workbench;
use nexus_workbench::linked::results::RESULTS_HEADER;

async fn idle_lead(s: &Setup) -> ThreadSummary {
    root(
        s,
        NewThread {
            permission_mode: PermissionMode::BypassPermissions,
            ..new_root(&s.project, "Lead")
        },
    )
    .await
}

fn batches(wb: &Workbench, lead: &str) -> Vec<String> {
    users(&wb.events(lead, 0).expect("lead events"))
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| text.starts_with(RESULTS_HEADER))
        .collect()
}

async fn watch_exit(s: &Setup, child: &str, request: &str, turn: usize) -> String {
    let gate = s.root.join(request);
    let command = watched_gate(s, child, request, &gate).await;
    open(&gate);
    wait_for(&s.workbench, child, |events| watch_notices(events).len() == turn).await;
    command
}

async fn steered_watches(name: &str, brief: &str, count: usize) {
    let s = linked_setup(name);
    let lead = idle_lead(&s).await;
    let child = start(&s, &lead.id, SessionAgent::Claude, "Runner", brief).await;
    wait_for(&s.workbench, &child.id, |events| !texts(events).is_empty()).await;

    let mut commands = Vec::new();
    for index in 0..count {
        commands.push(watch_exit(&s, &child.id, &format!("watch-{index}"), index + 1).await);
    }

    for index in 0..count {
        wait_for(&s.workbench, &child.id, |events| turn_ends(events).len() == index + 1).await;
        let listed = s.workbench.list_children(&lead.id).expect("list children");
        let status = listed
            .sessions
            .iter()
            .find(|row| row.session_id == child.id)
            .expect("child");
        assert!(!status.has_result, "{status:?}");
        assert!(batches(&s.workbench, &lead.id).is_empty());
        if index == 0 {
            let error = s.workbench.compact(&child.id, None).await.expect_err("hold compaction");
            assert!(error.contains("queued work"), "{error}");
        }
        open(&s.root.join("memory").join(format!("watch-answer-{index}")));
    }

    wait_for(&s.workbench, &lead.id, |events| turn_ends(events).len() == 2).await;
    let end = last_end(&s, &child.id);
    let result = batches(&s.workbench, &lead.id);
    let [batch] = result.as_slice() else {
        panic!("expected one batch: {result:?}");
    };
    assert!(batch.contains(&format!("seq=\"{end}\"")), "{batch}");
    let mut previous = batch.find("Message 1 of this session.").expect("first answer");
    for command in commands {
        let answer = batch.find(&command).expect("watch answer");
        assert!(previous < answer, "{batch}");
        previous = answer;
    }
    cross::done(s).await;
}

#[tokio::test]
async fn a_steered_watch_holds_the_first_answer_until_its_own_turn_ends() {
    steered_watches("steered-watch", "slow nostep watch-probe", 1).await;
}

#[tokio::test]
async fn two_steered_watches_hold_all_three_answers() {
    steered_watches("steered-watch-pair", "slow nostep watch-probe watch-pair", 2).await;
}

#[tokio::test]
async fn an_echo_in_the_open_turn_releases_the_hold() {
    let s = linked_setup("watch-echo");
    let lead = idle_lead(&s).await;
    let child = start(&s, &lead.id, SessionAgent::Claude, "Runner", "slow mid-turn").await;
    wait_for(&s.workbench, &child.id, |events| !texts(events).is_empty()).await;

    let command = watch_exit(&s, &child.id, "watch-echo", 1).await;
    wait_for(&s.workbench, &lead.id, |events| turn_ends(events).len() == 2).await;
    let result = batches(&s.workbench, &lead.id);
    assert_eq!(result.len(), 1, "{result:?}");
    assert!(result[0].contains("Heard mid-turn:"), "{result:?}");
    assert!(result[0].contains(&command), "{result:?}");
    assert_eq!(
        turn_end_seqs(&s.workbench.events(&child.id, 0).expect("events")).len(),
        1
    );
    watch_exit(&s, &child.id, "after-echo", 2).await;
    confirm_result(&s, &lead.id, &child.id, 3).await;
    cross::done(s).await;
}

async fn confirm_result(s: &Setup, lead: &str, child: &str, finishes: usize) {
    wait_for(&s.workbench, lead, |events| turn_ends(events).len() == finishes).await;
    until("parent read the result", || !has_result(&s.workbench, lead, child)).await;
}

#[tokio::test]
async fn a_parent_message_and_a_later_watch_each_send_their_own_result() {
    let s = linked_setup("watch-after-delivery");
    let lead = idle_lead(&s).await;
    let child = finished_child(&s, &lead.id, child(SessionAgent::Claude, "Build")).await;
    confirm_result(&s, &lead.id, &child.id, 2).await;

    s.workbench
        .message_session(&lead.id, &child.id, "Check the build again")
        .await
        .expect("parent asks");
    confirm_result(&s, &lead.id, &child.id, 3).await;
    let parent_end = last_end(&s, &child.id);
    let result = batches(&s.workbench, &lead.id);
    assert_eq!(result.len(), 2, "{result:?}");
    assert!(result[1].contains(&format!("seq=\"{parent_end}\"")), "{result:?}");
    assert!(
        result[1].contains(">Message 2 of this session.</nexus-session-result>"),
        "{result:?}"
    );

    watch_exit(&s, &child.id, "watch-result", 1).await;
    confirm_result(&s, &lead.id, &child.id, 4).await;
    let watch_end = last_end(&s, &child.id);
    let result = batches(&s.workbench, &lead.id);
    assert_eq!(result.len(), 3, "{result:?}");
    assert!(watch_end > parent_end);
    assert!(result[2].contains(&format!("seq=\"{watch_end}\"")), "{result:?}");
    assert!(
        result[2].contains(">Message 3 of this session.</nexus-session-result>"),
        "{result:?}"
    );
    cross::done(s).await;
}

#[tokio::test]
async fn compaction_a_scheduled_wake_and_a_person_turn_break_the_watch_chain() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Barrier {
        Compaction,
        Wake,
        Person,
    }
    for barrier in [Barrier::Compaction, Barrier::Wake, Barrier::Person] {
        let s = setup_with(&format!("watch-barrier-{barrier:?}"), bounded(), true, |mut config| {
            config.terminal = true;
            config.wake_timing.delays.0 = Duration::ZERO;
            config
        });
        let lead = idle_lead(&s).await;
        s.host
            .extra
            .lock()
            .expect("fake environment")
            .insert("FAKE_CLAUDE_WAKE_SECONDS".into(), "0".into());
        let first_prompt = if barrier == Barrier::Wake {
            "wakeup autoturn"
        } else {
            "Build"
        };
        let child = finished_child(&s, &lead.id, child(SessionAgent::Claude, first_prompt)).await;
        confirm_result(&s, &lead.id, &child.id, 2).await;
        watch_exit(&s, &child.id, "before-barrier", 1).await;
        confirm_result(&s, &lead.id, &child.id, 3).await;

        match barrier {
            Barrier::Compaction => s.workbench.compact(&child.id, None).await.expect("compact"),
            Barrier::Person => s.workbench.send(&child.id, "Direct question").await.expect("send"),
            Barrier::Wake => {
                let store = nexus_workbench::store::Store::open(&s.root.join("workbench.sqlite3")).expect("store");
                let native = store.thread(&child.id).expect("read child").expect("child").native_id;
                let wake = thread(&s.workbench, &child.id).wake.expect("scheduled wake");
                until("wake is due", || nexus_workbench::now_ms() >= wake.at).await;
                open(&s.root.join("memory").join(format!("automatic-{native}")));
                open(&s.root.join("memory").join(format!("finish-automatic-{native}")));
            }
        }
        wait_for(&s.workbench, &child.id, |events| turn_ends(events).len() == 3).await;
        assert!(!has_result(&s.workbench, &lead.id, &child.id), "{barrier:?}");
        watch_exit(&s, &child.id, "after-barrier", 2).await;
        wait_for(&s.workbench, &child.id, |events| turn_ends(events).len() == 4).await;

        s.workbench.reap_idle();
        assert!(!has_result(&s.workbench, &lead.id, &child.id), "{barrier:?}");
        assert_eq!(batches(&s.workbench, &lead.id).len(), 2, "{barrier:?}");
        cross::done(s).await;
    }
}

#[tokio::test]
async fn reopening_resumes_an_armed_parent_for_a_second_watch_result() {
    let s = setup_with("watch-reopen", bounded(), true, |config| Config {
        terminal: true,
        idle_after: Duration::from_millis(100),
        ..config
    });
    let lead = idle_lead(&s).await;
    let child = finished_child(
        &s,
        &lead.id,
        StartChild {
            title: Some("Runner".into()),
            ..child(SessionAgent::Claude, "Build wakeup")
        },
    )
    .await;
    confirm_result(&s, &lead.id, &child.id, 2).await;
    let gate = gate(&s);
    watched_gate(&s, &child.id, "watch-reopen", &gate).await;
    until("parent is reaped", || {
        s.workbench.reap_idle();
        !s.workbench.is_live(&lead.id)
    })
    .await;
    assert!(s.workbench.is_live(&child.id));
    let prior_end = last_end(&s, &lead.id);
    s.host
        .extra
        .lock()
        .expect("fake environment")
        .insert("FAKE_CLAUDE_INIT_ONLY".into(), "1".into());

    open(&gate);
    wait_for(&s.workbench, &child.id, |events| turn_ends(events).len() == 2).await;
    assert!(has_result(&s.workbench, &lead.id, &child.id));
    wait_for(&s.workbench, &lead.id, |events| {
        events.iter().any(|row| {
            row.seq > prior_end
                && matches!(&row.event, WbEvent::Connection { connection } if connection.native_id.is_some())
        })
    })
    .await;
    s.workbench.shutdown().await;
    s.host
        .extra
        .lock()
        .expect("fake environment")
        .remove("FAKE_CLAUDE_INIT_ONLY");

    let reopened = reopen(&s, bounded());
    reopened.reap_idle();
    wait_for(&reopened, &lead.id, |events| turn_ends(events).len() == 4).await;
    let result = batches(&reopened, &lead.id);
    assert!(
        result
            .last()
            .expect("resumed batch")
            .contains("Message 2 of this session."),
        "{result:?}"
    );
    until("reopened parent read the result", || {
        !has_result(&reopened, &lead.id, &child.id)
    })
    .await;
    reopened.shutdown().await;
    cross::done(s).await;
}
