use super::*;

const APP: u32 = 100;

fn process(pid: u32, ppid: u32, program: &str, args: &[&str], session: Option<&str>) -> Facts {
    let comm: String = program.chars().take(15).collect();
    Facts {
        pid,
        ppid,
        comm,
        program: program.to_string(),
        args: args.iter().map(|arg| arg.to_string()).collect(),
        session: session.map(str::to_string),
    }
}

/// The tree seen on a Linux desktop: the app, CEF, two Claude Code sessions, a build in one of them and a command
/// that the app ran for a terminal.
fn desktop() -> Vec<Facts> {
    vec![
        process(1, 0, "systemd", &[], None),
        process(APP, 1, "nexus-desktop-gpui", &[], None),
        process(101, APP, "nexus-desktop-gpui", &["--type=zygote", "--no-sandbox"], None),
        process(102, 101, "nexus-desktop-gpui", &["--type=renderer"], None),
        process(103, APP, "nexus-desktop-gpui", &["--nexus-web-host"], None),
        process(200, APP, "claude", &["--mcp-config={}"], Some("t_a")),
        process(201, 200, "nexus-desktop-gpui", &["--mcp"], Some("t_a")),
        process(202, 200, "nexus-desktop-gpui", &["--browser-mcp"], Some("t_a")),
        process(203, 200, "redline", &["mcp"], Some("t_a")),
        process(204, 200, "zsh", &["-c", "cargo build"], Some("t_a")),
        process(205, 204, "cargo", &["build"], Some("t_a")),
        process(206, 205, "rustc", &["--crate-name", "gpui"], Some("t_a")),
        process(207, 205, "build-script-build", &[], Some("t_a")),
        process(208, 206, "cc", &["-fuse-ld=mold"], Some("t_a")),
        process(300, APP, "claude", &[], Some("t_b")),
        process(400, APP, "zsh", &["-lc", "ls"], None),
        process(500, 1, "brave", &["--type=renderer"], None),
        process(501, 1, "cargo", &["build"], None),
    ]
}

fn role_of(roles: &HashMap<u32, (Role, Option<String>)>, pid: u32) -> (Role, Option<&str>) {
    let (role, session) = &roles[&pid];
    (*role, session.as_deref())
}

#[test]
fn the_app_its_web_processes_and_its_mcp_helpers_are_nexus() {
    let roles = classify(&desktop(), Some(APP));
    assert_eq!(role_of(&roles, APP), (Role::App, None));
    assert_eq!(role_of(&roles, 101), (Role::Web, None));
    assert_eq!(role_of(&roles, 102), (Role::Web, None));
    assert_eq!(role_of(&roles, 103), (Role::Web, None));
    assert_eq!(role_of(&roles, 201), (Role::NexusMcp, Some("t_a")));
    assert_eq!(role_of(&roles, 202), (Role::NexusMcp, Some("t_a")));
}

#[test]
fn harnesses_and_their_work_belong_to_their_session() {
    let roles = classify(&desktop(), Some(APP));
    assert_eq!(role_of(&roles, 200), (Role::Harness, Some("t_a")));
    assert_eq!(role_of(&roles, 300), (Role::Harness, Some("t_b")));
    assert_eq!(role_of(&roles, 203), (Role::Tool, Some("t_a")));
    assert_eq!(role_of(&roles, 204), (Role::Tool, Some("t_a")));
}

#[test]
fn compilers_linkers_and_build_scripts_are_builds() {
    let roles = classify(&desktop(), Some(APP));
    for pid in [205, 206, 207, 208] {
        assert_eq!(role_of(&roles, pid), (Role::Build, Some("t_a")), "pid {pid}");
    }
}

#[test]
fn a_command_the_app_runs_without_a_session_is_a_tool_not_the_app() {
    let roles = classify(&desktop(), Some(APP));
    assert_eq!(role_of(&roles, 400), (Role::Tool, None));
}

#[test]
fn processes_outside_nexus_are_other_even_when_named_like_its_tools() {
    let roles = classify(&desktop(), Some(APP));
    assert_eq!(role_of(&roles, 500), (Role::Other, None));
    assert_eq!(role_of(&roles, 501), (Role::Other, None));
    assert_eq!(role_of(&roles, 1), (Role::Other, None));
}

#[test]
fn a_session_reaches_work_that_left_the_tree_by_its_environment() {
    // A build that a tmux server runs, outside the app's tree, still carries the session's id.
    let mut facts = desktop();
    facts.push(process(600, 1, "tmux", &["new-session"], None));
    facts.push(process(601, 600, "cargo", &["test"], Some("t_b")));
    let roles = classify(&facts, Some(APP));
    assert_eq!(role_of(&roles, 601), (Role::Build, Some("t_b")));
    assert_eq!(role_of(&roles, 600), (Role::Other, None));
}

#[test]
fn a_child_without_the_variable_inherits_its_ancestors_session() {
    let mut facts = desktop();
    facts.push(process(700, 206, "mold", &[], None));
    let roles = classify(&facts, Some(APP));
    assert_eq!(role_of(&roles, 700), (Role::Build, Some("t_a")));
}

#[test]
fn the_background_service_roots_its_agents() {
    let facts = vec![
        process(1, 0, "systemd", &[], None),
        process(10, 1, "nexus-desktop-gpui", &["service", "--socket", "x"], None),
        process(11, 10, "codex", &["exec"], None),
        process(12, 11, "bash", &["-c", "make"], None),
        process(13, 12, "make", &[], None),
    ];
    let roles = classify(&facts, None);
    assert_eq!(role_of(&roles, 10), (Role::Service, None));
    assert_eq!(role_of(&roles, 11), (Role::Harness, None));
    assert_eq!(role_of(&roles, 12), (Role::Tool, None));
    assert_eq!(role_of(&roles, 13), (Role::Build, None));
}

#[test]
fn a_harness_on_node_is_named_by_its_script() {
    let facts = vec![
        process(APP, 1, "nexus-desktop-gpui", &[], None),
        process(
            2,
            APP,
            "node",
            &["/usr/lib/node_modules/@openai/codex/bin/codex.js"],
            Some("t_c"),
        ),
        process(3, APP, "node", &["/home/me/.npm/claude-code/cli.js"], Some("t_d")),
        process(4, 2, "node", &["server.js"], Some("t_c")),
    ];
    let roles = classify(&facts, Some(APP));
    assert_eq!(role_of(&roles, 2), (Role::Harness, Some("t_c")));
    assert_eq!(role_of(&roles, 3), (Role::Harness, Some("t_d")));
    assert_eq!(role_of(&roles, 4), (Role::Tool, Some("t_c")));
}

#[test]
fn the_app_is_the_nexus_binary_without_subprocess_arguments() {
    let facts = desktop();
    assert_eq!(find_app(&facts, 9999), Some(APP));
    // The report runs as the Nexus binary too, and never finds itself.
    let mut only_report = vec![process(42, 1, "nexus-desktop-gpui", &["resources"], None)];
    assert_eq!(find_app(&only_report, 42), None);
    only_report.push(process(43, 1, "nexus-desktop-gpui", &[], None));
    assert_eq!(find_app(&only_report, 42), Some(43));
}
