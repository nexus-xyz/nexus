//! An agent's command reaches cmd as written, quotes included (#3856). These start real processes in cmd.
use serde_json::json;

use super::run_fixture::{THREAD, finish, workbench};

/// Runs `command` as the agent and returns its exit code and output.
async fn run(command: &str) -> (Option<i64>, String) {
    let wb = workbench("auto");
    let run = wb
        .terminal(THREAD, "run", json!({"command":command, "request_id":"one"}), false)
        .await
        .expect("run the agent's command");
    let (read, output) = finish(&wb, &run["id"]).await;
    (read["terminal"]["exitCode"].as_i64(), output)
}

#[tokio::test]
async fn quoted_arguments_reach_the_program_without_backslashes() {
    let (code, output) = run(r#"echo "two words" & echo "a & b" "x | y" (paren) ^& end"#).await;
    assert_eq!(code, Some(0), "{output:?}");
    assert!(output.contains(r#""two words""#), "{output:?}");
    assert!(output.contains(r#""a & b" "x | y" (paren) & end"#), "{output:?}");
    assert!(!output.contains(r#"\""#), "{output:?}");
}

#[tokio::test]
async fn a_quoted_powershell_command_runs() {
    let (code, output) = run(r#"powershell -NoProfile -Command "Write-Output ('[' + 'two words' + ']')""#).await;
    assert_eq!(code, Some(0), "{output:?}");
    assert!(output.contains("[two words]"), "{output:?}");
}

#[tokio::test]
async fn pipes_variables_and_nested_quotes_work_as_at_a_prompt() {
    let (code, output) =
        run(r#"echo [%TERM%] 100% | findstr 100 & cmd /d /c "echo "nested quotes" & echo done""#).await;
    assert_eq!(code, Some(0), "{output:?}");
    assert!(output.contains("[xterm-256color] 100%"), "{output:?}");
    assert!(output.contains(r#""nested quotes""#), "{output:?}");
    assert!(output.contains("done"), "{output:?}");
}

#[tokio::test]
async fn the_command_keeps_its_exit_code() {
    let (code, output) = run(r#"echo "x" & exit /b 7"#).await;
    assert_eq!(code, Some(7), "{output:?}");
}
