use std::os::fd::AsRawFd as _;

use nix::fcntl::{FcntlArg, FdFlag, fcntl};

use super::*;

#[runtime_test(flavor = "current_thread")]
pub async fn custom_peer_inherits_only_standard_descriptors() {
    let mut fixture = Fixture::new();
    fixture.values.insert("ACP_REPORT_FDS".into(), "1".into());
    fixture.approve(false);
    let wb = fixture.workbench();

    let control_trace = fixture.dir.path().join("unprotected.jsonl");
    let file = tempfile::tempfile_in(fixture.dir.path()).expect("open a descriptor in the parent");
    let fd = file.as_raw_fd();
    assert!(fd >= 3, "sentinel must be outside standard I/O");
    fcntl(&file, FcntlArg::F_SETFD(FdFlag::empty())).expect("make the sentinel inheritable");

    // Run the same peer without the ACP launcher to prove Python sees the sentinel.
    let control = process::Spawn {
        program: peer_path(false),
        args: Vec::new(),
        cwd: fixture.dir.path().into(),
        env: [
            ("PATH".into(), "/usr/bin:/bin".into()),
            (
                "ACP_TRACE".into(),
                control_trace.to_str().expect("UTF-8 trace path").into(),
            ),
            ("ACP_REPORT_FDS".into(), "1".into()),
        ]
        .into(),
    };
    let control = process::start(&control, process::prepare_exact(&control))
        .expect("start the peer without launch protection")
        .wait_with_output()
        .await
        .expect("reap the unprotected peer");
    assert!(control.status.success(), "{control:?}");
    let baseline = std::fs::read_to_string(&control_trace).expect("read the control trace");
    let baseline: Value =
        serde_json::from_str(baseline.lines().next().expect("control startup")).expect("decode the control trace");
    assert!(
        baseline["open_fds"]
            .as_array()
            .is_some_and(|fds| fds.contains(&json!(fd))),
        "the unprotected peer must inherit descriptor {fd}: {baseline}"
    );

    let mut peer = fixture.fresh(&wb).await;
    drop(file);
    ready(&mut peer).await;
    peer.stop().await.expect("stop the descriptor probe");

    let trace = fixture.trace();
    assert_eq!(
        trace[0]["open_fds"],
        json!([0, 1, 2]),
        "peer startup trace: {:?}",
        trace[0]
    );
}
