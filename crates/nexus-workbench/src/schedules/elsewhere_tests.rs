//! A build that does not own the store turns a schedule off or deletes it in the store file the owner reads, and
//! writes again when the owner's own write put the old row back.

use chrono::Utc;

use super::*;
use crate::event::{PermissionMode, SessionAgent, Via};
use crate::schedules::{ScheduleInput, When};

const SCOPE: &str = "gw|acme";

/// Two connections to one store file: the owner's and this build's.
fn stores() -> (std::path::PathBuf, Store, Store) {
    let dir = std::env::temp_dir().join(format!("nexus-elsewhere-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let path = dir.join("w.sqlite3");
    let owner = Store::open(&path).expect("the owner's store");
    let here = Store::open(&path).expect("this build's store");
    (dir, owner, here)
}

fn saved(owner: &Store, enabled: bool) -> Schedule {
    let input = ScheduleInput {
        project_id: "p".into(),
        title: Some("Triage".into()),
        prompt: "Triage the new issues.".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::Default,
        effort: None,
        via: Via::Subscription,
        worktree: true,
        when: When::Interval { minutes: 60 },
        enabled,
        max_runs_per_day: None,
        catch_up: true,
    };
    let schedule = Schedule::build(input, "s_1".into(), None, Some("t_agent".into()), 0, &Utc).expect("valid");
    owner.save_schedule(SCOPE, &schedule).expect("saved");
    schedule
}

fn read(store: &Store) -> Option<Schedule> {
    store.schedule("s_1").expect("read").map(|(_, schedule)| schedule)
}

#[test]
fn a_pause_here_reaches_the_owner_and_survives_its_racing_write() {
    let (dir, owner, here) = stores();
    let on = saved(&owner, true);
    // The owner's tick read the schedule before the pause and saves it after: the check writes the pause again.
    pause_then(&here, SCOPE, "s_1", || {
        owner.save_schedule(SCOPE, &on).expect("the owner's write")
    })
    .expect("paused");
    let paused = read(&owner).expect("kept");
    assert!(!paused.enabled);
    assert_eq!(paused.next_run_at, None);
    // Off already: nothing to write. Another organization's schedule is not found.
    assert_eq!(pause_then(&here, SCOPE, "s_1", || panic!("no check")), Ok(()));
    assert!(pause_then(&here, "gw|other", "s_1", || {}).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_delete_here_stays_deleted_when_the_owner_wrote_the_row_back() {
    let (dir, owner, here) = stores();
    let on = saved(&owner, true);
    delete_then(&here, SCOPE, "s_1", || {
        owner.save_schedule(SCOPE, &on).expect("the owner's write")
    })
    .expect("deleted");
    assert_eq!(read(&owner), None);
    assert!(delete_then(&here, SCOPE, "s_1", || {}).is_err(), "gone already");
    let _ = std::fs::remove_dir_all(dir);
}
