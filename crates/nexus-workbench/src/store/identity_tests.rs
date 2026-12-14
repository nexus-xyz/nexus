use super::{tests::record, *};

#[test]
fn built_in_identities_round_trip() -> Result<()> {
    let store = Store::in_memory()?;
    for agent in SessionAgent::ALL {
        for via in [Via::Nexus, Via::Subscription] {
            let id = format!("{}-{}", agent.as_str(), via.as_str());
            let mut saved = record(&id, "s");
            saved.summary.agent = agent;
            saved.summary.via = via;
            store.insert_thread(&saved)?;
            let read = store.thread(&id)?.expect("built-in").summary;
            assert_eq!((read.agent, read.via), (agent, via));
        }
    }
    assert_eq!(store.threads("s")?.len(), SessionAgent::ALL.len() * 2);
    Ok(())
}

#[test]
fn unknown_rows_are_display_only() -> Result<()> {
    let store = Store::in_memory()?;
    let mut good = record("known", "s");
    good.summary.status = ThreadStatus::Running;
    store.insert_thread(&good)?;
    for (agent, via) in [
        ("future", "nexus"),
        ("claude", "other"),
        ("future", "other"),
        #[cfg(not(feature = "grok"))]
        ("grok", "nexus"),
        #[cfg(not(feature = "opencode"))]
        ("opencode", "subscription"),
    ] {
        let id = format!("{agent}-{via}");
        let mut bad = record(&id, "s");
        bad.summary.status = ThreadStatus::Running;
        bad.summary.parent_thread_id = Some("known".into());
        store.insert_thread(&bad)?;
        store
            .db
            .execute(
                "update threads set agent=?2, via=?3 where id=?1",
                params![id, agent, via],
            )
            .map_err(sql)?;
        store.open_session(&id, &id, 1)?;
        assert!(store.save_thread(&bad).is_err());
        assert!(store.thread(&id).is_err());
        let reader = store.reader();
        assert!(reader.thread(&id).is_err());
        let raw = reader
            .unknown_threads("s")?
            .into_iter()
            .find(|row| row.id == id)
            .expect("raw identity");
        assert_eq!((raw.agent.as_str(), raw.via.as_str()), (agent, via));
    }
    assert!(store.open_sessions()?.is_empty());
    assert_eq!(store.threads("s")?.len(), 1);
    assert_eq!(store.busy_threads()?[0].summary.id, "known");
    assert_eq!(store.busy_threads()?.len(), 1);
    assert!(store.children("known")?.is_empty());
    assert!(store.linked_threads()?.is_empty());
    Ok(())
}
