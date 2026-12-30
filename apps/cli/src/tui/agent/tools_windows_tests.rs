//! `run_command` hands cmd the command as typed at its prompt (#3932).

use super::*;

fn run(command: &str) -> (Option<i32>, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("nexus-agent-cmd-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("workspace");
    std::fs::write(dir.join("a b.txt"), "spaced name\r\n").expect("file");
    let (exit, output) = run_command(&dir, command, COMMAND_TIMEOUT).expect("the command ran");
    let _ = std::fs::remove_dir_all(dir);
    (exit, output.lines().map(|line| line.trim_end().to_string()).collect())
}

#[test]
fn quotes_reach_cmd_as_written() {
    assert_eq!(run(r#"echo "two words""#), (Some(0), vec![r#""two words""#.into()]));
    assert_eq!(run(r#"type "a b.txt""#), (Some(0), vec!["spaced name".into()]));
}

#[test]
fn a_command_that_starts_and_ends_with_quotes_keeps_them() {
    assert_eq!(
        run(r#""%COMSPEC%" /D /C "echo nested & echo again""#),
        (Some(0), vec!["nested".into(), "again".into()])
    );
}

#[test]
fn pipes_and_ampersands_are_cmd_operators() {
    assert_eq!(run("echo piped| findstr piped"), (Some(0), vec!["piped".into()]));
    assert_eq!(run("echo one& echo two"), (Some(0), vec!["one".into(), "two".into()]));
    assert_eq!(run(r#"echo "a | b & c""#), (Some(0), vec![r#""a | b & c""#.into()]));
}

#[test]
fn percent_signs_expand_once_as_at_a_prompt() {
    let comspec = std::env::var("COMSPEC").expect("Windows sets COMSPEC");
    assert_eq!(run("echo %COMSPEC%"), (Some(0), vec![comspec]));
    assert_eq!(
        run("echo 100% %NEXUS_UNSET_VARIABLE%"),
        (Some(0), vec!["100% %NEXUS_UNSET_VARIABLE%".into()])
    );
}

#[test]
fn the_exit_code_is_the_commands() {
    assert_eq!(run("exit /b 7"), (Some(7), vec![]));
    assert_eq!(run(r#"findstr missing "a b.txt""#).0, Some(1));
}
