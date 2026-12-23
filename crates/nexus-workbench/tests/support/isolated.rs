//! Run a test with a fresh process-wide cache, including under `cargo test`.

use nexus_workbench::process;

/// The parent checks the child result. Only the child runs the fixture.
pub async fn in_test_process(test: &str) -> bool {
    const MARKER: &str = "NEXUS_WORKBENCH_ISOLATED_TEST";
    if std::env::var(MARKER).as_deref() == Ok(test) {
        return true;
    }

    let output = process::async_command(std::env::current_exe().expect("test executable"))
        .args(["--exact", test, "--test-threads=1"])
        .env(MARKER, test)
        .output()
        .await
        .expect("run the isolated test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("running 1 test"),
        "isolated test {test}: {}\n{stdout}\n{stderr}",
        output.status,
    );
    false
}
