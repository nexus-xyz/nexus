use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(FEEDBACK, "/v1/diagnostics/feedback");
    assert_eq!(FRAME_FAILURES, "/v1/diagnostics/frame-failures");
}
