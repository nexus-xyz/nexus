use super::*;
use nexus_workbench::event::Project;
use nexus_workbench::linked::Subsessions;
use nexus_workbench::session_choice::Preference;
use nexus_workbench::session_feed::Feed;

fn project(s: &Setup, name: &str) -> Project {
    let repo = s.root.join(name);
    std::fs::create_dir_all(&repo).expect("project folder");
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    let project = s.workbench.add_project(&repo).expect("project");
    s.workbench
        .set_claude_trust(&project.id, true)
        .expect("trusted project");
    project
}

fn cross_start(key: &str, project: &str) -> Value {
    let mut call = start_call(key);
    call["params"]["arguments"]["project"] = json!(project);
    call
}

/// Concurrent starts with an explicit place: the cards keep arrival order, and closing one answers its call at once
/// instead of at the tool timeout, while the others still wait for the person.
#[tokio::test]
async fn concurrent_starts_keep_their_order_and_a_dismissed_card_answers_at_once() {
    let lead = lead("choice-concurrent-dismiss").await;
    ask(&lead);
    let wb = &lead.s.workbench;
    let local = |key: &str| {
        let mut call = start_call(key);
        call["params"]["arguments"]["location"] = json!("local");
        call
    };
    let mut calls = Vec::new();
    let mut ids = Vec::new();
    for key in ["first", "second", "third"] {
        calls.push(open_call(&lead.at, &local(key)).await);
        let deadline = Instant::now() + Duration::from_secs(5);
        let cards = loop {
            let cards = thread(wb, &lead.id).start_choices;
            if cards.len() == ids.len() + 1 {
                break cards;
            }
            assert!(Instant::now() < deadline, "no card for {key}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        let shown: Vec<_> = cards.iter().map(|card| card.id.clone()).collect();
        assert_eq!(
            shown[..ids.len()],
            ids[..],
            "a later request never takes an earlier card's place"
        );
        ids.push(shown[ids.len()].clone());
    }

    let started = Instant::now();
    wb.dismiss_session_start(&lead.id, &ids[0])
        .expect("close the first card");
    let answer = stream_result(&read_answer(&mut calls[0]).await);
    assert!(started.elapsed() < Duration::from_secs(5), "the dismissed call waited");
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    assert!(answer.to_string().contains("dismissed"), "{answer}");
    assert_eq!(
        wb.dismiss_session_start(&lead.id, &ids[0]),
        Err("That session-start request is no longer waiting.".into())
    );

    let left: Vec<_> = thread(wb, &lead.id)
        .start_choices
        .into_iter()
        .map(|card| card.id)
        .collect();
    assert_eq!(left, ids[1..]);
    for (id, call) in ids[1..].iter().zip(&mut calls[1..]) {
        wb.answer_session_start(&lead.id, id, Preference::Here, false)
            .expect("the other cards still answer");
        assert_eq!(result_data(&read_answer(call).await)["choice"], "here");
    }
    assert!(wb.list_children(&lead.id).expect("children").sessions.is_empty());
    done(lead).await;
}

/// An app over the core protocol gets the card with the session, and hears when it closes.
#[tokio::test]
async fn an_app_reads_a_start_request_and_hears_that_it_closed() {
    let lead = lead("choice-over-the-core").await;
    ask(&lead);
    let mut stream = open_call(&lead.at, &start_call("core")).await;
    let card = pending_choice(&lead).await;
    let wb = &lead.s.workbench;
    let place = nexus_protocol::rows::Place {
        kind: nexus_protocol::rows::PlaceKind::Local,
        machine: None,
        name: None,
        online: None,
    };
    let now = wb.session_now(&lead.id, &place).expect("read").expect("the session");
    let requests = now.requests.expect("this server says them");
    let [request] = requests.as_slice() else {
        panic!("one request: {requests:?}");
    };
    let start = request.start.as_ref().expect("a start");
    assert_eq!(
        (&request.id, &start.title, &start.prompt),
        (&card.id, &card.title, &card.prompt)
    );
    assert_eq!(start.provider.as_deref(), Some("nexus"));

    let (mut feed, _) = wb.feed_session(&lead.id, 0).expect("read").expect("the session");
    let mut heard = |wb: &nexus_workbench::Workbench| {
        let mut last = None;
        loop {
            match feed.next(wb, true).expect("read") {
                Feed::Nothing => return last,
                Feed::Live(live) => last = live.requests,
                Feed::Requests(now) => last = Some(now.requests),
                _ => {}
            }
        }
    };
    assert_eq!(heard(wb).as_deref(), Some(requests.as_slice()));
    wb.answer_session_start(&lead.id, &card.id, Preference::Here, false)
        .expect("answered");
    assert_eq!(result_data(&read_answer(&mut stream).await)["choice"], "here");
    assert_eq!(heard(wb), Some(Vec::new()));
    done(lead).await;
}

#[tokio::test]
async fn a_signed_out_cross_project_start_asks_and_cannot_remember() {
    let s = setup_timed("choice-cross-signed-out", timing());
    let target = project(&s, "target");
    s.workbench
        .set_session_start_preference(&target.id, Preference::New)
        .expect("saved choice from the previous sign-in");
    s.workbench.set_subsessions(Subsessions {
        first_start: Preference::New,
        ..Default::default()
    });
    *s.host.choice_identity.lock().expect("identity") = None;
    let lead = lead_from(s, "Plan the release").await;
    let mut stream = open_call(&lead.at, &cross_start("signed-out", &target.id)).await;
    let card = pending_choice(&lead).await;
    assert!(card.cross_project);
    assert!(!card.can_remember);
    let wb = &lead.s.workbench;
    assert_eq!(
        wb.answer_session_start(&lead.id, &card.id, Preference::New, true),
        Err("Sign in before saving a session preference.".into())
    );
    wb.answer_session_start(&lead.id, &card.id, Preference::Here, false)
        .expect("continue here once");
    assert_eq!(result_data(&read_answer(&mut stream).await)["choice"], "here");
    done(lead).await;
}

#[tokio::test]
async fn a_second_cross_project_hop_uses_the_final_projects_choice() {
    let lead = lead("choice-cross-second-hop").await;
    let middle = project(&lead.s, "middle");
    let target = project(&lead.s, "target");
    let wb = &lead.s.workbench;
    wb.set_orchestration_limits(Limits {
        max_depth: Some(3),
        ..bounded()
    });
    wb.set_session_start_preference(&middle.id, Preference::New)
        .expect("saved choice for the middle project");
    let first = result_data(&post(&lead.at, &cross_start("middle", &middle.id)).await);
    let id = first["session_id"].as_str().expect("middle session id").to_string();
    assert_eq!(thread(wb, &id).project_id, middle.id);
    let launch = launched(&lead.s, |l| endpoint(l).is_some_and(|at| at.token != lead.at.token)).await;
    let middle_lead = Lead {
        s: lead.s,
        id,
        at: endpoint(&launch).expect("middle session endpoint"),
    };
    let wb = &middle_lead.s.workbench;
    let mut stream = open_call(&middle_lead.at, &cross_start("target-first", &target.id)).await;
    let card = pending_choice(&middle_lead).await;
    assert_eq!(card.workspace, target.path);
    wb.answer_session_start(&middle_lead.id, &card.id, Preference::New, true)
        .expect("remember New for the final project");
    assert_eq!(result_data(&read_answer(&mut stream).await)["choice"], "new");

    wb.set_session_start_preference(&middle.id, Preference::Ask)
        .expect("change the middle project's choice");
    let next = result_data(&post(&middle_lead.at, &cross_start("target-next", &target.id)).await);
    let id = next["session_id"].as_str().expect("final session id");
    assert_eq!(thread(wb, id).project_id, target.id);
    done(middle_lead).await;
}

#[tokio::test]
async fn a_saved_new_cannot_override_cross_project_admission() {
    let lead = lead("choice-cross-admission").await;
    let target = project(&lead.s, "target");
    let wb = &lead.s.workbench;
    wb.set_session_start_preference(&target.id, Preference::New)
        .expect("save New for the target project");

    for (enabled, trusted, code) in [(false, true, "cross_project_off"), (true, false, "project_untrusted")] {
        wb.set_subsessions(Subsessions {
            cross_project_on: enabled,
            ..Default::default()
        });
        wb.set_claude_trust(&target.id, trusted).expect("set target trust");
        let answer = stream_result(&post(&lead.at, &cross_start(code, &target.id)).await);
        assert_eq!(answer["result"]["isError"], true);
        let data: Value = serde_json::from_str(answer["result"]["content"][0]["text"].as_str().expect("tool reply"))
            .expect("refusal data");
        assert_eq!(data["code"], code);
        assert!(thread(wb, &lead.id).start_choices.is_empty());
        assert!(wb.list_children(&lead.id).expect("children").sessions.is_empty());
    }
    done(lead).await;
}

#[tokio::test]
async fn a_cross_project_card_keeps_its_target_when_the_selector_changes() {
    let lead = lead("choice-cross-renamed").await;
    let target = project(&lead.s, "target");
    let replacement = project(&lead.s, "replacement");
    let wb = &lead.s.workbench;
    let mut stream = open_call(&lead.at, &cross_start("renamed", &target.name)).await;
    let card = pending_choice(&lead).await;
    assert_eq!(card.workspace, target.path);
    wb.rename_project(&target.id, "renamed").expect("rename the target");
    wb.rename_project(&replacement.id, &target.name)
        .expect("reuse the former name");
    wb.answer_session_start(&lead.id, &card.id, Preference::New, false)
        .expect("approve the project shown on the card");
    let answer = result_data(&read_answer(&mut stream).await);
    let id = answer["session_id"].as_str().expect("child id");
    assert_eq!(thread(wb, id).project_id, target.id);
    done(lead).await;
}

#[tokio::test]
async fn a_saved_ask_on_the_target_beats_a_global_new_default() {
    let s = setup_timed("choice-cross-ask-over-default", timing());
    let target = project(&s, "target");
    s.workbench
        .set_session_start_preference(&target.id, Preference::Ask)
        .expect("save Ask for the target project");
    s.workbench.set_subsessions(Subsessions {
        first_start: Preference::New,
        ..Default::default()
    });
    let lead = lead_from(s, "Plan the release").await;
    let wb = &lead.s.workbench;
    let mut stream = open_call(&lead.at, &cross_start("ask-over-default", &target.id)).await;
    let card = pending_choice(&lead).await;
    assert!(card.cross_project);
    assert_eq!(card.workspace, target.path);
    wb.answer_session_start(&lead.id, &card.id, Preference::Here, false)
        .expect("continue here once");
    assert_eq!(result_data(&read_answer(&mut stream).await)["choice"], "here");
    done(lead).await;
}
