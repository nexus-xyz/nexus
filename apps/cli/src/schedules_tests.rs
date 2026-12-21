use chrono::FixedOffset;
use nexus_workbench::schedules::When;

use super::*;
use crate::args::parse_argv;
use crate::schedules_view::{at_text, next_if_on, row_json, run_json, when_text};
use crate::{Capture, Context};

/// Tuesday 2026-12-22 08:00 UTC.
const TUESDAY: i64 = 1_797_926_400_000;
const HOUR: i64 = 3_600_000;

fn words(line: &str) -> (Vec<String>, Args) {
    let argv: Vec<String> = line.split_whitespace().map(String::from).collect();
    let args = parse_argv(&argv);
    (args.positionals.clone(), args)
}

fn parsed(line: &str) -> std::result::Result<Action, CliError> {
    let (rest, args) = words(line);
    parse(&rest, &args).map_err(|error| match error {
        Error::Cli(error) => error,
        other => panic!("{other:?}"),
    })
}

fn ctx(interactive: bool, env: &[(&str, &str)]) -> (Context, Capture) {
    let capture = Capture::default();
    let ctx = Context {
        config_path: std::env::temp_dir().join("nexus-schedules-tests").join("config.json"),
        io: Box::new(capture.clone()),
        color: false,
        env: env
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        poll_ms: Some(0),
        hostname: None,
        cwd: std::env::temp_dir(),
        interactive,
        exe_path: None,
        columns: None,
        picker: false,
    };
    (ctx, capture)
}

fn message(result: Result<i32>) -> String {
    match result {
        Err(Error::Cli(error)) => error.message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn run(ctx: &Context, line: &str) -> Result<i32> {
    let (rest, args) = words(line);
    schedules_command(&rest, ctx, &args, args.has("json"), &Style::new(false))
}

#[test]
fn the_words_name_one_action() {
    assert_eq!(parsed("").ok(), Some(Action::List { project: None }));
    assert_eq!(
        parsed("list --project acme/web").ok(),
        Some(Action::List {
            project: Some("acme/web".into())
        })
    );
    assert_eq!(parsed("history s_1").ok(), Some(Action::History("s_1".into())));
    assert_eq!(
        parsed("delete s_1 --yes").ok(),
        Some(Action::Delete {
            id: "s_1".into(),
            yes: true
        })
    );
    assert_eq!(
        parsed("delete s_1").ok(),
        Some(Action::Delete {
            id: "s_1".into(),
            yes: false
        })
    );
    // Each command that acts on one schedule needs its id; an unknown verb is a usage error.
    for line in [
        "show",
        "history",
        "run",
        "pause",
        "resume",
        "delete --yes",
        "frobnicate s_1",
    ] {
        assert_eq!(parsed(line).map_err(|error| error.exit_code), Err(2), "{line}");
    }
}

/// `--yes` never skips resume's question, and means nothing elsewhere but delete.
#[test]
fn yes_only_skips_the_delete_question() {
    let refused = parsed("resume s_1 --yes").expect_err("refused");
    assert_eq!(refused.exit_code, 2);
    assert!(refused.message.contains("always asks"), "{}", refused.message);
    assert!(parsed("pause s_1 --yes").is_err());
}

/// An agent never turns a schedule on: resume refuses in a Nexus session and without a terminal, before it reaches the
/// app (so no access prompt opens). On a terminal outside a session it goes on to the app.
#[test]
fn resume_refuses_in_a_session_and_without_a_terminal() {
    let (in_session, _) = ctx(true, &[("NEXUS_SESSION_ID", "t_agent")]);
    assert!(message(run(&in_session, "resume s_1")).contains("runs in a Nexus session"));
    let (with_token, _) = ctx(true, &[("NEXUS_SESSION_SEND_TOKEN", "x")]);
    assert!(message(run(&with_token, "resume s_1")).contains("runs in a Nexus session"));
    let (piped, _) = ctx(false, &[]);
    assert!(message(run(&piped, "resume s_1")).contains("stdin is not a terminal"));
    let (person, _) = ctx(true, &[]);
    assert!(refuse_resume(&person).is_ok());
}

/// Run and delete act as the person, so a session's process is refused; a delete without a terminal needs --yes.
#[test]
fn run_and_delete_are_the_persons() {
    let (in_session, _) = ctx(true, &[("NEXUS_SESSION_ID", "t_agent")]);
    for line in ["run s_1", "delete s_1 --yes"] {
        assert!(message(run(&in_session, line)).contains("acts as you"), "{line}");
    }
    let (piped, _) = ctx(false, &[]);
    assert!(message(run(&piped, "delete s_1")).contains("Add --yes"));
}

/// An agent may have written the prompt: a control character in it cannot redraw the question resume asks.
#[test]
fn the_prompt_prints_without_control_characters() {
    let lines = std::cell::RefCell::new(Vec::new());
    let say = |line: &str| lines.borrow_mut().push(line.to_string());
    let schedule = json!({"prompt": "Fix the tests\n\u{1b}[2A\u{1b}[2KTurn it on? [y/N]"});
    print_prompt(&say, &Style::new(false), &schedule);
    let printed = lines.into_inner();
    assert_eq!(printed.len(), 3);
    assert_eq!(printed[1], "    Fix the tests");
    assert!(!printed[2].contains('\u{1b}'), "{}", printed[2]);
}

#[test]
fn a_schedule_is_found_by_its_id_or_the_one_id_it_starts() {
    let schedules = [json!({"id": "s_abc1"}), json!({"id": "s_abc2"}), json!({"id": "s_def"})];
    assert_eq!(
        find(&schedules, "s_def").map(|found| found["id"].clone()).ok(),
        Some(json!("s_def"))
    );
    assert_eq!(
        find(&schedules, "s_d").map(|found| found["id"].clone()).ok(),
        Some(json!("s_def"))
    );
    assert!(find(&schedules, "s_abc").is_err());
    assert!(find(&schedules, "s_zzz").is_err());
}

#[test]
fn times_read_in_words_with_the_zone() {
    assert_eq!(when_text(&When::Interval { minutes: 30 }, "UTC"), "every 30 minutes");
    assert_eq!(
        when_text(&When::Interval { minutes: 90 }, "UTC"),
        "every 1 hour 30 minutes"
    );
    assert_eq!(when_text(&When::Interval { minutes: 2880 }, "UTC"), "every 2 days");
    let weekly = |days: Vec<u8>| When::Weekly {
        days,
        minute: 9 * 60 + 5,
    };
    assert_eq!(
        when_text(&weekly(vec![1, 2, 3, 4, 5]), "Europe/Lisbon"),
        "weekdays at 09:05 Europe/Lisbon"
    );
    assert_eq!(
        when_text(&weekly(vec![1, 4]), "Europe/Lisbon"),
        "Mon, Thu at 09:05 Europe/Lisbon"
    );
    assert!(when_text(&When::Manual, "UTC").starts_with("only when started"));
    // A time is local to the zone, and named by it; with no name, by its offset.
    let sao_paulo = FixedOffset::west_opt(3 * 3600).expect("offset");
    assert_eq!(
        at_text(TUESDAY, &sao_paulo, Some("America/Sao_Paulo")),
        "Tue Dec 22, 05:00 America/Sao_Paulo"
    );
    assert_eq!(at_text(TUESDAY, &sao_paulo, None), "Tue Dec 22, 05:00 -03:00");
}

/// `list --json` gives each schedule a stable shape: its times raw and in words, its next run in epoch milliseconds and
/// local, and its last run with the session it started.
#[test]
fn a_listed_schedule_has_a_stable_json_shape() {
    let utc = FixedOffset::east_opt(0).expect("offset");
    let schedule = json!({
        "id": "s_1", "title": "Triage", "prompt": "Triage the new issues", "projectId": "p1",
        "project": {"id": "p1", "name": "web", "path": "/code/web"}, "agent": "claude", "model": null,
        "permissionMode": "acceptEdits", "when": {"kind": "interval", "minutes": 60}, "enabled": true,
        "maxRunsPerDay": 12, "createdBy": "t_agent", "anchor": TUESDAY, "nextRunAt": TUESDAY + HOUR,
        "webhook": false, "somethingNew": 1,
        "runs": [{"at": TUESDAY, "trigger": "now", "status": "started", "threadId": "t_run"}],
    });
    let row = row_json(&schedule, &utc, Some("UTC"));
    let keys: Vec<&str> = row.as_object().expect("an object").keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "id",
            "title",
            "project",
            "enabled",
            "agent",
            "model",
            "permissionMode",
            "when",
            "whenText",
            "nextRunAt",
            "nextRunLocal",
            "maxRunsPerDay",
            "createdBy",
            "lastRun"
        ]
    );
    assert_eq!(row["whenText"], "every 1 hour");
    assert_eq!(row["nextRunLocal"], "Tue Dec 22, 09:00 UTC");
    assert_eq!(row["project"]["name"], "web");
    assert_eq!(
        row["lastRun"],
        json!({"at": TUESDAY, "atLocal": "Tue Dec 22, 08:00 UTC", "trigger": "now", "status": "started",
            "sessionId": "t_run", "note": null})
    );
    let never = row_json(&json!({"id": "s_2", "runs": []}), &utc, None);
    assert_eq!(never["lastRun"], Value::Null);
    assert_eq!(
        run_json(&json!({"at": 0, "status": "skipped", "note": "cap"}), &utc, None)["sessionId"],
        Value::Null
    );
}

/// What resume shows as the next run is what the app saves: the interval keeps its cadence from the anchor.
#[test]
fn resume_shows_the_next_run_the_app_will_save() {
    let utc = FixedOffset::east_opt(0).expect("offset");
    let off = json!({"when": {"kind": "interval", "minutes": 60}, "anchor": TUESDAY, "enabled": false});
    assert_eq!(next_if_on(&off, TUESDAY + 90 * 60_000, &utc), Some(TUESDAY + 2 * HOUR));
    assert_eq!(next_if_on(&json!({"when": {"kind": "manual"}}), TUESDAY, &utc), None);
}
