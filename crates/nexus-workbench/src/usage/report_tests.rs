use serde_json::json;

use super::*;
use crate::plan_book::{PlanBook, PlanReport};
#[cfg(feature = "grok")]
use crate::plans::PlanSource;
use crate::plans::{PlanUsage, Resets};

const NOW: i64 = 100_000;
const RESET: i64 = 150_000;

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp_millis(NOW).expect("test time")
}

fn limit(label: &str, used: f64, resets_at: Option<i64>) -> Limit {
    Limit {
        label: label.into(),
        models: Vec::new(),
        used_percent: used,
        resets_at,
    }
}

fn plan(agent: SessionAgent, limits: Vec<Limit>) -> PlanUsage {
    PlanUsage {
        limits,
        active: true,
        signed_in: true,
        email: Some("private@example.com".into()),
        ..PlanUsage::signed_out(agent, None)
    }
}

fn show(book: &PlanBook, plan: &PlanUsage, model: Option<&str>, via: Option<Via>) -> AgentUsage {
    report(
        &book.readings(std::slice::from_ref(plan)),
        now(),
        ReportOptions {
            agent: Some(plan.agent),
            model,
            via,
            subsessions: SubsessionAgents::default(),
            inventory: None,
            stops: &Stops::new(),
        },
    )
    .agents
    .remove(0)
}

#[test]
fn classifies_each_threshold_and_skips_expired_windows_individually() {
    let book = PlanBook::default();
    for (used, status) in [(84.0, Status::Ok), (85.0, Status::Low), (100.0, Status::Exhausted)] {
        let plan = plan(
            SessionAgent::Codex,
            vec![limit("Session", 100.0, Some(NOW)), limit("Weekly", used, Some(RESET))],
        );
        let row = show(&book, &plan, None, None);
        assert_eq!((row.status, row.left_percent), (status, Some(100.0 - used)));
    }
    let expired = plan(SessionAgent::Codex, vec![limit("Weekly", 100.0, Some(NOW))]);
    assert_eq!(
        show(&book, &expired, None, None).status,
        Status::Unknown(Reason::Expired)
    );
}

#[test]
fn maps_typed_reasons_without_exposing_errors() {
    let book = PlanBook::default();
    for (read, reason) in [
        (NoReading::SignedOut, Reason::SignedOut),
        (NoReading::ApiKey, Reason::ApiKey),
        (NoReading::Unsupported, Reason::Unsupported),
        (NoReading::Failed, Reason::Failed),
    ] {
        let plan = PlanUsage {
            no_reading: Some(read),
            error: Some("private error at /home/person/secret".into()),
            plan: Some("enterprise@example.com".into()),
            ..plan(SessionAgent::Claude, vec![])
        };
        let row = show(&book, &plan, None, None);
        assert_eq!(row.status, Status::Unknown(reason));
        let wire = serde_json::to_string(&row).expect("serialize the usage row");
        assert!(!wire.contains("@example.com"));
        assert!(!wire.contains("/home/person/secret"));
        assert!(!wire.contains("private error"));
    }
}

#[test]
fn never_outputs_a_google_cloud_project() {
    let plan = PlanUsage {
        google_cloud: true,
        plan: Some("Google Cloud · example-project-private".into()),
        ..plan(SessionAgent::Antigravity, vec![])
    };
    let row = show(&PlanBook::default(), &plan, None, None);
    assert_eq!(row.status, Status::Unknown(Reason::GoogleCloud));
    assert_eq!(row.plan, Some("Google Cloud"));
    assert!(
        !serde_json::to_string(&row)
            .expect("serialize the usage row")
            .contains("example-project-private")
    );
}

#[test]
fn reports_only_installs_the_inventory_knows_about() {
    let inventory = Inventory::from([
        (SessionAgent::Claude, Installation::NotInstalled),
        (SessionAgent::Codex, Installation::Installed),
    ]);
    for (agent, inventory, reason) in [
        (SessionAgent::Claude, Some(&inventory), Reason::NotInstalled),
        (SessionAgent::Claude, None, Reason::NotRead),
        (SessionAgent::Codex, Some(&inventory), Reason::NotRead),
        (SessionAgent::Nexus, None, Reason::NoReader),
        (SessionAgent::Acp, None, Reason::NoReader),
    ] {
        let report = report(
            &[],
            now(),
            ReportOptions {
                agent: Some(agent),
                model: None,
                via: None,
                subsessions: SubsessionAgents::default(),
                inventory,
                stops: &Stops::new(),
            },
        );
        assert_eq!(report.agents.len(), 1);
        assert_eq!(report.agents[0].status, Status::Unknown(reason));
        assert_eq!(
            serde_json::to_value(&report).expect("serialize the report")["agents"][0]["agent"],
            agent.as_str()
        );
    }
}

#[test]
fn plan_only_agents_keep_their_payer_on_a_nexus_route() {
    for (agent, payer, status) in [
        (SessionAgent::Claude, Payer::Nexus, Status::Ok),
        (SessionAgent::Antigravity, Payer::Plan, Status::Exhausted),
    ] {
        let plan = plan(agent, vec![limit("Weekly", 100.0, None)]);
        let row = show(&PlanBook::default(), &plan, None, Some(Via::Nexus));
        assert_eq!((row.payer, row.status), (payer, status));
        assert_eq!(row.note.is_some(), payer == Payer::Nexus);
    }
}

#[test]
fn a_stop_applies_to_its_login_until_it_expires() {
    let own = plan(SessionAgent::Codex, vec![]);
    let extra = PlanUsage {
        account: Some("a_123".into()),
        ..own.clone()
    };
    let plans = [own, extra];
    let book = PlanBook::default();
    let readings = book.readings(&plans);
    for (at, status) in [(RESET, Status::Exhausted), (NOW, Status::Unknown(Reason::NotRead))] {
        let stops = Stops::from([(
            (SessionAgent::Codex, Some("a_123".into())),
            DateTime::from_timestamp_millis(at).expect("test reset time"),
        )]);
        let options = ReportOptions {
            agent: Some(SessionAgent::Codex),
            model: None,
            via: Some(Via::Subscription),
            subsessions: SubsessionAgents::default().with(SessionAgent::Codex, false),
            inventory: None,
            stops: &stops,
        };
        let report = report(&readings, now(), options);
        assert_eq!(report.agents[0].status, Status::Unknown(Reason::NotRead));
        assert_eq!(report.agents[1].status, status);
        assert_eq!(report.agents[1].account, "a_123");
        assert!(!report.agents[1].subsessions);
    }
}

#[test]
fn a_model_matches_antigravity_groups_without_falling_back() {
    let group = |label, model: &str, used| Limit {
        models: vec![model.into()],
        ..limit(label, used, Some(RESET))
    };
    let plan = plan(
        SessionAgent::Antigravity,
        vec![
            group("Weekly · Gemini", "Gemini 3.8 Flash", 20.0),
            group("Weekly · Claude", "Claude Opus 4.6", 100.0),
        ],
    );
    let book = PlanBook::default();
    let row = show(&book, &plan, Some("gemini-3.8-flash"), None);
    assert_eq!((row.status, row.limits.len()), (Status::Ok, 1));
    let row = show(&book, &plan, Some("unknown"), None);
    assert_eq!(row.status, Status::Unknown(Reason::ModelUnmatched));
    assert!(row.limits.is_empty());
    let note = row.note.expect("the report explains the usage status");
    assert!(note.contains("Weekly · Gemini"));
    assert!(note.contains("Weekly · Claude"));
}

#[test]
fn claude_model_weeks_use_the_scope_and_prefer_typed_models() {
    let plan = plan(
        SessionAgent::Claude,
        vec![
            limit("Weekly", 20.0, Some(RESET)),
            limit("Weekly · Fable", 100.0, Some(RESET)),
            Limit {
                models: vec!["Claude Sonnet".into()],
                ..limit("Weekly · Opus", 99.0, Some(RESET))
            },
        ],
    );
    let book = PlanBook::default();
    for (model, status) in [
        (None, Status::Ok),
        (Some("claude-fable-5-2"), Status::Exhausted),
        (Some("claude-sonnet-4-6"), Status::Low),
        (Some("claude-opus-4-6"), Status::Ok),
    ] {
        assert_eq!(show(&book, &plan, model, None).status, status, "{model:?}");
    }
}

#[test]
fn keeps_each_limits_origin_and_age_through_an_older_claude_cache_read() {
    let probe = PlanUsage {
        fetched_at: Some(NOW - 20_000),
        ..plan(
            SessionAgent::Claude,
            vec![limit("Session", 95.0, Some(RESET)), limit("Weekly", 50.0, Some(RESET))],
        )
    };
    let mut book = PlanBook::default();
    book.read(std::slice::from_ref(&probe));
    book.reported(&PlanReport {
        agent: probe.agent,
        account: None,
        limits: vec![limit("Session", 20.0, Some(RESET))],
        at: NOW - 5_000,
        snapshot: None,
    });
    book.read(std::slice::from_ref(&probe));
    let row = show(&book, &probe, None, None);
    assert_eq!(row.limits[0].used_percent, 20.0);
    assert_eq!(
        (row.limits[0].source, row.limits[0].age_s),
        (LimitSource::Session, Some(5))
    );
    assert_eq!(
        (row.limits[1].source, row.limits[1].age_s),
        (LimitSource::Probe, Some(20))
    );

    let unavailable = PlanUsage {
        unavailable: true,
        limits: vec![],
        ..probe
    };
    book.read(std::slice::from_ref(&unavailable));
    let row = show(&book, &unavailable, None, None);
    assert_eq!(row.limits[0].age_s, Some(5));
    assert!(
        row.note
            .expect("the report explains the usage status")
            .contains("last known readings")
    );
    assert_eq!(
        show(&PlanBook::default(), &unavailable, None, None).status,
        Status::Unknown(Reason::Unavailable)
    );
}

#[cfg(feature = "grok")]
#[test]
fn grok_uses_original_billing_time_and_marks_the_cached_snapshot() {
    let mut book = PlanBook::default();
    let live = PlanUsage {
        fetched_at: Some(NOW - 40_000),
        ..plan(SessionAgent::Grok, vec![limit("Weekly", 15.0, Some(RESET))])
    };
    let fallback = PlanUsage {
        source: PlanSource::Cached {
            checked_at: NOW - 5_000,
        },
        ..live.clone()
    };
    let empty = PlanUsage::signed_out(SessionAgent::Grok, None);
    for (snapshot, source) in [(live, LimitSource::Session), (fallback, LimitSource::Probe)] {
        book.reported(&PlanReport {
            agent: SessionAgent::Grok,
            account: None,
            limits: snapshot.limits.clone(),
            at: NOW - 1_000,
            snapshot: Some(Box::new(snapshot)),
        });
        let row = show(&book, &empty, None, None);
        assert_eq!((row.limits[0].source, row.limits[0].age_s), (source, Some(40)));
        assert_eq!(
            row.note.is_some_and(|note| note.contains("cache")),
            source == LimitSource::Probe
        );
    }
}

#[test]
fn golden_report_wire_format_has_null_times_for_an_undated_probe() {
    let plan = PlanUsage {
        plan: Some("plus".into()),
        resets: Some(Resets {
            available: 2,
            expires_at: None,
        }),
        ..plan(SessionAgent::Codex, vec![limit("Session", 85.0, Some(RESET))])
    };
    let book = PlanBook::default();
    let report = report(
        &book.readings(&[plan]),
        now(),
        ReportOptions {
            agent: Some(SessionAgent::Codex),
            model: None,
            via: None,
            subsessions: SubsessionAgents::default().with(SessionAgent::Codex, true),
            inventory: None,
            stops: &Stops::new(),
        },
    );
    let json = serde_json::to_value(report).expect("serialize the report");
    assert_eq!(
        json,
        json!({
            "checked_at": "1970-01-01T00:01:40Z",
            "agents": [{
                "agent": "codex",
                "account": "own",
                "plan": "plus",
                "active": true,
                "payer": "plan",
                "subsessions": true,
                "status": "low",
                "left_percent": 15.0,
                "resets_at": "1970-01-01T00:02:30Z",
                "limits": [{
                    "label": "Session",
                    "models": [],
                    "used_percent": 85.0,
                    "left_percent": 15.0,
                    "resets_at": "1970-01-01T00:02:30Z",
                    "source": "probe_undated",
                    "fetched_at": null,
                    "age_s": null
                }],
                "resets_available": 2
            }]
        })
    );
}
