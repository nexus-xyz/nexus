use super::*;

fn process(pid: u32, parent: u32, session: u32) -> Process {
    Process { pid, parent, session }
}

/// Session 100 is a command the person wrote in `t_a`, 200 a command an agent wrote in `t_b`.
fn leads(session: u32) -> Option<Leads> {
    match session {
        100 => Some(Leads {
            thread: "t_a".into(),
            person: true,
        }),
        200 => Some(Leads {
            thread: "t_b".into(),
            person: false,
        }),
        _ => None,
    }
}

#[test]
fn the_nearest_session_that_a_command_leads_names_the_caller() {
    // The shim (40) in the CLI's session (100), which the person's command leads.
    let person = [process(40, 30, 100), process(30, 100, 100), process(100, 1, 100)];
    assert_eq!(resolve(&person, leads, None), Caller::Person { thread: "t_a".into() });
    // A daemon that left the agent's command's session: its parent is still in it. A variable does not change it.
    let agent = [process(50, 45, 50), process(45, 200, 200)];
    assert_eq!(
        resolve(&agent, leads, Some("t_a")),
        Caller::Agent { thread: "t_b".into() }
    );
}

#[test]
fn a_variable_alone_names_a_session_at_the_agents_level() {
    let chain = [process(70, 60, 60), process(60, 1, 60)];
    assert_eq!(
        resolve(&chain, leads, Some("t_a")),
        Caller::Agent { thread: "t_a".into() }
    );
    assert_eq!(resolve(&chain, leads, Some("  ")), Caller::Unknown);
    assert_eq!(resolve(&chain, leads, None), Caller::Unknown);
    assert_eq!(resolve(&[], leads, None), Caller::Unknown);
}

#[test]
fn stat_fields_count_after_the_programs_name() {
    let stat = "4242 (my (odd) cli) S 4200 4242 4100 34816 4242 4194560 1 0 0 0";
    assert_eq!(parse_stat(4242, stat), Some(process(4242, 4200, 4100)));
    assert_eq!(parse_stat(1, "garbage"), None);
}

#[test]
fn the_session_variable_is_read_from_the_environment() {
    let environ = b"PATH=/usr/bin\0NEXUS_SESSION_IDX=no\0NEXUS_SESSION_ID=cs_1\0HOME=/h\0";
    assert_eq!(said_in(environ).as_deref(), Some("cs_1"));
    assert_eq!(said_in(b"PATH=/usr/bin\0"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn this_process_and_its_parents_are_read_from_proc() {
    let chain = chain_of(std::process::id());
    assert_eq!(chain.first().map(|process| process.pid), Some(std::process::id()));
    assert!(chain.windows(2).all(|pair| pair[0].parent == pair[1].pid));
}
