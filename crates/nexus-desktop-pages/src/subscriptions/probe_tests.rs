use super::{Profiles, SessionAgent, usage};

#[test]
fn report_reads_only_existing_logins_and_normal_probes_adopt_before_listing() {
    let root = tempfile::tempdir().expect("temporary accounts root");
    let agent = SessionAgent::Claude;
    let agent_dir = root.path().join(agent.as_str());
    let existing = agent_dir.join("a_1");
    let discovered = agent_dir.join("a_2");
    std::fs::create_dir_all(existing).expect("create the existing account");
    let reads = |profiles: Profiles| {
        usage::prepare(
            [agent],
            |_| Some("fake-claude".into()),
            profiles.before_list(|accounts, installed| {
                assert_eq!(accounts, root.path());
                assert_eq!(installed, agent);
                std::fs::create_dir_all(&discovered).expect("adopt an account");
            }),
            |_| Default::default(),
            Some(root.path()),
            false,
        )
    };

    assert_eq!(
        reads(Profiles::Existing).logins(),
        &[(agent, None), (agent, Some("a_1".into()))]
    );
    assert!(!discovered.exists());
    assert_eq!(
        reads(Profiles::Discover).logins(),
        &[(agent, None), (agent, Some("a_1".into())), (agent, Some("a_2".into()))]
    );
    assert!(discovered.is_dir());
}
