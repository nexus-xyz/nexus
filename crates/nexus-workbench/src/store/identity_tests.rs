use super::{custom::*, tests::record, *};

fn text(scope: &str, profile: &str) -> WbEvent {
    WbEvent::Text {
        id: scope.into(),
        text: profile.into(),
        parent: None,
    }
}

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

#[test]
fn old_readers_cannot_find_custom_history() -> Result<()> {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = dir.join("workbench.sqlite3");
    let store = Store::open(&path)?;
    let mut keys = Vec::new();
    for (scope, profile, status) in [
        ("s", "one", ThreadStatus::Starting),
        ("s", "two", ThreadStatus::Running),
        ("other", "one", ThreadStatus::Approval),
    ] {
        let key = Transcript {
            scope: scope.into(),
            profile: profile.into(),
            native_id: "same".into(),
        };
        let thread = CustomThread {
            transcript: key.clone(),
            revision: "r1".into(),
            project_id: "p".into(),
            title: "local".into(),
            status,
        };
        store.insert_custom(&thread)?;
        assert!(store.insert_custom(&thread).is_err());
        assert_eq!(store.append_custom(&key, 1, &text(scope, profile), status)?, 1);
        keys.push(key);
    }
    for status in [ThreadStatus::Starting, ThreadStatus::Running, ThreadStatus::Approval] {
        let mut builtin = record(status.as_str(), "s");
        builtin.summary.status = status;
        store.insert_thread(&builtin)?;
    }
    drop(store);
    // Open a bare connection so no current reader filter can hide a legacy row.
    let old = Connection::open(&path).map_err(sql)?;
    for query in [
        "select id from threads where scope='s' order by updated_at desc",
        "select id from threads where status in ('starting','running','approval')",
    ] {
        let mut ids = old
            .prepare(query)
            .map_err(sql)?
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql)?;
        ids.sort();
        assert_eq!(ids, ["approval", "running", "starting"]);
    }
    for table in [
        "events",
        "cli_transcripts",
        "session_sync_threads",
        "session_sync_outbox",
    ] {
        assert_eq!(
            old.query_row(&format!("select count(*) from {table}"), [], |row| row.get::<_, i64>(0))
                .map_err(sql)?,
            0
        );
    }
    drop(old);
    let store = Store::open(&path)?;
    assert_eq!(store.busy_threads()?.len(), 3);
    assert_eq!(store.custom_threads("s")?.len(), 2);
    for key in &keys {
        let events = store.custom_events(key)?;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].body, text(&key.scope, &key.profile));
    }
    let priced = WbEvent::TurnEnd {
        turn_id: "t".into(),
        status: crate::event::TurnStatus::Completed,
        cost_usd: Some(0.1),
        duration_ms: 1,
        error: None,
        cursor: None,
    };
    assert!(store.append_custom(&keys[1], 2, &priced, ThreadStatus::Idle).is_err());
    let id = store
        .db
        .query_row(
            "select id from custom_threads where scope='s' and profile='one'",
            [],
            |row| row.get::<_, String>(0),
        )
        .map_err(sql)?;
    store.sync_register(
        &id,
        &crate::session_sync::Identity {
            scope: "s".into(),
            user: "u".into(),
        },
    )?;
    assert!(store.sync_target(&id)?.is_none());
    store.delete_custom(&keys[0])?;
    drop(store);
    let store = Store::open(&path)?;
    assert!(store.custom_events(&keys[0]).is_err());
    for key in &keys[1..] {
        assert_eq!(store.custom_events(key)?[0].body, text(&key.scope, &key.profile));
    }
    assert_eq!(
        store
            .db
            .query_row("select count(*) from custom_events", [], |row| row.get::<_, i64>(0))
            .map_err(sql)?,
        2
    );
    drop(store);
    std::fs::remove_dir_all(dir).map_err(sql)
}
