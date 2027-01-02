//! A run of an organization the person switched away from acts in its own organization, with the sign-in the host kept
//! for it, never the one shown now: its schedules and its hand-off are filed there. What changes the app the person
//! sees now waits until they are back.

use super::*;

/// The same person switches to `gw|other`, and the host keeps their sign-in to `gw|org` for the lead's run.
fn switch_away(lead: &Lead) {
    *lead.s.host.background.lock().expect("kept") = vec![("gw|org".into(), "test-person".into())];
    *lead.s.host.choice_identity.lock().expect("identity") = Some("test-person-other".into());
    lead.s.workbench.set_scope("gw|other");
}

/// The person is back in `gw|org`.
fn come_back(lead: &Lead) {
    lead.s.host.background.lock().expect("kept").clear();
    *lead.s.host.choice_identity.lock().expect("identity") = Some("test-person".into());
    lead.s.workbench.set_scope("gw|org");
}

async fn call(lead: &Lead, tool: &str, args: Value) -> (bool, Value) {
    tool_answer(&post(&lead.at, &tool_call(tool, &args)).await)
}

fn listed(wb: &nexus_workbench::Workbench, id: &str) -> bool {
    let schedules = wb.schedules().expect("schedules");
    schedules.iter().any(|view| view.schedule.id == id)
}

#[tokio::test]
async fn a_schedule_of_a_run_in_the_organization_left_is_filed_in_its_organization() {
    let lead = lead("org-left-schedule").await;
    switch_away(&lead);
    let (error, created) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Write the weekly report", "every_minutes": 60}),
    )
    .await;
    assert!(!error, "{created}");
    let id = created["id"].as_str().expect("schedule id").to_string();
    let (error, gone) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Write the daily report", "every_minutes": 60}),
    )
    .await;
    assert!(!error, "{gone}");
    let gone = gone["id"].as_str().expect("schedule id").to_string();

    // The run reads and changes the schedules of its own organization.
    let (error, rows) = call(&lead, "list_schedules", json!({})).await;
    assert!(!error, "{rows}");
    let ids: Vec<&str> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert!(ids.contains(&id.as_str()) && ids.contains(&gone.as_str()), "{rows}");
    let (error, cancelled) = call(&lead, "cancel_schedule", json!({"schedule_id": gone})).await;
    assert!(!error, "{cancelled}");
    let (error, asked) = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    assert!(!error, "{asked}");
    assert_eq!(asked["status"], "pending", "{asked}");
    assert!(
        !listed(&lead.s.workbench, &id),
        "the organization shown has the schedule"
    );

    come_back(&lead);
    assert!(
        listed(&lead.s.workbench, &id),
        "the schedule is not in its organization"
    );
    assert!(
        !listed(&lead.s.workbench, &gone),
        "the cancelled schedule is still there"
    );
    done(lead).await;
}

#[tokio::test]
async fn a_hand_off_of_a_run_in_the_organization_left_is_filed_and_starts_in_its_organization() {
    let lead = lead("org-left-handoff").await;
    switch_away(&lead);
    let (error, handed) = call(
        &lead,
        "handoff_session",
        json!({"agent": "claude", "prompt": "Go on with the release"}),
    )
    .await;
    assert!(!error, "{handed}");
    let next = handed["session_id"].as_str().expect("the new session").to_string();
    let filed = nexus_workbench::store::Store::open(&lead.s.root.join("workbench.sqlite3"))
        .expect("store")
        .thread(&next)
        .expect("read")
        .expect("filed");
    assert_eq!(filed.scope.scope(), "gw|org");
    until("the new session starts", || !launches_of(&lead.s, &next).is_empty()).await;
    assert_eq!(launches_of(&lead.s, &next)[0].scope.as_str(), "gw|org");
    done(lead).await;
}

#[tokio::test]
async fn an_app_action_of_a_run_in_the_organization_left_waits_for_the_person() {
    let lead = lead("org-left-action").await;
    switch_away(&lead);
    let (error, refused) = call(
        &lead,
        "do_app_action",
        json!({"id": "session.rename", "args": {"session_id": lead.id, "title": "Release"}}),
    )
    .await;
    assert!(error, "{refused}");
    assert!(
        refused["message"]
            .as_str()
            .is_some_and(|text| text.contains("switched to another organization")),
        "{refused}"
    );
    done(lead).await;
}
