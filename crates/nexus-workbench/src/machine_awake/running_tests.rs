use super::*;

const MIN: i64 = 60_000;
const NOW: i64 = 1_800_000_000_000;

fn titled(thread: &str, work: Work, title: &str, since: Option<i64>) -> Claim {
    let mut claim = Claim::new(thread, work);
    claim.title = title.into();
    claim.since = since;
    claim
}

fn title(thread: &str) -> String {
    match thread {
        "s1" => "Fix the login flow".into(),
        _ => String::new(),
    }
}

fn judged(claims: Vec<Claim>, hold: Option<&Hold>, settings: Option<&CloudSettings>) -> Vec<Running> {
    running(&Lease::of(claims, NOW), hold, settings, &title)
}

fn why(items: &[Running], label: &str) -> Option<Why> {
    items
        .iter()
        .find(|item| item.label == label)
        .unwrap_or_else(|| panic!("no item {label}: {items:?}"))
        .why
}

#[test]
fn with_no_settings_from_gateway_every_kind_counts_as_before() {
    let items = judged(
        vec![
            Claim::new("s1", Work::Turn),
            titled("s1", Work::Command, "pnpm e2e", Some(NOW - 24 * 60 * MIN)),
            titled("s2", Work::Subagent, "review the diff", None),
        ],
        None,
        None,
    );
    assert!(items.iter().all(|item| item.counted && item.why.is_none()), "{items:?}");
    assert_eq!(items[0].label, "Fix the login flow");
    assert_eq!(items[0].kind, Kind::Turn);
    assert!(items[0].turn);
    assert_eq!(items[1].kind, Kind::Command);
    assert_eq!(items[1].since, Some(NOW - 24 * 60 * MIN));
}

#[test]
fn a_switched_off_kind_is_reported_and_does_not_count_but_a_turn_always_does() {
    let settings = CloudSettings {
        keeps: Keeps {
            commands: false,
            subagents: false,
            ..Keeps::default()
        },
        ..CloudSettings::default()
    };
    let items = judged(
        vec![
            Claim::new("s1", Work::Turn),
            titled("s1", Work::Command, "pnpm e2e", Some(NOW)),
            Claim::new("s2", Work::Shell),
            titled("s2", Work::Wakeup, "check the deploy", Some(NOW)).until(NOW + MIN),
        ],
        None,
        Some(&settings),
    );
    assert_eq!(why(&items, "Fix the login flow"), None);
    assert_eq!(why(&items, "pnpm e2e"), Some(Why::Off));
    assert_eq!(why(&items, "a command in your terminal"), Some(Why::Off));
    assert_eq!(why(&items, "check the deploy"), Some(Why::Off));
}

#[test]
fn a_task_past_the_task_limit_stops_holding_and_a_question_past_its_wait_is_reported() {
    let settings = CloudSettings {
        task_hold_minutes: 60,
        ..CloudSettings::default()
    };
    let items = judged(
        vec![
            titled("s1", Work::Command, "pnpm e2e", Some(NOW - 60 * MIN)),
            titled("s1", Work::Command, "npm run build", Some(NOW - 59 * MIN)),
            titled("s1", Work::Approval, "", Some(NOW - 61 * MIN)).until(NOW - MIN),
            // A wake-up past its grace holds nothing and is not reported.
            titled("s2", Work::Wakeup, "late", Some(NOW - 90 * MIN)).until(NOW - MIN),
        ],
        None,
        Some(&settings),
    );
    assert_eq!(why(&items, "pnpm e2e"), Some(Why::Limit));
    assert_eq!(why(&items, "npm run build"), None);
    assert_eq!(
        why(&items, "Fix the login flow: waiting for your answer"),
        Some(Why::Limit)
    );
    assert!(!items.iter().any(|item| item.label == "late"));
}

#[test]
fn a_watch_adds_nothing_to_its_command_and_the_persons_hold_is_not_an_item() {
    let person = Hold {
        until: NOW + 60 * MIN,
        by: HeldBy::Person,
        reason: String::new(),
        thread: String::new(),
    };
    let items = judged(
        vec![
            titled("s1", Work::Command, "pnpm e2e", Some(NOW)),
            Claim::new("s1", Work::Watch),
            Claim::new("s2", Work::Watch),
            Claim::new("", Work::KeepAwake).until(NOW + 60 * MIN),
        ],
        Some(&person),
        None,
    );
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["pnpm e2e", "a watched command"]);
}

#[test]
fn an_agents_request_follows_its_switch() {
    let agent = Hold {
        until: NOW + 60 * MIN,
        by: HeldBy::Agent,
        reason: "waiting on the deploy".into(),
        thread: "s1".into(),
    };
    let claim = || titled("s1", Work::KeepAwake, "waiting on the deploy", None).until(NOW + 60 * MIN);
    let on = judged(vec![claim()], Some(&agent), Some(&CloudSettings::default()));
    assert_eq!(on[0].kind, Kind::AgentRequest);
    assert!(on[0].counted);
    let settings = CloudSettings {
        keeps: Keeps {
            agent_requests: false,
            ..Keeps::default()
        },
        ..CloudSettings::default()
    };
    let off = judged(vec![claim()], Some(&agent), Some(&settings));
    assert_eq!(off[0].why, Some(Why::Off));
}

#[test]
fn a_server_holds_only_through_its_preview_under_the_persons_settings() {
    let server = || {
        let mut claim = titled("s1", Work::Command, "npm run dev", Some(NOW));
        claim.serves = true;
        claim
    };
    let preview = || titled("s1", Work::Preview, "npm run dev on port 5173", Some(NOW));
    let settings = CloudSettings::default();
    let items = judged(vec![server(), preview()], None, Some(&settings));
    let labels: Vec<(&str, Kind)> = items.iter().map(|item| (item.label.as_str(), item.kind)).collect();
    assert_eq!(labels, [("npm run dev on port 5173", Kind::Preview)]);
    let off = CloudSettings {
        keeps: Keeps {
            previews: false,
            ..Keeps::default()
        },
        ..settings
    };
    assert_eq!(
        why(
            &judged(vec![server(), preview()], None, Some(&off)),
            "npm run dev on port 5173"
        ),
        Some(Why::Off)
    );
    // An older Gateway: the server holds as a command, as before.
    let old = judged(vec![server()], None, None);
    assert_eq!((old[0].kind, old[0].counted), (Kind::Command, true));
}

#[test]
fn a_browser_and_an_mcp_call_follow_their_switches_and_a_call_its_task_limit() {
    let settings = CloudSettings {
        keeps: Keeps {
            browser: false,
            ..Keeps::default()
        },
        task_hold_minutes: 15,
        ..CloudSettings::default()
    };
    let items = judged(
        vec![
            titled("s1", Work::Browser, "a browser tab on localhost:5173", None),
            titled("s1", Work::Mcp, "the MCP tool deploy on vercel", Some(NOW - 15 * MIN)),
            titled("s2", Work::Mcp, "the MCP tool search on linear", Some(NOW)),
        ],
        None,
        Some(&settings),
    );
    assert_eq!(why(&items, "a browser tab on localhost:5173"), Some(Why::Off));
    assert_eq!(why(&items, "the MCP tool deploy on vercel"), Some(Why::Limit));
    assert_eq!(why(&items, "the MCP tool search on linear"), None);
    assert_eq!(items[0].kind, Kind::Browser);
    assert_eq!(items[2].kind, Kind::Mcp);
}

#[test]
fn a_session_hold_always_counts_and_names_its_session() {
    let settings = CloudSettings {
        keeps: Keeps {
            commands: false,
            previews: false,
            browser: false,
            mcp: false,
            subagents: false,
            agent_requests: false,
        },
        ..CloudSettings::default()
    };
    let hold = titled("s1", Work::SessionHold, "", Some(NOW)).until(NOW + 60 * MIN);
    let items = judged(vec![hold], None, Some(&settings));
    assert_eq!(items[0].kind, Kind::SessionHold);
    assert!(items[0].counted);
    assert_eq!(items[0].label, "Fix the login flow: kept awake until you archive it");
}

#[test]
fn past_the_machine_limit_only_a_running_turn_holds() {
    let settings = CloudSettings {
        machine_hold_minutes: 60,
        ..CloudSettings::default()
    };
    let held = Some(NOW - 60 * MIN);
    assert!(
        !past_machine_limit(None, held, None, NOW),
        "never without Gateway's settings"
    );
    assert!(!past_machine_limit(Some(&settings), None, None, NOW), "not held");
    assert!(past_machine_limit(Some(&settings), held, None, NOW));
    assert!(
        !past_machine_limit(Some(&settings), held, Some(NOW - 30 * MIN), NOW),
        "the person's word starts the clock again"
    );
    let mut items = judged(
        vec![
            Claim::new("s1", Work::Turn),
            titled("s1", Work::Command, "pnpm e2e", Some(NOW)),
        ],
        None,
        Some(&settings),
    );
    limit_machine(&mut items);
    assert_eq!(why(&items, "Fix the login flow"), None);
    assert_eq!(why(&items, "pnpm e2e"), Some(Why::Limit));
}

#[test]
fn a_report_puts_what_counts_first_and_keeps_at_most_fifty_short_labels() {
    let long = "x".repeat(500);
    let mut claims: Vec<Claim> = (0..60)
        .map(|n| titled(&format!("s{n}"), Work::Subagent, &long, None))
        .collect();
    claims.insert(0, titled("a", Work::Command, "off", None));
    claims.push(titled("b", Work::Command, "kept", None));
    let settings = CloudSettings {
        keeps: Keeps {
            commands: false,
            ..Keeps::default()
        },
        ..CloudSettings::default()
    };
    let items = judged(claims, None, Some(&settings));
    assert_eq!(items[0].label, "off");
    let report = reported(&items);
    assert_eq!(report.len(), MAX_REPORTED);
    assert!(report.iter().all(|item| item.counted));
    assert_eq!(report[0].label.chars().count(), MAX_LABEL_CHARS);
}

fn item(kind: Kind, label: &str, counted: bool, since: Option<i64>) -> Running {
    Running {
        kind,
        label: label.into(),
        counted,
        why: (!counted).then_some(Why::Off),
        since,
        session: String::new(),
        turn: false,
    }
}

/// Past fifty items the oldest go, but never a turn or a question.
#[test]
fn a_full_report_keeps_turns_and_questions_and_drops_the_oldest() {
    let mut items: Vec<Running> = (0..60)
        .map(|n| item(Kind::Command, &format!("c{n}"), true, Some(NOW - n * MIN)))
        .collect();
    items.push(item(Kind::Turn, "turn", true, Some(NOW - 600 * MIN)));
    items.push(item(Kind::Question, "question", false, Some(NOW - 700 * MIN)));
    items.push(item(Kind::Command, "unknown start", true, None));
    let report = reported(&items);
    let labels: Vec<&str> = report.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels.len(), MAX_REPORTED);
    assert_eq!(&labels[..4], ["turn", "question", "unknown start", "c0"]);
    assert_eq!(labels.last(), Some(&"c46"), "c47 to c59 are the oldest");
}

/// Gateway refuses a heartbeat whose label passes 200 characters, or whose counted item has a `why`.
#[test]
fn a_report_cuts_labels_on_a_character_and_says_why_only_when_not_counted() {
    let long = "é".repeat(300);
    let mut counted = item(Kind::Command, &long, true, Some(NOW));
    counted.why = Some(Why::Limit);
    let report = reported(&[counted, item(Kind::Command, "off", false, Some(NOW))]);
    assert_eq!(report[0].label.chars().count(), MAX_LABEL_CHARS);
    assert_eq!(report[0].why, None);
    assert_eq!(report[1].why, Some(Why::Off));
}

/// Each kind goes out by a name in Gateway's list (`turn|question|command|preview|browser|mcp|subagent|agentRequest|
/// sessionHold`).
#[test]
fn every_kind_goes_out_by_a_name_gateway_takes() {
    const CONTRACT: [&str; 9] = [
        "turn",
        "question",
        "command",
        "preview",
        "browser",
        "mcp",
        "subagent",
        "agentRequest",
        "sessionHold",
    ];
    // Exhaustive: a new kind fails to build here until it is added.
    let named = |kind: Kind| match kind {
        Kind::Turn
        | Kind::Question
        | Kind::Command
        | Kind::Preview
        | Kind::Browser
        | Kind::Mcp
        | Kind::Subagent
        | Kind::AgentRequest
        | Kind::SessionHold => serde_json::to_value(kind).expect("a kind").as_str().map(str::to_owned),
    };
    let all = [
        Kind::Turn,
        Kind::Question,
        Kind::Command,
        Kind::Preview,
        Kind::Browser,
        Kind::Mcp,
        Kind::Subagent,
        Kind::AgentRequest,
        Kind::SessionHold,
    ];
    for kind in all {
        let name = named(kind).expect("a name");
        assert!(CONTRACT.contains(&name.as_str()), "{name}");
    }
}

#[test]
fn gateways_settings_take_defaults_and_move_into_range() {
    let answer = serde_json::json!({
        "id": "m1",
        "keepAwake": {
            "sleepAfterMinutes": 45,
            "answerWaitMinutes": 900,
            "keeps": { "commands": false },
            "taskHoldMinutes": 5,
            "machineHoldMinutes": 5000,
        }
    });
    let settings = CloudSettings::of_answer(&answer).expect("settings");
    assert_eq!(settings.sleep_after_minutes, 45);
    assert_eq!(settings.answer_wait_minutes, 240);
    assert!(!settings.keeps.commands && settings.keeps.previews && settings.keeps.agent_requests);
    assert_eq!(settings.task_hold_minutes, 15);
    assert_eq!(settings.machine_hold_minutes, 1440);
    for old in [
        serde_json::json!({ "id": "m1" }),
        serde_json::json!({ "keepAwake": null }),
        serde_json::json!({ "keepAwake": 3 }),
    ] {
        assert_eq!(CloudSettings::of_answer(&old), None, "{old}");
    }
    assert_eq!(
        CloudSettings::of_answer(&serde_json::json!({ "keepAwake": {} })),
        Some(CloudSettings::default())
    );
}
