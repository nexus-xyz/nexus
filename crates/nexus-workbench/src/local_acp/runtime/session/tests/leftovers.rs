use super::*;
use crate::run_mark::{self, RUN_VAR};

#[tokio::test]
async fn runtime_ends_a_marked_descendant_in_a_separate_session() {
    let fixture = Fixture::new();
    fixture.approve(false);
    let wb = fixture.workbench();
    let mut process = fixture.fresh(&wb).await;
    ready(&mut process).await;

    process
        .prompt("detached-descendant".into())
        .expect("start the detached fixture");
    turn(&mut process, TurnStatus::Completed).await;

    let trace = fixture.trace();
    let child = trace
        .iter()
        .find(|row| row["detached_pid"].is_u64())
        .expect("the peer recorded the detached child");
    let pid = u32::try_from(child["detached_pid"].as_u64().expect("child PID")).expect("PID fits in u32");
    let mark = child["run_mark"].as_str().expect("the peer received a run mark");
    assert_eq!(run_mark::owner(mark).map(|(pid, _)| pid), Some(std::process::id()));
    assert_eq!(nexus_process_tree::env_value(pid, RUN_VAR).as_deref(), Some(mark));

    process.stop().await.expect("stop the custom peer");
    timeout(run_mark::LEFTOVER_GRACE + Duration::from_secs(3), async {
        while nexus_process_tree::env_value(pid, RUN_VAR).as_deref() == Some(mark) {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("the detached process must end with the run");
}
