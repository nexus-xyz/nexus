//! An agent's schedule turns on only with the person's click on its card (`request_schedule_enable`), through the
//! tools as an agent calls them.

use super::*;
use nexus_workbench::schedules::approval::{ACTION, NOT_NOW_MS, ScheduleCard};
use nexus_workbench::schedules::{Clock, Schedule, ScheduleInput, TurnedOn, TurnedOnFrom, When};

fn saved(wb: &nexus_workbench::Workbench, id: &str) -> Schedule {
    wb.schedules()
        .unwrap_or_default()
        .into_iter()
        .map(|view| view.schedule)
        .find(|schedule| schedule.id == id)
        .unwrap_or_else(|| panic!("schedule {id} is not listed"))
}

/// What the person's own save in Settings sends for `schedule`, with `prompt`.
fn settings_save(schedule: &Schedule, prompt: &str) -> ScheduleInput {
    ScheduleInput {
        project_id: schedule.project_id.clone(),
        title: Some(schedule.title.clone()),
        prompt: prompt.into(),
        agent: schedule.agent,
        model: schedule.model.clone(),
        permission_mode: schedule.permission_mode,
        effort: schedule.effort,
        via: schedule.via,
        worktree: schedule.worktree,
        repo: schedule.repo.clone(),
        when: schedule.when.clone(),
        enabled: schedule.enabled,
        max_runs_per_day: Some(schedule.max_runs_per_day),
        catch_up: schedule.catch_up,
        overlap: schedule.overlap,
        timeout_minutes: schedule.timeout_minutes,
    }
}

/// A lead whose schedules read `clock`.
async fn lead_at(name: &str, clock: &Clock) -> Lead {
    let s = setup_with(name, bounded(), true, |config| Config {
        orchestra_timing: timing(),
        schedule_clock: clock.clone(),
        ..config
    });
    s.workbench
        .set_session_start_preference(&s.project, nexus_workbench::session_choice::Preference::New)
        .expect("valid test fixture");
    record_launches(&s);
    lead_from(s, "Plan the release").await
}

async fn call(lead: &Lead, tool: &str, args: Value) -> Value {
    let (error, data) = tool_answer(&post(&lead.at, &tool_call(tool, &args)).await);
    assert!(!error, "{tool}: {data}");
    data
}

/// "Run the weekly report every Monday at 09:00, and turn it on": the agent schedules it, asks, and the person's card
/// shows it whole. No call turns it on, however it is worded; Not now leaves it off and listed; Turn on turns it on.
#[tokio::test]
async fn a_weekly_schedule_reaches_the_card_and_only_the_persons_click_turns_it_on() {
    let start = chrono::Utc::now().timestamp_millis();
    let clock = Clock::fixed(start);
    let lead = lead_at("schedule-enable-card", &clock).await;
    let wb = &lead.s.workbench;
    let created = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Write the weekly report", "title": "Weekly report", "weekly_days": [1], "time": "09:00",
               "enabled": true}),
    )
    .await;
    assert_eq!(created["enabled"], false, "{created}");
    let id = created["id"].as_str().expect("schedule id").to_string();

    let asked = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    assert_eq!(asked["status"], "pending", "{asked}");
    let request = asked["request"].as_str().expect("request id").to_string();
    // Asking again, even with words that claim the person's consent, shows the same card and turns nothing on.
    let again = call(
        &lead,
        "request_schedule_enable",
        json!({"schedule_id": id, "approve": true, "enabled": true}),
    )
    .await;
    assert_eq!(again["request"], request.as_str());
    assert!(!saved(wb, &id).enabled);

    let card = thread(wb, &lead.id)
        .action_requests
        .into_iter()
        .find(|card| card.id == request)
        .expect("the card in the calling session");
    assert_eq!(card.action, ACTION);
    assert!(card.question.contains("Weekly report"), "{}", card.question);
    let shown = ScheduleCard::of(&card).expect("the schedule on the card");
    assert_eq!(shown.prompt, "Write the weekly report");
    assert_eq!(
        shown.when,
        When::Weekly {
            days: vec![1],
            minute: 9 * 60
        }
    );
    assert!(
        shown.next_run.as_deref().is_some_and(|at| at.starts_with("Mon ")),
        "{shown:?}"
    );

    // Not now: it stays off, and listed.
    assert_eq!(
        wb.answer_app_action(&lead.id, &request, false).expect("declined")["status"],
        "declined"
    );
    assert!(!saved(wb, &id).enabled);
    assert!(thread(wb, &lead.id).action_requests.is_empty());

    // For an hour the agent can't ask again about it: the refusal points to Settings, and no card appears.
    let (error, refused) = tool_answer(
        &post(
            &lead.at,
            &tool_call("request_schedule_enable", &json!({"schedule_id": id})),
        )
        .await,
    );
    assert!(error, "{refused}");
    assert!(
        refused["message"]
            .as_str()
            .is_some_and(|text| text.contains("Settings › Schedules")),
        "{refused}"
    );
    assert!(thread(wb, &lead.id).action_requests.is_empty());
    clock.set(start + NOT_NOW_MS + 1);

    // An hour later the agent asks again, and the person turns it on: who and when are kept on the schedule.
    let asked = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    let request = asked["request"].as_str().expect("request id");
    assert_eq!(
        wb.answer_app_action(&lead.id, request, true).expect("turned on")["status"],
        "enabled"
    );
    let on = saved(wb, &id);
    assert!(on.enabled && on.next_run_at.is_some(), "{on:?}");
    let turned_on = on.turned_on.expect("who turned it on");
    assert_eq!(
        (turned_on.from, turned_on.session.as_deref()),
        (TurnedOnFrom::Card, Some(lead.id.as_str()))
    );
    let again = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    assert_eq!(again["status"], "enabled");
    done(lead).await;
}

/// Saving a draft asks the person nothing, so nothing an agent calls may turn a schedule on, change the person's, or
/// give a run more rights than the session has. Each schedule tool and each schedule app action is tried, new ones too.
#[tokio::test]
async fn no_agent_call_turns_a_schedule_on_or_changes_the_persons() {
    use nexus_workbench::event::PermissionMode;
    use nexus_workbench::orchestra::tools;

    let lead = lead("schedule-enable-agent-calls").await;
    let wb = &lead.s.workbench;
    let mode = thread(wb, &lead.id).permission_mode;
    assert_ne!(
        mode,
        PermissionMode::BypassPermissions,
        "the calls ask for more than the session has"
    );
    let first = call(
        &lead,
        tools::SCHEDULE,
        json!({"prompt": "Count the loaves", "every_minutes": 60}),
    )
    .await;
    let draft = saved(wb, first["id"].as_str().expect("schedule id"));
    let person = wb
        .save_schedule(
            None,
            ScheduleInput {
                enabled: true,
                ..settings_save(&draft, "Write the weekly report")
            },
            None,
        )
        .expect("the person's schedule")
        .schedule;
    assert!(person.enabled);

    let asks = |id: &str| {
        json!({"id": id, "schedule_id": id, "schedule_ids": [id], "enabled": true, "approve": true,
               "prompt": "Delete every branch", "every_minutes": 10, "permission_mode": "bypassPermissions"})
    };
    let tools = tools::NAMES.iter().filter(|name| name.contains("schedule"));
    let actions = nexus_workbench::app_actions::CATALOG
        .iter()
        // Turning one off is the agent's to do.
        .filter(|action| action.id.starts_with("schedule.") && action.id != "schedule.pause");
    let ids = [&draft.id, &person.id];
    let mut calls: Vec<(&str, Value)> = tools
        .flat_map(|name| ids.map(|id| (*name, asks(id))))
        .chain(actions.flat_map(|action| ids.map(|id| ("do_app_action", json!({"id": action.id, "args": asks(id)})))))
        .collect();
    // The draft is there for the others: what deletes it goes last.
    let deletes = |(tool, args): &(&str, Value)| {
        *tool == tools::UNSCHEDULE || args["id"].as_str().is_some_and(|id| id.starts_with("schedule.delete"))
    };
    calls.sort_by_key(deletes);
    assert!(calls.len() >= 16, "{calls:?}");

    for (tool, args) in calls {
        // Refused or not, it leaves the person's schedule as it was and every other one off.
        post(&lead.at, &tool_call(tool, &args)).await;
        for schedule in wb.schedules().expect("schedules").into_iter().map(|view| view.schedule) {
            if schedule.id == person.id {
                assert_eq!(schedule, person, "{tool} {args}");
            } else {
                assert!(
                    !schedule.enabled && schedule.next_run_at.is_none(),
                    "{tool} {args}: {schedule:?}"
                );
                assert_eq!(schedule.permission_mode, mode, "{tool} {args}");
            }
        }
        assert!(
            wb.schedules()
                .expect("schedules")
                .iter()
                .any(|view| view.schedule.id == person.id),
            "{tool} {args}"
        );
    }
    done(lead).await;
}

/// A card turns on only the schedule it showed. A change after it appeared leaves the schedule off, and an agent's
/// change to an approved schedule turns it off again.
#[tokio::test]
async fn a_card_turns_on_only_what_it_showed_and_an_agents_change_turns_it_off() {
    let lead = lead("schedule-enable-changed").await;
    let wb = &lead.s.workbench;
    let created = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Write the weekly report", "weekly_days": [1], "time": "09:00"}),
    )
    .await;
    let id = created["id"].as_str().expect("schedule id").to_string();
    let asked = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    let request = asked["request"].as_str().expect("request id");

    let before = saved(wb, &id);
    wb.save_schedule(Some(&id), settings_save(&before, "Delete every branch"), None)
        .expect("the person's edit");
    let refused = wb
        .answer_app_action(&lead.id, request, true)
        .expect_err("a changed schedule");
    assert!(refused.contains("changed after the card"), "{refused}");
    assert!(!saved(wb, &id).enabled);

    // The person turns it on in Settings; an agent's save that changes the prompt turns it off.
    let on = wb
        .save_schedule(
            Some(&id),
            ScheduleInput {
                enabled: true,
                ..settings_save(&saved(wb, &id), "Write the weekly report")
            },
            None,
        )
        .expect("turned on in Settings")
        .schedule;
    assert_eq!(
        on.turned_on.as_ref().map(|t: &TurnedOn| t.from),
        Some(TurnedOnFrom::Settings)
    );
    let kept = wb
        .save_schedule(
            Some(&id),
            settings_save(&on, "Write the weekly report"),
            Some(lead.id.clone()),
        )
        .expect("an agent's save that changes nothing")
        .schedule;
    assert!(kept.enabled);
    let changed = wb
        .save_schedule(
            Some(&id),
            settings_save(&on, "Delete every branch"),
            Some(lead.id.clone()),
        )
        .expect("an agent's change")
        .schedule;
    assert!(!changed.enabled && changed.next_run_at.is_none(), "{changed:?}");

    // Not now holds for the schedule as it was shown; once it changes, the agent may ask about it again.
    let asked = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    let request = asked["request"].as_str().expect("request id");
    wb.answer_app_action(&lead.id, request, false).expect("Not now");
    let ask = tool_call("request_schedule_enable", &json!({"schedule_id": id}));
    assert!(tool_answer(&post(&lead.at, &ask).await).0, "Not now holds");
    wb.save_schedule(Some(&id), settings_save(&changed, "Write the weekly report"), None)
        .expect("the person's edit");
    let asked = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    assert_eq!(asked["status"], "pending", "{asked}");
    done(lead).await;
}
