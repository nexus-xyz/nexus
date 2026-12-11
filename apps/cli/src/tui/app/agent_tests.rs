use super::*;
use crate::{style::Style, tui::view::Theme};

#[test]
fn always_allow_for_remember_does_not_allow_commands_or_other_tools() {
    let mut app = App::new(
        Theme::new(Style::new(false), None),
        "nexus/auto".into(),
        None,
        Vec::new(),
    );
    let tool = |name: &str| Ask::Tool {
        name: name.into(),
        input: "{}".into(),
    };
    let command = || Ask::Run {
        command: "cargo test".into(),
    };

    assert_eq!(app.ask(tool("remember")), None);
    assert_eq!(
        app.approval_key(&Key::Char('a')),
        Some(Command::Decide(Decision::Always))
    );
    assert_eq!(app.ask(tool("remember")), Some(Command::Decide(Decision::Allow)));
    assert_eq!(app.ask(command()), None);
    assert_eq!(
        app.approval_key(&Key::Char('a')),
        Some(Command::Decide(Decision::Always))
    );
    assert_eq!(app.ask(command()), Some(Command::Decide(Decision::Allow)));
    assert_eq!(app.ask(tool("forget")), None);
}
