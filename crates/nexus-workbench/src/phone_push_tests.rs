use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

fn answered(status: u16) -> nexus_client::Error {
    nexus_client::error::core_error(status, &json!({})).into()
}

#[test]
fn a_404_or_503_stops_the_calls_for_an_hour_and_other_failures_do_not() {
    let now = Instant::now();
    let pause = Pause::default();
    assert!(!pause.failed(&answered(500), now));
    assert!(!pause.failed(
        &nexus_client::Error::Transport(nexus_client::error::Transport::Timeout),
        now
    ));
    assert!(!pause.holds(now));
    assert!(pause.failed(&answered(404), now));
    assert!(pause.holds(now + Duration::from_secs(59 * 60)));
    assert!(!pause.holds(now + PAUSE), "an hour on, the calls go again");
    let pause = Pause::default();
    assert!(pause.failed(&answered(503), now));
    assert!(pause.holds(now));
}
