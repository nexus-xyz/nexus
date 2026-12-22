//! The organization's highest permission mode (`nexus_workbench::org_limits`), through the public workbench with the
//! stand-in `claude`.
//!
//! The property: **no agent process starts above the limit**, whatever brought the session there. The states are a
//! limit and the mode a session is saved in; the moves are the ones a person, an agent and a restart can make. The
//! tests walk every limit against every saved mode, and every order of three moves, and read the mode where it counts:
//! in the arguments the host was asked to launch.

use crate::support;

use nexus_workbench::event::{PermissionMode, SessionAgent, WbEvent};
use nexus_workbench::org_limits::OrgLimits;
use nexus_workbench::{LaunchRequest, Limits, StartChild, ThreadPatch, Workbench};
use support::cross::done;
use support::*;

use PermissionMode::{AcceptEdits, Auto, BypassPermissions, Default as Ask, Plan};

const MODES: [PermissionMode; 5] = [Plan, Ask, AcceptEdits, Auto, BypassPermissions];

fn limit(s: &Setup, max: Option<PermissionMode>) {
    *s.host.org_limits.lock().unwrap_or_else(|p| p.into_inner()) = OrgLimits { max_mode: max };
}

/// The mode a launch gives Claude Code: `--permission-mode`.
fn launched_mode(launch: &LaunchRequest) -> PermissionMode {
    let at = launch.args.iter().position(|arg| arg == "--permission-mode");
    let mode = at.and_then(|at| launch.args.get(at + 1)).map(String::as_str);
    mode.and_then(PermissionMode::parse)
        .unwrap_or_else(|| panic!("no permission mode in {:?}", launch.args))
}

fn launches(s: &Setup) -> Vec<LaunchRequest> {
    s.host.launches.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn notices(workbench: &Workbench, id: &str) -> Vec<String> {
    let events = workbench.events(id, 0).unwrap_or_else(|e| panic!("{e}"));
    let notice = |event: &WbEvent| match event {
        WbEvent::Notice { text, .. } => Some(text.clone()),
        _ => None,
    };
    events.iter().filter_map(|e| notice(&e.event)).collect()
}

async fn say(workbench: &Workbench, id: &str, text: &str) {
    workbench.send(id, text).await.unwrap_or_else(|e| panic!("{e}"));
    answered(workbench, id, text).await;
}

/// Starting a session: above the limit it is refused with the reason and no agent starts; at or below it runs as asked.
#[tokio::test]
async fn a_new_session_above_the_limit_is_refused_and_nothing_starts() {
    let s = setup("org-new", Limits::default());
    for max in MODES {
        limit(&s, Some(max));
        for mode in MODES {
            let before = launches(&s).len();
            let mut new = new_root(&s.project, "Look around");
            new.permission_mode = mode;
            let created = s.workbench.create_thread(new).await;
            if mode.rank() > max.rank() {
                let why = created
                    .err()
                    .unwrap_or_else(|| panic!("{mode:?} started under {max:?}"));
                assert!(why.contains("Your organization"), "{why}");
                assert_eq!(launches(&s).len(), before);
            } else {
                let created = created.unwrap_or_else(|e| panic!("{e}"));
                wait_for(&s.workbench, &created.id, |e| turn_ends(e).len() == 1).await;
                assert_eq!(thread(&s.workbench, &created.id).permission_mode, mode);
            }
        }
    }
    done(s).await;
}

/// The organization sets a limit after a session was saved above it. The next start lowers it, and the session says so
/// once.
#[tokio::test]
async fn a_session_saved_above_the_limit_resumes_within_it_and_says_why() {
    let s = setup("org-resume", Limits::default());
    for (max, name) in [(Plan, "Plan only"), (Ask, "Ask first"), (Auto, "Auto")] {
        limit(&s, None);
        let mut new = new_root(&s.project, "Look around");
        new.permission_mode = BypassPermissions;
        let lead = root(&s, new).await;
        limit(&s, Some(max));
        let again = reopen(&s, Limits::default());
        say(&again, &lead.id, "And now?").await;
        say(&again, &lead.id, "And then?").await;

        assert_eq!(thread(&again, &lead.id).permission_mode, max);
        assert_eq!(launches_of(&s, &lead.id).last().map(launched_mode), Some(max));
        let mut said = notices(&again, &lead.id);
        said.retain(|text| text.contains("Your organization"));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(&format!("{name}, not Full access")), "{said:?}");
    }
    done(s).await;
}

/// One move a session can meet.
#[derive(Debug, Clone, Copy)]
enum Move {
    /// The person picks this mode.
    Pick(PermissionMode),
    /// The agent starts a subsession in this mode.
    Child(PermissionMode),
    /// The app restarts, and the person writes again.
    Restart,
    /// The person writes.
    Say,
}

/// Every order of three moves: whatever a session went through, every launch is within the limit.
#[tokio::test]
async fn no_order_of_moves_starts_an_agent_above_the_limit() {
    let moves = [
        Move::Pick(BypassPermissions),
        Move::Child(BypassPermissions),
        Move::Restart,
        Move::Say,
    ];
    let max = Ask;
    let s = setup("org-moves", Limits::default());
    for first in moves {
        for second in moves {
            for third in moves {
                let order = [first, second, third];
                // The session starts before the organization sets its limit, in the highest mode.
                limit(&s, None);
                let mut new = new_root(&s.project, "Look around");
                new.permission_mode = BypassPermissions;
                let lead = root(&s, new).await;
                s.workbench.restart(&lead.id).unwrap_or_else(|e| panic!("{e}"));
                let before = launches(&s).len();
                limit(&s, Some(max));
                let mut workbench = reopen(&s, Limits::default());
                for (n, step) in order.into_iter().enumerate() {
                    walk(&s, &mut workbench, &lead.id, max, step, n).await;
                }
                for launch in &launches(&s)[before..] {
                    let mode = launched_mode(launch);
                    assert!(mode.rank() <= max.rank(), "{order:?} under {max:?} launched {mode:?}");
                }
            }
        }
    }
    done(s).await;
}

async fn walk(s: &Setup, workbench: &mut Workbench, lead: &str, max: PermissionMode, step: Move, n: usize) {
    match step {
        Move::Pick(mode) => {
            let patch = ThreadPatch {
                permission_mode: Some(mode),
                ..ThreadPatch::default()
            };
            let picked = workbench.update(lead, patch);
            assert_eq!(picked.is_err(), mode.rank() > max.rank(), "{mode:?} under {max:?}");
        }
        Move::Child(mode) => {
            let start = StartChild {
                permission_mode: Some(mode),
                ..child(SessionAgent::Claude, "Help")
            };
            let started = workbench
                .start_child(lead, start)
                .await
                .unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(started.permission_mode, max);
            wait_for(workbench, &started.id, |e| turn_ends(e).len() == 1).await;
        }
        Move::Restart => {
            *workbench = reopen(s, Limits::default());
            say(workbench, lead, &format!("Back {n}")).await;
        }
        Move::Say => say(workbench, lead, &format!("Go on {n}")).await,
    }
}
