use super::*;

fn entry(id: &str, kind: &str, reach: &str) -> DirectoryEntry {
    DirectoryEntry {
        id: id.into(),
        kind: kind.into(),
        title: format!("Session {id}"),
        status: Some("idle".into()),
        project_name: Some("acme/web".into()),
        computer_id: Some("cmp_studio".into()),
        online: true,
        reach: reach.into(),
    }
}

#[test]
fn the_app_gets_sessions_elsewhere_without_its_own_or_ended_ones() {
    let directory = [
        entry("t_here", "local", "direct"),
        entry("t_studio", "local", "held"),
        entry("cs_done", "cloud", "ended"),
        entry("br_1", "bot_run", "direct"),
    ];
    let here = HashSet::from(["t_here".to_string()]);
    let sessions = listed(&directory, &here);
    let seen: Vec<_> = sessions
        .iter()
        .map(|session| (session.id.as_str(), session.kind.as_str(), session.reach.as_str()))
        .collect();
    assert_eq!(seen, [("t_studio", "local", "held"), ("br_1", "botRun", "direct")]);
}
