//! A build that does not own the store turns a schedule off or deletes it in the store file the owner reads, and
//! writes again when the owner's own write put the old row back.

use chrono::Utc;

use super::*;
use crate::event::{PermissionMode, SessionAgent, Via};
use crate::schedules::{ScheduleInput, When};

const SCOPE: &str = "gw|acme";
const WHO: Who = Who {
    scope: SCOPE,
    sign_in: None,
};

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
        repo: None,
        when: When::Interval { minutes: 60 },
        enabled,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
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
    pause_then(&here, WHO, "s_1", || {
        owner.save_schedule(SCOPE, &on).expect("the owner's write")
    })
    .expect("paused");
    let paused = read(&owner).expect("kept");
    assert!(!paused.enabled);
    assert_eq!(paused.next_run_at, None);
    // Off already: nothing to write. Another organization's schedule is not found.
    assert_eq!(pause_then(&here, WHO, "s_1", || panic!("no check")), Ok(()));
    assert!(
        pause_then(
            &here,
            Who {
                scope: "gw|other",
                ..WHO
            },
            "s_1",
            || {}
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A schedule that moved to a local bot keeps its row: deleting it would leave the bot running, listed nowhere.
#[test]
fn a_moved_schedule_is_not_deleted_from_here() {
    let (dir, owner, here) = stores();
    let mut moved = saved(&owner, false);
    moved.moved = Some(crate::schedules::to_bots::Moved {
        bot_id: "bot_1".into(),
        trigger_id: "tr_1".into(),
        at: 0,
    });
    owner.save_schedule(SCOPE, &moved).expect("moved");
    let refused = delete_then(&here, WHO, "s_1", || panic!("no delete"));
    assert_eq!(refused, Err(crate::schedules::MOVED.to_string()));
    assert!(read(&owner).is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_delete_here_stays_deleted_when_the_owner_wrote_the_row_back() {
    let (dir, owner, here) = stores();
    let on = saved(&owner, true);
    delete_then(&here, WHO, "s_1", || {
        owner.save_schedule(SCOPE, &on).expect("the owner's write")
    })
    .expect("deleted");
    assert_eq!(read(&owner), None);
    assert!(delete_then(&here, WHO, "s_1", || {}).is_err(), "gone already");
    let _ = std::fs::remove_dir_all(dir);
}

/// The owner's app is signed in as one person, and this build as another: each reaches only what is theirs.
#[test]
fn another_persons_schedule_is_not_here() {
    let (dir, owner, here) = stores();
    for (identity, person) in [("a1", "Ada"), ("b1", "Bea")] {
        owner.set_sign_in_person(identity, Some(person)).expect("named");
    }
    let schedule = saved(&owner, true);
    owner.delete_schedule("s_1").expect("deleted");
    let ada = crate::session_owner::SessionOwner::new(SCOPE, crate::session_owner::Maker::Person("Ada".into()));
    owner.add_schedule(&ada, &schedule).expect("added");
    let who = |sign_in| Who {
        scope: SCOPE,
        sign_in: Some(sign_in),
    };
    assert_eq!(list(&here, who("a1")).expect("reads").len(), 1);
    assert_eq!(list(&here, who("b1")).expect("reads").len(), 0);
    assert!(pause_then(&here, who("b1"), "s_1", || {}).is_err());
    assert!(delete_then(&here, who("b1"), "s_1", || {}).is_err());
    assert!(read(&here).expect("still there").enabled);
    drop((owner, here));
    std::fs::remove_dir_all(dir).ok();
}
