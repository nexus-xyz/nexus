//! An answer to a question that the machine's stop closed: the agent gets it as the person's message.

use super::*;

#[tokio::test]
async fn an_answer_to_a_question_the_stop_closed_reaches_the_agent_once() {
    let Setup {
        host,
        workbench,
        project,
        root,
    } = setup("late-answer", &[]);
    let id = create_on(&workbench, &project, "question").await;
    let events = wait_for(&workbench, &id, |events| !approvals(events).is_empty()).await;
    let WbEvent::Approval { request_id, .. } = approvals(&events)[0].clone() else {
        unreachable!()
    };
    workbench.shutdown_machine().await;
    drop(workbench);

    let store = Store::open(&root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        worktrees: Some(root.join("worktrees")),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let again = Workbench::new(store, host.clone(), config).unwrap_or_else(|e| panic!("{e}"));
    let answers = serde_json::Map::from_iter([("usage".into(), serde_json::json!(["my typed answer"]))]);
    // Twice, as a sender does whose first try got no reply.
    for _ in 0..2 {
        let text = Some("my typed answer".to_owned());
        again
            .answer(&id, &request_id, Decision::Allow, text, None, Some(answers.clone()))
            .await
            .expect("the late answer");
    }
    let events = wait_for(&again, &id, |events| turn_ends(events).len() == 2).await;
    let sent = events
        .iter()
        .filter(|e| matches!(&e.event, WbEvent::User { text, .. } if text == "my typed answer"));
    assert_eq!(sent.count(), 1, "{events:#?}");
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted, TurnStatus::Completed]);
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn an_answer_to_a_question_the_person_stopped_sends_nothing() {
    let s = setup("stopped-question", &[]);
    let id = create(&s, "question", None).await;
    let events = wait_for(&s.workbench, &id, |events| !approvals(events).is_empty()).await;
    let WbEvent::Approval { request_id, .. } = approvals(&events)[0].clone() else {
        unreachable!()
    };
    s.workbench.interrupt(&id).expect("stop");
    wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 1).await;
    let text = Some("too late".to_owned());
    let _ = s
        .workbench
        .answer(&id, &request_id, Decision::Allow, text, None, None)
        .await;
    let events = s.workbench.events(&id, 0).expect("events");
    assert!(
        !events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::User { text, .. } if text == "too late"))
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
