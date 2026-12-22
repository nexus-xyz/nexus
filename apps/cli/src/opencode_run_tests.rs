use super::*;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

#[test]
fn only_a_tui_run_gets_a_private_server() {
    assert!(starts_tui(&args(&[])));
    assert!(
        starts_tui(&args(&["--prompt", "run", "src"])),
        "a folder, after a flag's value"
    );
    assert!(starts_tui(&args(&["-s", "ses_1", "--auto"])));
    for other in [
        &["run", "hello"][..],
        &["auth", "list"],
        &["--server", "http://127.0.0.1:4096"],
        &["--standalone"],
        &["--version"],
    ] {
        assert!(!starts_tui(&args(other)), "{other:?}");
    }
}

#[test]
fn a_new_tui_run_gets_a_session_id_the_cli_picks() {
    let Conversation::New(id) = conversation(&args(&["--auto"])) else {
        panic!("a new session");
    };
    assert!(is_session_id(&id), "{id}");
    assert_eq!(
        conversation(&args(&["--session", "ses_abc"])),
        Conversation::Known("ses_abc".into())
    );
    assert_eq!(
        conversation(&args(&["--session=ses_abc"])),
        Conversation::Known("ses_abc".into())
    );
    assert_eq!(conversation(&args(&["-c"])), Conversation::Unknown);
    assert_eq!(conversation(&args(&["run", "hi"])), Conversation::Unknown);
}

#[test]
fn a_tui_run_starts_on_its_own_private_server() {
    let run = args(&["--auto", "-c", "src"]);
    assert_eq!(standalone_args(&run), args(&["--standalone", "--auto", "-c", "src"]));
}
