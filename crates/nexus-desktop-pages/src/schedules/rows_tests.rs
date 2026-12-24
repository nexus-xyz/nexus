use chrono::Utc;
use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::schedules::{Run, RunStatus, ScheduleInput, Trigger, When};

use super::*;

/// Thursday 2026-10-29 00:00 UTC.
const THURSDAY: i64 = 1_793_232_000_000;

fn schedule(id: &str, project: &str, enabled: bool, by: Option<&str>) -> Schedule {
    let input = ScheduleInput {
        project_id: project.into(),
        title: Some(id.into()),
        prompt: "Check the build.".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::Plan,
        effort: None,
        via: Via::Subscription,
        worktree: true,
        repo: None,
        when: When::Interval { minutes: 60 },
        enabled,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    };
    Schedule::build(input, id.into(), None, by.map(String::from), THURSDAY, &Utc).expect("valid")
}

fn view(schedule: Schedule) -> ScheduleView {
    ScheduleView {
        schedule,
        webhook_url: None,
    }
}

#[test]
fn a_row_says_when_who_its_state_with_the_zone_and_the_last_run() {
    let next = |ms| at_in(ms, &Utc, "Europe/Lisbon");
    let mut on = schedule("s_on", "p", true, None);
    assert_eq!(
        detail(&on, next),
        format!(
            "Every hour · {} · {} · On · next Thu, Oct 29, 01:00 (Europe/Lisbon) · Added by you · You turned it on in \
             Settings, Thu, Oct 29, 00:00 (Europe/Lisbon) · Never ran",
            agent_label(SessionAgent::Claude),
            mode_label(PermissionMode::Plan)
        )
    );
    on.record(Run {
        at: THURSDAY,
        trigger: Trigger::Now,
        status: RunStatus::Failed,
        thread_id: None,
        note: Some("no key".into()),
    });
    assert!(detail(&on, next).ends_with("Last run: Failed with Run now: no key"));
    // An agent's schedule that is off waits for the person; the person's own is only off.
    let agents = schedule("s_agent", "p", false, Some("t_1"));
    assert_eq!(state(&agents, next), "Off · waiting for you");
    assert!(detail(&agents, next).contains("Added by an agent"));
    assert_eq!(state(&schedule("s_off", "p", false, None), next), "Off");
}

/// In a folder of repositories, a row names the one its runs work in. With none named it says the runs start in the
/// folder; with one that left the folder it says to pick another. A project that is a repository, a folder of one
/// repository, or a run in the project's folder says nothing.
#[test]
fn a_row_in_a_folder_of_repositories_says_where_its_runs_work() {
    let repos = vec!["api".to_string(), "web".to_string()];
    let mut picked = schedule("s_api", "p", true, None);
    picked.repo = Some("api".into());
    let line = detail(&picked, |_| String::new());
    assert!(
        line.contains(&format!(" · {} · In api · On", mode_label(PermissionMode::Plan))),
        "{line}"
    );
    assert_eq!(repo_note(picked.worktree, picked.repo.as_deref(), &repos), None);
    assert_eq!(repo_note(true, None, &repos), Some(RepoNote::InFolder));
    let gone = repo_note(true, Some("docs"), &repos);
    assert_eq!(gone, Some(RepoNote::Gone("docs".into())));
    assert!(gone.is_some_and(|note| note.text().starts_with("docs is no longer in the project folder")));
    assert_eq!(repo_note(true, None, &["api".to_string()]), None);
    assert_eq!(repo_note(true, None, &[]), None);
    assert_eq!(repo_note(false, None, &repos), None);
}

/// An agent's schedule the person turned on from its card says so; once off, the row says nothing of it.
#[test]
fn a_row_says_who_turned_an_agents_schedule_on() {
    let next = |ms| at_in(ms, &Utc, "UTC");
    let mut on = schedule("s_card", "p", false, Some("t_1"));
    on.enabled = true;
    on.turned_on = Some(nexus_workbench::schedules::TurnedOn {
        at: THURSDAY,
        from: TurnedOnFrom::Card,
        session: Some("t_1".into()),
    });
    assert_eq!(
        turned_on(&on, next).as_deref(),
        Some("You turned it on from its card, Thu, Oct 29, 00:00 (UTC)")
    );
    assert!(detail(&on, next).contains("Added by an agent · You turned it on from its card"));
    on.pause();
    assert_eq!(turned_on(&on, next), None);
}

#[test]
fn a_schedule_that_moved_to_a_local_bot_says_where_it_runs() {
    let mut moved = schedule("s_moved", "p", false, Some("t_1"));
    moved.moved = Some(nexus_workbench::schedules::to_bots::Moved {
        bot_id: "bot_1".into(),
        trigger_id: "tr_1".into(),
        at: THURSDAY,
    });
    assert_eq!(state(&moved, |_| String::new()), "Off here · runs as a local bot");
    assert!(!moved.waits_for_person());
}

/// The invariant: whichever app runs it, the person can turn a running schedule off and delete any schedule.
#[test]
fn the_read_only_page_still_offers_turn_off_and_delete() {
    use Control::*;
    let on = schedule("s_on", "p", true, Some("t_1"));
    let off = schedule("s_off", "p", false, Some("t_1"));
    // Another app runs them: Turn off and Delete only.
    assert_eq!(controls(&on, false, true), vec![TurnOff, Delete]);
    assert_eq!(controls(&off, false, true), vec![Delete]);
    // This build runs them: everything, and Turn on only for the person.
    assert_eq!(controls(&on, true, true), vec![TurnOff, RunNow, Edit, Webhook, Delete]);
    assert_eq!(controls(&off, true, true), vec![TurnOn, RunNow, Edit, Webhook, Delete]);
    let mut hooked = on.clone();
    hooked.webhook = true;
    assert_eq!(controls(&hooked, false, true), vec![TurnOff, Delete]);
    assert!(controls(&hooked, true, true).contains(&NewToken));
    // A schedule that moved to a local bot runs as the bot's trigger: only Open where it runs, where the person turns
    // the trigger off or deletes it. No Delete here, which would leave the bot running unlisted, and no Turn on.
    let mut moved = off.clone();
    moved.moved = Some(nexus_workbench::schedules::to_bots::Moved {
        bot_id: "bot_1".into(),
        trigger_id: "tr_1".into(),
        at: THURSDAY,
    });
    assert_eq!(controls(&moved, true, true), vec![OpenBot]);
    assert_eq!(controls(&moved, false, true), vec![OpenBot]);
}

/// A schedule a newer Nexus wrote says so, and offers only Turn off and Delete, even where this build runs schedules.
#[test]
fn a_schedule_a_newer_nexus_wrote_can_only_be_turned_off_and_deleted() {
    use Control::*;
    let mut on = schedule("s_new", "p", true, Some("t_1"));
    on.newer = true;
    // Its `turnedOn` is in a shape this build cannot read either.
    on.turned_on = None;
    assert_eq!(controls(&on, true, true), vec![TurnOff, Delete]);
    assert_eq!(
        detail(&on, |_| String::new()),
        format!("{NEWER} · On · Added by an agent · Never ran")
    );
    let mut off = on.clone();
    off.enabled = false;
    assert_eq!(controls(&off, true, true), vec![Delete]);
    assert_eq!(state(&off, |_| String::new()), format!("{NEWER} · Off"));
}

#[test]
fn schedules_group_by_project_name_with_closed_projects_last() {
    let list = vec![
        view(schedule("s_1", "p_web", true, None)),
        view(schedule("s_2", "p_gone", true, None)),
        view(schedule("s_3", "p_api", true, None)),
        view(schedule("s_4", "p_web", false, Some("t_1"))),
    ];
    let projects = vec![
        ("p_web".to_string(), "web".to_string()),
        ("p_api".to_string(), "API".to_string()),
    ];
    let groups: Vec<(String, Vec<&str>)> = by_project(&list, &projects)
        .into_iter()
        .map(|(name, views)| (name, views.iter().map(|view| view.schedule.id.as_str()).collect()))
        .collect();
    assert_eq!(
        groups,
        vec![
            ("API".to_string(), vec!["s_3"]),
            ("web".to_string(), vec!["s_1", "s_4"]),
            (CLOSED.to_string(), vec!["s_2"]),
        ]
    );
}
