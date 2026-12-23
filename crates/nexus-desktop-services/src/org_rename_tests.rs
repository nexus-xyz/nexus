use super::*;
use rusqlite::Connection;

const GW: &str = "https://gw.test";

// The test needs a store with the real schema; nothing else holds its lock here.
#[allow(clippy::disallowed_methods)]
fn dirs() -> (tempfile::TempDir, Dirs) {
    let temp = tempfile::tempdir().expect("test setup");
    let dirs = Dirs {
        data: temp.path().join("data"),
        own: temp.path().join("own"),
        settings: Some(temp.path().join("settings")),
    };
    for dir in [&dirs.data, &dirs.own, dirs.settings.as_ref().expect("test setup")] {
        std::fs::create_dir_all(dir).expect("test setup");
    }
    drop(
        nexus_workbench::store::Store::open(&dirs.data.join(nexus_workbench::reader::STORE_FILE)).expect("test setup"),
    );
    (temp, dirs)
}

fn db(dirs: &Dirs) -> Connection {
    Connection::open(dirs.data.join(nexus_workbench::reader::STORE_FILE)).expect("test setup")
}

fn session(dirs: &Dirs, id: &str, org: &str) {
    db(dirs)
        .execute(
            "insert into threads (id, project_id, scope, title, agent, permission_mode, via, status, native_id,
             created_at, updated_at) values (?1, 'p1', ?2, ?1, 'claude', 'default', 'subscription', 'idle', '', 1, 1)",
            [id, &format!("{GW}|{org}")],
        )
        .expect("test setup");
}

fn sessions(dirs: &Dirs, org: &str) -> Vec<String> {
    let db = db(dirs);
    let mut statement = db
        .prepare("select id from threads where scope = ?1 order by id")
        .expect("test setup");
    statement
        .query_map([format!("{GW}|{org}")], |row| row.get(0))
        .expect("test setup")
        .collect::<Result<_, _>>()
        .expect("test setup")
}

fn json(file: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(file).expect("test setup")).expect("test setup")
}

fn rename(from: &str, to: &str) -> Rename {
    Rename {
        gateway: GW.into(),
        from: from.into(),
        to: to.into(),
        person: Some("person-1".into()),
        marker: Some("marker-1".into()),
    }
}

/// #2381: `carry` deletes the old handle's project link rows, which the window wrote under the Projects mode's key.
#[test]
fn a_rename_deletes_the_old_handles_project_link_rows() {
    let (_temp, dirs) = dirs();
    let link = |handle: &str, local: &str| {
        db(&dirs)
            .execute(
                "insert into project_links (gateway, gateway_project_id, repo_key, local_project_id, manual, linked_at, rev)
                 values (?1, 'web', 'github.com/acme/web', ?2, 1, 1, 1)",
                [format!("{GW}|person-1|{handle}"), local.to_string()],
            )
            .expect("test setup");
    };
    link("nexus-old", "l1");
    link("nexus-xyz", "l2");
    let count = |handle: &str| -> i64 {
        db(&dirs)
            .query_row(
                "select count(*) from project_links where gateway = ?1",
                [format!("{GW}|person-1|{handle}")],
                |row| row.get(0),
            )
            .expect("test setup")
    };

    assert!(carry(&dirs, &rename("nexus-old", "nexus-xyz")).complete);

    assert_eq!(count("nexus-old"), 0);
    assert_eq!(count("nexus-xyz"), 1, "the new handle's row stays");
}

const SECTIONS: &str = r#"{"projects":[{"id":"p1"}],"filed":{"c1":"plain:p1"},
  "sections":[{"id":"default","name":"General"},{"id":"s2","name":"Q4"}]}"#;

#[test]
fn a_rename_keeps_every_session_section_and_draft_visible() {
    let (_temp, dirs) = dirs();
    session(&dirs, "t1", "nexus-xyz");
    session(&dirs, "t2", "nexus-xyz");
    let groups = dirs.own.join(GROUPS_FILE);
    std::fs::write(&groups, format!(r#"{{"nexus-xyz":{SECTIONS}}}"#)).expect("test setup");
    std::fs::write(
        dirs.own.join(MODES_FILE),
        format!(r#"{{"{GW}|person-1|nexus-xyz":"gateway","{GW}|person-1|other":"local"}}"#),
    )
    .expect("test setup");
    std::fs::write(
        dirs.own.join(ACCOUNTS_FILE),
        format!(r#"{{"{GW}|m":"{GW}|person-1|nexus-xyz"}}"#),
    )
    .expect("test setup");
    let draft = |org: &str| {
        let scope = nexus_workbench::composer_drafts::storage_scope(GW, org, Some("marker-1")).expect("test setup");
        dirs.settings
            .as_ref()
            .expect("test setup")
            .join("composer-drafts")
            .join(scope)
    };
    std::fs::create_dir_all(draft("nexus-xyz")).expect("test setup");
    std::fs::write(draft("nexus-xyz").join("drafts.json"), "{}").expect("test setup");

    assert_eq!(
        carry(&dirs, &rename("nexus-xyz", "nexus")),
        Carried {
            shown: true,
            complete: true
        }
    );

    assert_eq!(sessions(&dirs, "nexus"), ["t1", "t2"]);
    assert!(sessions(&dirs, "nexus-xyz").is_empty());
    let all = json(&groups);
    assert_eq!(
        all["nexus"],
        serde_json::from_str::<Value>(SECTIONS).expect("test setup")
    );
    assert!(all.get("nexus-xyz").is_none());
    let modes = json(&dirs.own.join(MODES_FILE));
    assert_eq!(modes[format!("{GW}|person-1|nexus")], "gateway");
    assert_eq!(modes[format!("{GW}|person-1|other")], "local");
    assert_eq!(
        json(&dirs.own.join(ACCOUNTS_FILE))[format!("{GW}|m")],
        format!("{GW}|person-1|nexus")
    );
    assert!(draft("nexus").join("drafts.json").exists());
    assert!(!draft("nexus-xyz").exists());

    // Again: nothing more to move.
    assert_eq!(
        carry(&dirs, &rename("nexus-xyz", "nexus")),
        Carried {
            shown: false,
            complete: true
        }
    );
    assert_eq!(sessions(&dirs, "nexus"), ["t1", "t2"]);
}

#[test]
fn the_new_handles_own_sections_stay_but_a_first_reads_empty_ones_give_way() {
    let (_temp, dirs) = dirs();
    let groups = dirs.own.join(GROUPS_FILE);
    let fresh = r#"{"projects":[],"filed":{},"sections":[{"id":"default","name":"General"}]}"#;
    std::fs::write(&groups, format!(r#"{{"old":{SECTIONS},"new":{fresh}}}"#)).expect("test setup");
    carry(&dirs, &rename("old", "new"));
    assert_eq!(json(&groups)["new"]["sections"][1]["id"], "s2");

    let made = r#"{"projects":[{"id":"mine"}],"filed":{}}"#;
    std::fs::write(&groups, format!(r#"{{"old":{SECTIONS},"new":{made}}}"#)).expect("test setup");
    carry(&dirs, &rename("old", "new"));
    let all = json(&groups);
    assert_eq!(all["new"]["projects"][0]["id"], "mine");
    assert_eq!(all["old"]["projects"][0]["id"], "p1");
}

/// #2099 step 4: when both handles have groups, the old handle's folder picks join the new handle's. A folder the new
/// handle has a pick for keeps it, at a revision above every old one, so the window sends it again and it replaces the
/// new handle's older row. A later sign-in merges nothing again.
#[test]
fn the_old_handles_folder_picks_join_the_new_handles_groups() {
    let (_temp, dirs) = dirs();
    let groups = dirs.own.join(GROUPS_FILE);
    let old = serde_json::json!({
        "projects": [{"id": "p1"}],
        "gateway_links": {"a": "g1", "b": "g2"},
        "gateway_linked_at": {"a": 10, "b": 20},
        "gateway_link_revs": {"a": 3, "b": 5},
        "gateway_drops": {"c": 4},
        "pick_rev": 5
    });
    let new = serde_json::json!({
        "projects": [{"id": "mine"}],
        "gateway_links": {"b": "g9"},
        "gateway_link_revs": {"b": 1},
        "pick_rev": 1
    });
    write_json(&groups, &serde_json::json!({"old": old, "new": new})).expect("test setup");

    assert!(carry(&dirs, &rename("old", "new")).shown);
    let all = json(&groups);
    let merged = &all["new"];
    assert_eq!(merged["projects"][0]["id"], "mine", "the new handle's groups stay");
    assert_eq!(merged["gateway_links"], serde_json::json!({"a": "g1", "b": "g9"}));
    assert_eq!(merged["gateway_linked_at"], serde_json::json!({"a": 10}));
    assert_eq!(merged["gateway_link_revs"], serde_json::json!({"a": 3, "b": 6}));
    assert_eq!(merged["gateway_drops"], serde_json::json!({"c": 4}));
    assert_eq!(merged["pick_rev"], 6);
    assert_eq!(
        all["old"],
        serde_json::json!({"projects": [{"id": "p1"}]}),
        "the picks left the old handle; the rest stays"
    );

    assert!(!carry(&dirs, &rename("old", "new")).shown, "nothing to merge again");
    assert_eq!(json(&groups), all);
}

#[test]
fn the_first_sign_in_lists_other_handles_and_later_ones_use_the_record() {
    let (_temp, dirs) = dirs();
    session(&dirs, "t1", "nexus-xyz");
    session(&dirs, "t2", "globex");
    std::fs::write(dirs.own.join(GROUPS_FILE), r#"{"initech":{},"nexus":{}}"#).expect("test setup");
    remember(&dirs, GW, "ten_globex", "globex").expect("test setup");

    let known = previous(&dirs, GW, "ten_nexus", "nexus");
    assert!(known.first);
    assert_eq!(known.recorded, None);
    // globex is another organization's handle: never asked about, never moved here.
    assert_eq!(known.others, ["initech", "nexus-xyz"]);

    remember(&dirs, GW, "ten_nexus", "nexus").expect("test setup");
    assert_eq!(previous(&dirs, GW, "ten_nexus", "nexus"), Known::default());

    // A later rename this app saw: the record names the old handle, and Gateway is not asked.
    let known = previous(&dirs, GW, "ten_nexus", "nexus-labs");
    assert_eq!(known.recorded.as_deref(), Some("nexus"));
    assert!(!known.first);
    assert!(known.others.is_empty());
}

#[test]
fn two_organizations_never_mix() {
    let (_temp, dirs) = dirs();
    session(&dirs, "a1", "acme");
    session(&dirs, "g1", "globex");
    std::fs::write(
        dirs.own.join(GROUPS_FILE),
        format!(r#"{{"acme":{SECTIONS},"globex":{{}}}}"#),
    )
    .expect("test setup");
    carry(&dirs, &rename("acme", "acme-inc"));
    assert_eq!(sessions(&dirs, "acme-inc"), ["a1"]);
    assert_eq!(sessions(&dirs, "globex"), ["g1"]);
    let all = json(&dirs.own.join(GROUPS_FILE));
    assert!(all.get("globex").is_some());
    assert!(all.get("acme").is_none());
}

#[test]
fn a_part_that_fails_leaves_the_move_incomplete() {
    let (_temp, dirs) = dirs();
    session(&dirs, "t1", "old");
    // A sidebar file that does not read: it stays as it is, and the move is not complete.
    std::fs::write(dirs.own.join(GROUPS_FILE), "{not json").expect("test setup");
    let carried = carry(&dirs, &rename("old", "new"));
    assert!(carried.shown);
    assert!(!carried.complete);
    assert_eq!(
        std::fs::read_to_string(dirs.own.join(GROUPS_FILE)).expect("test setup"),
        "{not json"
    );
}

/// Test seam: what runs inside [`move_groups`] between its read and its write, for the file it moves in.
type BeforeWrite = Box<dyn FnOnce() + Send>;
static BEFORE_WRITE: std::sync::Mutex<BTreeMap<PathBuf, BeforeWrite>> = std::sync::Mutex::new(BTreeMap::new());

pub(super) fn before_groups_write(file: &Path) {
    let hook = BEFORE_WRITE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(file);
    if let Some(hook) = hook {
        hook();
    }
}

/// #2099 step 2: a window's save that comes while the move holds the groups file in memory waits for the move, then
/// writes on top of it. Without the lock, the move's write took the save away.
#[test]
fn a_save_during_the_rename_move_waits_for_it_and_is_kept() {
    let temp = tempfile::tempdir().expect("test setup");
    let file = temp.path().join(GROUPS_FILE);
    write_json(&file, &serde_json::json!({"old": {"projects": [{"id": "p1"}]}})).expect("test setup");
    let (done, saved) = std::sync::mpsc::channel();
    let (handed, save) = std::sync::mpsc::channel();
    let at = file.clone();
    BEFORE_WRITE.lock().expect("seam").insert(
        file.clone(),
        Box::new(move || {
            // A window's save of another organization, under the lock `project_groups::save_at` takes.
            let save = std::thread::spawn(move || {
                // A slow disk can hold the move past `SAVE_WAIT`; the window would then save again.
                let _one = loop {
                    if let Ok(held) = crate::groups_file::lock_for_save() {
                        break held;
                    }
                };
                let mut all = read_object(&at).expect("read").expect("a file");
                all.insert("other".into(), serde_json::json!({"projects": [{"id": "p2"}]}));
                write_json(&at, &all).expect("write");
                let _ = done.send(());
            });
            // With the lock the save can't run before the move writes; without it, it lands here first.
            let _ = saved.recv_timeout(crate::groups_file::SAVE_WAIT / 3);
            handed.send(save).expect("test");
        }),
    );
    assert!(move_groups(&file, "old", "new").expect("move"));
    // The save runs once the move let go of the file.
    save.recv().expect("the save started").join().expect("the save");
    let all = json(&file);
    assert!(all.get("other").is_some(), "the window's save is kept: {all}");
    assert!(
        all.get("new").is_some() && all.get("old").is_none(),
        "the move is kept: {all}"
    );
}
