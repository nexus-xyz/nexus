use serde_json::json;

use super::*;

#[test]
fn settings_read_the_answer_and_fill_gaps_from_its_defaults() {
    let settings = Settings::of(&json!({
        "sleepAfterMinutes": null,
        "keeps": { "browser": false, "mcp": "no" },
        "taskHoldMinutes": 60,
        "defaults": { "sleepAfterMinutes": 10, "answerWaitMinutes": 30, "machineHoldMinutes": 480 },
        "limits": { "sleepAfterMaxMinutes": 120 }
    }));
    assert_eq!(settings.values.sleep_after_minutes, None);
    assert_eq!(settings.defaults.sleep_after_minutes, Some(10));
    // Absent from the values: the answer's own defaults, not the contract's.
    assert_eq!(settings.values.answer_wait_minutes, 30);
    assert_eq!(settings.values.machine_hold_minutes, 480);
    assert_eq!(settings.values.task_hold_minutes, 60);
    assert!(!settings.values.keeps.get(Keep::Browser));
    // A switch of the wrong type stays on.
    assert!(settings.values.keeps.get(Keep::Mcp));
    assert!(settings.values.keeps.get(Keep::AgentRequests));
    assert_eq!(settings.limits.sleep_after_max_minutes, 120);
    assert_eq!(settings.limits.machine_hold_max_minutes, 1440);
}

#[test]
fn an_answer_that_is_not_an_object_reads_as_the_defaults() {
    assert_eq!(Settings::of(&json!("oops")), Settings::default());
}

#[test]
fn a_change_sends_only_its_field() {
    assert_eq!(Change::SleepAfter(None).body(), json!({ "sleepAfterMinutes": null }));
    assert_eq!(
        Change::Keep(Keep::AgentRequests, false).body(),
        json!({ "keeps": { "agentRequests": false } })
    );
    assert_eq!(Change::MachineHold(60).body(), json!({ "machineHoldMinutes": 60 }));
}

#[test]
fn a_change_shows_before_gateway_answers() {
    let settings = Settings::default()
        .with(Change::Keep(Keep::Previews, false))
        .with(Change::SleepAfter(Some(30)));
    assert!(!settings.values.keeps.get(Keep::Previews));
    assert!(settings.values.keeps.get(Keep::Commands));
    assert_eq!(settings.values.sleep_after_minutes, Some(30));
}

#[test]
fn machines_read_their_sleep_fields_from_either_list_shape() {
    let one = json!({
        "id": "m_1",
        "title": "Fix the login flow",
        "state": "sleeping",
        "stopReason": "idle",
        "sleepingSince": 1_766_000_000_000_i64,
        "nextRunAt": "2026-12-21T18:00:00Z",
        "sleptWhile": [
            { "kind": "command", "label": "pnpm e2e", "why": "limit" },
            { "kind": "browser", "label": "a tab", "why": "off" },
            { "label": "no kind" }
        ]
    });
    let wrapped = Machine::list(&json!({ "machines": [one.clone(), { "title": "no id" }] }));
    assert_eq!(wrapped, Machine::list(&json!([one])));
    let machine = &wrapped[0];
    assert_eq!(machine.sleeping_since.as_deref(), Some("1766000000000"));
    assert_eq!(machine.next_run_at.as_deref(), Some("2026-12-21T18:00:00Z"));
    assert_eq!(machine.sleep_at, None);
    let why: Vec<_> = machine.slept_while.iter().map(|s| s.why).collect();
    assert_eq!(why, [Some(Why::Limit), Some(Why::Off)]);
    assert!(machine.slept_during_work());
}

#[test]
fn only_an_idle_sleep_during_work_counts_as_one() {
    let base = Machine {
        id: "m".into(),
        state: "sleeping".into(),
        stop_reason: Some("idle".into()),
        slept_while: vec![Slept {
            kind: "command".into(),
            label: "x".into(),
            why: Some(Why::Limit),
        }],
        ..Machine::default()
    };
    assert!(base.slept_during_work());
    let budget = Machine {
        stop_reason: Some("budget".into()),
        ..base.clone()
    };
    assert!(!budget.slept_during_work());
    let woken = Machine {
        state: "ready".into(),
        ..base.clone()
    };
    assert!(!woken.slept_during_work());
    let nothing_ran = Machine {
        slept_while: Vec::new(),
        ..base
    };
    assert!(!nothing_ran.slept_during_work());
}
