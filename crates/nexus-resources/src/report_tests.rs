use super::*;
use crate::model::{Pressure, ProcUsage, SessionInfo, SystemUsage};

fn group(role: Role, session: Option<&str>, cpu: f32, rss_mb: u32) -> GroupUsage {
    GroupUsage {
        cpu,
        rss_mb,
        procs: 1,
        ..GroupUsage::empty(role, session.map(str::to_string))
    }
}

fn snapshot(t: u64, interval_ms: u64, mem_full: f32, tools_mb: u32) -> Snapshot {
    Snapshot {
        t,
        interval_ms,
        app_pid: Some(1),
        system: SystemUsage {
            cpus: 16,
            mem_total_mb: 30 * 1024,
            mem_available_mb: 30 * 1024 - tools_mb,
            psi: Some(Pressure {
                mem_full,
                ..Pressure::default()
            }),
            ..SystemUsage::default()
        },
        groups: vec![
            group(Role::App, None, 10.0, 400),
            group(Role::Web, None, 5.0, 600),
            group(Role::Harness, Some("t_a"), 3.0, 300),
            group(Role::Build, Some("t_a"), 1400.0, tools_mb),
            group(Role::Other, None, 50.0, 4000),
        ],
        sessions: vec![SessionInfo {
            id: "t_a".into(),
            agent: "claude".into(),
            cwd: Some("/work/tree".into()),
        }],
        top: vec![ProcUsage {
            pid: 7,
            role: Role::Build,
            session: Some("t_a".into()),
            name: "rustc".into(),
            cpu: 100.0,
            rss_mb: 2048,
        }],
    }
}

fn clock(t: u64) -> String {
    format!("t{t}")
}

#[test]
fn categories_sum_their_roles() {
    let snapshot = snapshot(0, 5000, 0.0, 9000);
    let nexus = snapshot.category_total(Category::Nexus);
    assert_eq!((nexus.procs, nexus.rss_mb), (2, 1000));
    assert_eq!(snapshot.category_total(Category::Tools).rss_mb, 9000);
}

#[test]
fn a_snapshot_shows_each_category_session_and_big_process() {
    let text = report_snapshot(&snapshot(0, 5000, 0.0, 9000));
    for expected in [
        "Nexus",
        "  app",
        "  web (CEF)",
        "Harness",
        "Tools",
        "  build",
        "Other",
        "t_a",
        "claude",
        "/work/tree",
        "rustc",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}

fn report_snapshot(snapshot: &Snapshot) -> String {
    super::snapshot(snapshot)
}

#[test]
fn the_log_names_late_samples_as_stalls_and_the_worst_moment_first() {
    let snapshots = vec![
        snapshot(1, 5000, 0.0, 2000),
        snapshot(2, 5000, 40.0, 20000),
        snapshot(3, 65_000, 10.0, 22000),
        snapshot(4, 5000, 0.0, 3000),
    ];
    let text = log(&snapshots, &clock);
    assert!(text.contains("4 samples from t1 to t4"), "{text}");
    assert!(text.contains("Stalls: 1 samples came late."), "{text}");
    assert!(text.contains("t3: 60 s late"), "{text}");
    // A minute-long gap outweighs the memory stall.
    let worst = text.split("Worst moments:").nth(1).expect("worst moments");
    assert!(worst.trim_start().starts_with("t3"), "{worst}");
    assert!(text.contains("Tools    memory  21.5 GiB at t3"), "{text}");
}

#[test]
fn an_empty_log_says_how_it_fills() {
    assert!(log(&[], &clock).contains("empty"));
}
