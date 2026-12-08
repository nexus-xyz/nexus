//! Phone control through a failed policy read: the last policy read holds for a short grace, then it fails closed.
use super::*;
use crate::session_sync::control_loop::POLICY_GRACE;

/// A fixture with Phone control on.
fn controlled() -> Fixture {
    let f = Fixture::new();
    f.backend.controls.store(true, Ordering::SeqCst);
    f.wb.set_code_control(true).expect("on");
    f
}

fn reads(backend: &FakeBackend) -> usize {
    backend.inbox_reads.load(Ordering::SeqCst)
}

#[tokio::test(start_paused = true)]
async fn a_brief_policy_read_failure_keeps_phone_control_on_and_a_lasting_one_turns_it_off() {
    let f = controlled();
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 1);
    // Gateway's settings read fails: the policy read a moment ago still holds.
    f.backend.policy_failure.store(true, Ordering::SeqCst);
    tokio::time::advance(POLICY_GRACE - Duration::from_secs(1)).await;
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 2, "a brief failure leaves Phone control on");
    // The failure outlasts the grace: off, as an unreadable policy must be.
    tokio::time::advance(Duration::from_secs(1)).await;
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 2);
    // A successful read starts the grace again.
    f.backend.policy_failure.store(false, Ordering::SeqCst);
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 3);
}

#[tokio::test(start_paused = true)]
async fn a_policy_that_keeps_content_here_turns_phone_control_off_at_once() {
    let f = controlled();
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 1);
    // One policy read serves every run for a pass (2 seconds): the change applies at the next pass.
    *f.backend.policy.lock().expect("policy") = ContentPolicy::NeverLeaves;
    tokio::time::advance(Duration::from_secs(2)).await;
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 1);
    // A failure after it does not bring back the older policy.
    f.backend.policy_failure.store(true, Ordering::SeqCst);
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 1);
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_never_uses_another_person_s_policy() {
    let f = controlled();
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&f.backend), 1);
    let other = FakeBackend::new("user-b");
    other.controls.store(true, Ordering::SeqCst);
    *f.host.0.lock().expect("backend") = Some(other.clone());
    f.wb.set_code_control(true).expect("on for user-b");
    other.policy_failure.store(true, Ordering::SeqCst);
    f.wb.control_sessions_once().await;
    assert_eq!(reads(&other), 0, "user-a's policy is not user-b's");
}
