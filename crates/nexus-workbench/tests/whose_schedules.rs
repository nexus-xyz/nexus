//! Two people of one organization share a computer, one after the other: each has their own schedules there.

use nexus_workbench::Workbench;
use nexus_workbench::schedules::trigger::Refusal;
use nexus_workbench::schedules::{CUT_RUN_WAITS, RunStatus, Schedule, ScheduleInput};

use crate::work_owner::{Shared, runs_end, schedule};

const HOUR: i64 = 3_600_000;

/// Which schedules the person sees, by id: two saved in the same millisecond come in either order.
fn shown(workbench: &Workbench) -> Vec<String> {
    let views = workbench.schedules().expect("schedules");
    let mut ids: Vec<_> = views.into_iter().map(|view| view.schedule.id).collect();
    ids.sort();
    ids
}

fn save(workbench: &Workbench, id: Option<&str>, input: ScheduleInput) -> Schedule {
    workbench.save_schedule(id, input, None).expect("saved").schedule
}

/// The sessions that its runs started, newest first.
fn started(workbench: &Workbench, id: &str) -> Vec<String> {
    let view = workbench.schedule_view_of(id).expect("schedule");
    view.schedule.runs.into_iter().filter_map(|run| run.thread_id).collect()
}

/// What each call answers for schedule `id`, with `it` in place of the id.
async fn refusals(shared: &Shared, workbench: &Workbench, id: &str) -> Vec<String> {
    let input = schedule(shared, "Something else");
    let refused = [
        workbench.schedule_view_of(id).expect_err("no view"),
        workbench.save_schedule(Some(id), input, None).expect_err("no edit"),
        workbench.pause_schedule(id).expect_err("no pause"),
        workbench.delete_schedule(id).expect_err("no delete"),
        workbench.set_schedule_webhook(id, true).await.expect_err("no webhook"),
        workbench.run_schedule_now(id).await.expect_err("no run"),
    ];
    refused.map(|error| error.replace(id, "it")).to_vec()
}

#[tokio::test]
async fn each_person_has_their_own_schedules() {
    let shared = Shared::new("whose-schedules").await;
    let ada = shared.start("ada_1").await;
    let timed = save(&ada, None, schedule(&shared, "Triage the new issues"));
    let due = timed.next_run_at.expect("a time");
    let hooked = save(&ada, None, schedule(&shared, "Read the call")).id;
    let secret = ada
        .set_schedule_webhook(&hooked, true)
        .await
        .expect("on")
        .expect("a token");
    let newer = save(&ada, None, schedule(&shared, "From a newer Nexus")).id;
    let mut adas = [timed.id.clone(), hooked.clone(), newer.clone()];
    adas.sort();
    assert_eq!(shown(&ada), adas);
    ada.shutdown().await;
    let unknown = "update schedules set body = json_set(body, '$.when', json('{\"kind\":\"cron\"}')) where id = ?1";
    assert_eq!(shared.db().execute(unknown, [&newer]).expect("written"), 1);
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    assert_eq!(shown(&bea), Vec::<String>::new());
    let never = refusals(&shared, &bea, "s_never").await;
    for id in &adas {
        assert_eq!(refusals(&shared, &bea, id).await, never);
    }
    let waits = Err(Refusal::Failed(CUT_RUN_WAITS.into()));
    let called = bea.trigger_schedule(&hooked, &secret.token, None).await;
    assert_eq!(called.map(|session| session.id), waits);
    for late in 0..3 {
        bea.run_schedules(due + late * HOUR).await;
    }
    assert_eq!(shared.launches(), before, "nothing starts on Bea's account");
    let beas = save(&bea, None, schedule(&shared, "Water the plants")).id;
    assert_eq!(shown(&bea), std::slice::from_ref(&beas));
    bea.shutdown().await;

    // Another sign-in of Ada's. Three times passed, and one run catches up.
    let ada = shared.start("ada_2").await;
    assert_eq!(shown(&ada), adas);
    let now = due + 3 * HOUR;
    ada.run_schedules(now).await;
    ada.run_schedules(now).await;
    assert_eq!(started(&ada, &timed.id).len(), 1);
    let view = ada.schedule_view_of(&timed.id).expect("schedule").schedule;
    let waited: Vec<_> = view
        .runs
        .iter()
        .filter(|run| run.status == RunStatus::Skipped)
        .collect();
    assert_eq!(waited.len(), 1, "it says once that it waited");
    assert_eq!(waited[0].note.as_deref(), Some(CUT_RUN_WAITS));
    runs_end(&ada, &[&timed.id, &hooked]).await;
    let session = started(&ada, &timed.id).remove(0);
    assert!(ada.holds_session(&session).expect("reads"));
    // An edit leaves it Ada's.
    save(&ada, Some(&timed.id), schedule(&shared, "Triage the old issues"));
    ada.shutdown().await;

    let bea = shared.start("bea_2").await;
    assert_eq!(shown(&bea), [beas]);
    assert!(!bea.holds_session(&session).expect("reads"));
    bea.shutdown().await;
}
