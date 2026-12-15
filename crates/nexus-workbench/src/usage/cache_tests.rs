use super::*;

#[test]
fn cooldown_expires_one_minute_after_completion_or_reservation() {
    let mut round = Round {
        started_at: Stamp(1_000),
        checked_at: None,
        timed_out: false,
        plans: vec![],
    };
    let at = |ms| DateTime::from_timestamp_millis(ms).expect("test time");
    assert!(round.fresh(at(60_999)));
    assert!(!round.fresh(at(61_000)));
    round.checked_at = Some(Stamp(6_000));
    assert!(round.fresh(at(65_999)));
    assert!(!round.fresh(at(66_000)));
    assert!(!round.fresh(at(999)));
}

#[tokio::test(start_paused = true)]
async fn waits_only_until_the_deadline_for_another_round() {
    let dir = tempfile::tempdir().expect("cache folder");
    let start = Instant::now();
    let deadline = start + Duration::from_secs(1);
    let held = lock(dir.path(), deadline).await.expect("first lock");
    let error = lock(dir.path(), deadline).await.expect_err("exclusive lock held");
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert_eq!(Instant::now(), deadline);
    drop(held);
    lock(dir.path(), deadline).await.expect("lock released");
}
