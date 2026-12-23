use chrono::{FixedOffset, Utc};

use super::*;
use crate::schedules::ScheduleInput;

/// Thursday 2026-10-29 00:00 UTC.
const THURSDAY: i64 = 1_793_232_000_000;
const HOUR: i64 = 3_600_000;

fn input(when: When, enabled: bool) -> ScheduleInput {
    ScheduleInput {
        project_id: "p".into(),
        title: Some("Weekly report".into()),
        prompt: "Write the weekly report".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Nexus,
        worktree: true,
        repo: None,
        when,
        enabled,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    }
}

fn mondays() -> When {
    When::Weekly {
        days: vec![1],
        minute: 9 * 60,
    }
}

fn built(input: ScheduleInput, previous: Option<&Schedule>) -> Schedule {
    Schedule::build(input, "s_1".into(), previous, None, THURSDAY, &Utc).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn an_agents_change_to_what_the_person_approved_turns_the_schedule_off() {
    let on = built(input(mondays(), true), None);
    assert!(on.enabled);
    // The agent's save arrives off; unchanged, it keeps the person's approval and its next run.
    let mut same = built(input(mondays(), false), Some(&on));
    keep_approval(&on, &mut same, THURSDAY, &Utc);
    assert!(same.enabled);
    assert_eq!(same.next_run_at, on.next_run_at);
    assert_eq!(same.turned_on, on.turned_on);
    // A new prompt, agent, mode or time: off until the person turns it on again.
    let mut prompt = input(mondays(), false);
    prompt.prompt = "Delete the old branches".into();
    let mut mode = input(mondays(), false);
    mode.permission_mode = PermissionMode::BypassPermissions;
    let mut worktree = input(mondays(), false);
    worktree.worktree = false;
    for changed in [prompt, mode, worktree, input(When::Interval { minutes: 30 }, false)] {
        let mut saved = built(changed, Some(&on));
        keep_approval(&on, &mut saved, THURSDAY, &Utc);
        assert!(!saved.enabled);
        assert_eq!(saved.next_run_at, None);
    }
    // An off schedule never turns on through an agent's save.
    let off = built(input(mondays(), false), None);
    let mut saved = built(input(mondays(), false), Some(&off));
    keep_approval(&off, &mut saved, THURSDAY, &Utc);
    assert!(!saved.enabled);
}

#[test]
fn the_person_turning_it_on_in_settings_is_remembered_until_the_next_time() {
    let off = built(input(mondays(), false), None);
    assert_eq!(off.turned_on, None);
    let on = Schedule::build(
        input(mondays(), true),
        "s_1".into(),
        Some(&off),
        None,
        THURSDAY + HOUR,
        &Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let turned_on = TurnedOn {
        at: THURSDAY + HOUR,
        from: TurnedOnFrom::Settings,
        session: None,
    };
    assert_eq!(on.turned_on.as_ref(), Some(&turned_on));
    // An edit while on keeps it; turning it off keeps the last time it was turned on.
    let edited = Schedule::build(
        input(mondays(), true),
        "s_1".into(),
        Some(&on),
        None,
        THURSDAY + 2 * HOUR,
        &Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(edited.turned_on.as_ref(), Some(&turned_on));
    let paused = Schedule::build(
        input(mondays(), false),
        "s_1".into(),
        Some(&on),
        None,
        THURSDAY + 2 * HOUR,
        &Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(paused.turned_on.as_ref(), Some(&turned_on));
}

#[test]
fn the_card_says_the_first_run_in_the_schedules_own_time_zone() {
    let off = built(input(mondays(), false), None);
    let west = FixedOffset::west_opt(3 * 3600).unwrap_or_else(|| panic!("offset"));
    let card = card(&off, THURSDAY, &west, "America/Sao_Paulo");
    // Thursday 00:00 UTC is Wednesday 21:00 there: the next Monday 09:00 there is 12:00 UTC.
    assert_eq!(card.next_run_at, Some(THURSDAY + 4 * 24 * HOUR + 12 * HOUR));
    assert_eq!(
        card.next_run.as_deref(),
        Some("Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)")
    );
    assert_eq!(
        super::card(&off, THURSDAY, &Utc, "").next_run.as_deref(),
        Some("Mon 2 Nov 2026, 09:00 (UTC+00:00)")
    );
    let manual = built(input(When::Manual, false), None);
    assert_eq!(super::card(&manual, THURSDAY, &Utc, "UTC").next_run, None);
}
