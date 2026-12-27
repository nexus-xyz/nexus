//! `signInEngine` on the service of a person's own computer, and whose folders `addProject` trusts there. The shared
//! scenarios run on a cloud machine, which signs itself in.

use std::sync::Arc;

use nexus_desktop_core::secrets::Vault;
use nexus_protocol::envelope::Call;
use nexus_protocol::hello::{Feature, Limits};
use nexus_protocol::ops;
use nexus_workbench::core_test::Facts;
use nexus_workbench::mcp_servers::Handed;
use nexus_workbench::session_choice::sign_in_identity;
use serde_json::{Value, json};

use super::calls::Client;
use super::commands::Running;
use crate::app_relay::{AppRelay, AppTools};
use crate::kept_sign_in::KeptSignIn;
use crate::own_account::Source as _;
use crate::server::{Peer, Server, SignInBody, tests::local_service};

fn client(server: &Arc<Server>, peer: Peer) -> Client {
    Client {
        place: super::place(server),
        server: server.clone(),
        peer,
        name: "Test app".into(),
        limits: Limits::default(),
        running: Running::new(),
        offers: Vec::new(),
    }
}

fn sign_in(token: &str, org: &str) -> Call {
    let args = json!({"gateway": "https://gateway.invalid/", "token": token, "org": org});
    serde_json::from_value(json!({"id": 1, "call": "signInEngine", "args": args})).expect("a call")
}

#[tokio::test]
async fn an_app_moves_the_service_to_an_account_and_its_settings_stay() {
    let server = local_service(true);
    let host = server.local.clone().expect("the computer's service");
    let relay = AppRelay::bind(server.hub.clone(), Arc::new(|| ("scope".into(), "me".into()))).expect("a relay");
    host.set_app_tools(AppTools::new("fixture".into(), relay));
    let servers: Handed = serde_json::from_value(json!({"opencodeAllowMcpReads": true})).expect("Settings");
    // As the desktop signs it in: with its settings.
    server
        .sign_in(&SignInBody {
            gateway: "https://gateway.invalid".into(),
            token: "nx_first".into(),
            scope: "https://gateway.invalid|acme".into(),
            device_key: None,
            mcp: Some(servers),
            accounts: None,
            branch_prefix: None,
        })
        .expect("the desktop's sign-in");
    let server = Arc::new(server);

    let app = client(&server, Peer::Local);
    assert_eq!(app.answer(sign_in("nx_second", "other")).await, Ok(Default::default()));
    assert_eq!(host.scope(), "https://gateway.invalid|other");
    assert_eq!(
        server.api.workbench().start_authority().scope,
        "https://gateway.invalid|other"
    );
    assert!(host.app_tools().expect("tools").opencode_allow_mcp_reads());

    // Gateway relays the person's other devices: none of them says whose service this is.
    let relayed = client(&server, Peer::Relayed);
    let refused = relayed.answer(sign_in("nx_third", "acme")).await;
    assert_eq!(
        refused.map_err(|error| Value::from(error.code)),
        Err("unknown_call".into())
    );
    assert_eq!(host.scope(), "https://gateway.invalid|other");
}

/// The service's own try to sign in can take seconds on a slow network. An app that signs it in does not wait for it,
/// and a call for the sessions does.
#[tokio::test(start_paused = true)]
async fn an_apps_sign_in_does_not_wait_for_the_services_own() {
    let server = Arc::new(local_service(true));
    server.local.as_ref().expect("the service").own_account().begins();
    let app = client(&server, Peer::Local);
    let list = || serde_json::from_value(json!({"id": 1, "call": "listSessions", "args": {}})).expect("a call");
    let soon = std::time::Duration::from_secs(1);
    let early = tokio::time::timeout(soon, app.answer(list())).await;
    assert!(early.is_err(), "whose sessions? {early:?}");

    let signed_in = tokio::time::timeout(soon, app.answer(sign_in("nx_first", "acme"))).await;
    assert_eq!(signed_in.expect("at once"), Ok(Default::default()));
    let listed = tokio::time::timeout(soon, app.answer(list())).await;
    assert!(listed.expect("at once").is_ok());
}

#[tokio::test]
async fn only_an_app_on_the_computer_says_that_the_person_picked_a_folder() {
    let server = Arc::new(local_service(true));
    let signed_in = client(&server, Peer::Local).answer(sign_in("nx_first", "acme")).await;
    assert_eq!(signed_in, Ok(Default::default()));
    let root = tempfile::tempdir().expect("a folder");
    for (peer, trusted) in [(Peer::Relayed, None), (Peer::Local, Some(true))] {
        let folder = root.path().join(format!("{trusted:?}"));
        std::fs::create_dir(&folder).expect("a project folder");
        let args = json!({"folder": folder, "picked": true, "idempotencyKey": format!("k-{trusted:?}")});
        let call = serde_json::from_value(json!({"id": 1, "call": "addProject", "args": args})).expect("a call");
        let added = client(&server, peer).command(call).await.expect("a project");
        let added = serde_json::to_value(added).expect("an answer");
        let id = added["project"]["id"].as_str().expect("its id");
        let trust = server.api.workbench().claude_trust(id).expect("its trust");
        assert_eq!(trust.trusted, trusted, "{folder:?}");
    }
}

/// The service of a computer that can keep its sign-in, and the store.
/// An engine's sealed store in `folder`, with a file that never opens.
pub(super) fn broken_store(folder: &std::path::Path) -> Vault {
    use nexus_desktop_core::engine_vault::{EngineVault, FILE, OldStore};
    use nexus_desktop_core::sealed_vault::{Old, Seal};

    struct Plain;
    impl Seal for Plain {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.to_vec())
        }
        fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
            Ok(sealed.to_vec())
        }
    }
    struct Empty;
    impl Old for Empty {
        fn read(&self, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl OldStore for Empty {
        fn accounts(&self) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
    }
    let file = folder.join(FILE);
    std::fs::write(&file, "damaged").expect("write");
    let vault = EngineVault::open(file, Box::new(Plain), Box::new(Empty));
    Vault::Engine(Arc::new(vault.expect("the engine starts")))
}

fn keeps() -> (Arc<Server>, Arc<KeptSignIn>, tempfile::TempDir) {
    keeps_in(|_| Vault::Memory(Default::default()))
}

fn keeps_in(store: impl FnOnce(&std::path::Path) -> Vault) -> (Arc<Server>, Arc<KeptSignIn>, tempfile::TempDir) {
    let server = Arc::new(local_service(true));
    let data = tempfile::tempdir().expect("a folder");
    let store = store(data.path());
    let gateway = "https://gateway.invalid".to_owned();
    let settings = data.path().join("settings.json");
    let kept = Arc::new(KeptSignIn::new(store, data.path(), &settings, gateway.clone()));
    let own = server.local.as_ref().expect("the service").own_account();
    own.set_gateway(gateway);
    own.set_kept(kept.clone());
    (server, kept, data)
}

fn kept_sign_in(token: &str) -> Call {
    let mut call = sign_in(token, "acme");
    call.args.insert("keep".into(), true.into());
    call
}

fn sign_out() -> Call {
    serde_json::from_value(json!({"id": 1, "call": "signOutEngine", "args": {}})).expect("a call")
}

#[tokio::test]
async fn an_app_asks_the_engine_to_keep_the_sign_in_and_signs_it_out() {
    let (server, kept, _data) = keeps();
    let host = server.local.clone().expect("the service");
    let app = client(&server, Peer::Local);
    assert_eq!(app.answer(sign_in("nxc_first", "acme")).await, Ok(Default::default()));
    assert!(!kept.is_kept(), "nobody asked");
    assert_eq!(app.answer(kept_sign_in("nxc_first")).await, Ok(Default::default()));
    let saved = kept.saved().expect("the sign-in");
    assert_eq!(
        (saved.gateway.as_str(), saved.token.as_str()),
        ("https://gateway.invalid", "nxc_first")
    );

    assert_eq!(app.answer(sign_out()).await, Ok(Default::default()));
    assert!(!kept.is_kept() && host.client().is_none());
    // An app can sign it in again.
    assert_eq!(app.answer(sign_in("nxc_second", "acme")).await, Ok(Default::default()));
    assert!(!kept.is_kept() && host.client().is_some());
}

#[tokio::test]
async fn a_store_that_does_not_open_keeps_no_sign_in_until_a_new_one_starts() {
    let mut broken = None;
    let (server, kept, _data) = keeps_in(|folder| broken.insert(broken_store(folder)).clone());
    let host = server.local.clone().expect("the service");
    let app = client(&server, Peer::Local);
    let answer = app.answer(kept_sign_in("nxc_first")).await.expect("signed in");
    assert_eq!(answer["storeErrorCode"], "store_unreadable", "{answer:?}");
    assert!(host.client().is_some() && kept.saved().is_none());
    broken.expect("the store").start_fresh().expect("the person's yes");
    assert_eq!(app.answer(kept_sign_in("nxc_first")).await, Ok(Default::default()));
    assert_eq!(kept.saved().expect("the sign-in").token.as_str(), "nxc_first");
}

#[tokio::test]
async fn an_engine_that_was_started_with_a_gateway_takes_no_other() {
    let (server, kept, _data) = keeps();
    let host = server.local.clone().expect("the service");
    let app = client(&server, Peer::Local);
    assert_eq!(app.answer(kept_sign_in("nxc_first")).await, Ok(Default::default()));
    let to = |gateway: &str| {
        let mut call = kept_sign_in("nxc_second");
        call.args.insert("gateway".into(), gateway.into());
        call
    };
    for other in [
        "https://other.invalid",
        "http://gateway.invalid",
        "https://gateway.invalid:8443",
        "https://gateway.invalid.other.invalid",
        "https://gateway.invalid@other.invalid",
        "gateway.invalid",
    ] {
        let refused = app.answer(to(other)).await.expect_err(other);
        assert_eq!(
            (refused.code.as_str(), refused.param.as_deref()),
            ("other_gateway", Some("gateway"))
        );
        let older = serde_json::from_value(json!({"gateway": other, "token": "nxc_second", "scope": "x|acme"}));
        assert!(server.sign_in(&older.expect("a sign-in")).is_err(), "{other}");
    }
    assert_eq!(host.scope(), "https://gateway.invalid|acme");
    assert_eq!(kept.saved().expect("the first").token.as_str(), "nxc_first");
    assert_eq!(
        app.answer(to("https://GATEWAY.invalid:443/")).await,
        Ok(Default::default())
    );
}

#[tokio::test]
async fn a_sign_out_ends_the_account_at_once_also_when_the_kept_one_stays() {
    let (server, _kept, data) = keeps();
    let host = server.local.clone().expect("the service");
    let app = client(&server, Peer::Local);
    assert_eq!(app.answer(sign_in("nxc_first", "acme")).await, Ok(Default::default()));
    // Nothing can read or replace it.
    let file = crate::kept_sign_in::file(data.path(), &data.path().join("settings.json"));
    std::fs::create_dir(file).expect("a folder in its place");
    let error = app.answer(sign_out()).await.expect_err("it is said");
    assert!(error.message.contains("signed you out now"), "{}", error.message);
    assert!(host.client().is_none());
}

fn from(person: &str, token: &str, org: &str) -> Call {
    let mut call = sign_in(token, org);
    call.args.insert("person".into(), person.into());
    call
}

/// What the engine compares before it stops the agents of an earlier sign-in.
#[tokio::test]
async fn the_engine_knows_a_person_only_for_the_sign_in_that_named_them() {
    let (server, _kept, _data) = keeps();
    let own = server.local.as_ref().expect("the service").own_account();
    let app = client(&server, Peer::Local);
    let known = |token: &str, person: &str| own.is_persons(&sign_in_identity(token), person);
    assert_eq!(
        app.answer(from("usr_1", "nxc_one", "acme")).await,
        Ok(Default::default())
    );
    assert!(known("nxc_one", "usr_1") && !known("nxc_one", "usr_2") && !known("nxc_two", "usr_1"));
    assert_eq!(
        app.answer(from("usr_1", "nxc_two", "other")).await,
        Ok(Default::default())
    );
    assert!(known("nxc_two", "usr_1") && !known("nxc_one", "usr_1"));
}

/// The person's other devices come through Gateway. An agent has no token of the engine.
#[tokio::test]
async fn no_other_device_keeps_or_ends_the_sign_in() {
    let (server, kept, _data) = keeps();
    let app = client(&server, Peer::Local);
    assert_eq!(app.answer(kept_sign_in("nxc_first")).await, Ok(Default::default()));
    let relayed = client(&server, Peer::Relayed);
    for call in [kept_sign_in("nxc_theirs"), sign_out()] {
        let refused = relayed.answer(call).await;
        assert_eq!(
            refused.map_err(|error| Value::from(error.code)),
            Err("unknown_call".into())
        );
    }
    assert_eq!(kept.saved().expect("the sign-in").token.as_str(), "nxc_first");
    assert!(super::sign_in::offered(&server, Peer::Local));
    assert!(!super::sign_in::offered(&server, Peer::Relayed));
}

/// Without `--settings` it has no store. The sign-in still works, and the app can say that it does not last.
#[tokio::test]
async fn an_engine_with_no_store_says_that_it_keeps_nothing() {
    let server = Arc::new(local_service(true));
    assert!(!super::sign_in::offered(&server, Peer::Local));
    let app = client(&server, Peer::Local);
    let answer = app.answer(kept_sign_in("nxc_first")).await.expect("signed in");
    assert!(answer.contains_key("storeError"), "{answer:?}");
    assert!(server.local.as_ref().expect("the service").client().is_some());
}

/// Two people of one organization on one computer: a connection that stays open shows each their own sessions, and says
/// so while it does not know who is there.
#[tokio::test(start_paused = true)]
async fn each_person_sees_their_own_sessions() {
    let server = Arc::new(local_service(true));
    let features = super::server_hello(&server, Limits::default()).features;
    assert!(features.contains(&Feature::SessionsByPerson));
    let workbench = server.api.workbench().clone();
    let app = Arc::new(client(&server, Peer::Local));
    let ask = async |name: &str, args: Value| {
        let call = serde_json::from_value(json!({"id": 1, "call": name, "args": args})).expect("a call");
        let changes = ops::find(name).expect("in the table").info.changes_state;
        let answer = if changes {
            app.command(call).await
        } else {
            app.answer(call).await
        };
        answer
            .map(|answer| json!(answer))
            .map_err(|error| error.code.to_string())
    };
    // The ids, and whether the host says that it does not know whose they are.
    let list = async || {
        let answer = ask("listSessions", json!({})).await.expect("a list");
        let ids: Vec<String> = answer["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| row["id"].as_str().expect("an id").into())
            .collect();
        (ids, answer["personUnknown"] == true)
    };
    let folder = tempfile::tempdir().expect("a folder");
    let facts = |id: &str| Facts {
        id: id.into(),
        title: id.into(),
        scope: "https://gateway.invalid|acme".into(),
        parent: None,
        created_at: 1,
        updated_at: 1,
        summary: serde_json::Map::new(),
        folder: folder.path().into(),
    };

    assert_eq!(app.answer(sign_in("ada_1", "acme")).await, Ok(Default::default()));
    assert_eq!(list().await, (vec![], true));
    let _adas = workbench.play_session(&facts("adas"), &[]).expect("a session");
    assert_eq!(list().await, (vec!["adas".into()], true), "this sign-in made it");
    workbench.name_sign_in("ada_1", "Ada").expect("named");
    assert_eq!(list().await, (vec!["adas".into()], false));

    let (outbox, mut frames) = tokio::sync::mpsc::channel(8);
    let watch = serde_json::from_value(json!({"id": 1, "call": "watchSessions", "args": {}})).expect("a call");
    let watching = nexus_task::spawn(super::watch::run(app.clone(), watch, 1, outbox));
    let mut pushed = async || {
        let frame = json!(frames.recv().await.expect("a frame").frame);
        let list = &frame["payload"];
        let rows = list["rows"].as_array().map_or(0, Vec::len);
        (rows, list["removed"].clone(), list["personUnknown"] == true)
    };
    pushed().await; // The answer.
    assert_eq!(pushed().await, (1, json!([]), false));

    assert_eq!(app.answer(sign_in("bea_1", "acme")).await, Ok(Default::default()));
    assert_eq!(pushed().await, (0, json!(["adas"]), true));
    assert_eq!(list().await, (vec![], true));
    let there = json!({"session": "adas"});
    assert_eq!(ask("getSession", there.clone()).await, Err("engine_signed_out".into()));
    workbench.name_sign_in("bea_1", "Bea").expect("named");
    assert_eq!(pushed().await, (0, json!([]), false));
    assert_eq!(list().await, (vec![], false));
    for (call, args) in [
        ("getSession", there.clone()),
        ("listSessionEvents", there.clone()),
        (
            "sendSessionMessage",
            json!({"session": "adas", "text": "Go on", "idempotencyKey": "k1"}),
        ),
        ("deleteSession", json!({"session": "adas", "idempotencyKey": "k2"})),
    ] {
        assert_eq!(ask(call, args).await, Err("session_not_found".into()), "{call}");
    }

    // Another sign-in of Ada's.
    assert_eq!(app.answer(sign_in("ada_2", "acme")).await, Ok(Default::default()));
    workbench.name_sign_in("ada_2", "Ada").expect("named");
    assert_eq!(list().await, (vec!["adas".into()], false));
    assert!(ask("getSession", there).await.is_ok());
    watching.abort();
}

/// The same for their schedules, with a watch that stays open.
#[tokio::test(start_paused = true)]
async fn each_person_sees_their_own_schedules() {
    let server = Arc::new(local_service(true));
    let features = super::server_hello(&server, Limits::default()).features;
    assert!(features.contains(&Feature::SchedulesByPerson));
    let workbench = server.api.workbench().clone();
    let app = Arc::new(client(&server, Peer::Local));
    let ask = async |name: &str, args: Value| {
        let call = serde_json::from_value(json!({"id": 1, "call": name, "args": args})).expect("a call");
        let changes = ops::find(name).expect("in the table").info.changes_state;
        let answer = if changes {
            app.command(call).await
        } else {
            app.answer(call).await
        };
        answer
            .map(|answer| json!(answer))
            .map_err(|error| error.code.to_string())
    };
    // How many, and whether the host says that it does not know whose they are.
    let seen = |answer: &Value| {
        let count = answer["schedules"].as_array().map_or(0, Vec::len);
        (count, answer["personUnknown"] == true)
    };
    let list = async || seen(&ask("listSchedules", json!({})).await.expect("a list"));

    assert_eq!(app.answer(sign_in("ada_1", "acme")).await, Ok(Default::default()));
    assert_eq!(list().await, (0, true));
    let folder = tempfile::tempdir().expect("a folder");
    let project = workbench.add_project(folder.path()).expect("a project").id;
    let input = serde_json::from_value(json!({
        "projectId": project, "title": "Triage", "prompt": "Triage", "agent": "claude", "model": null,
        "permissionMode": "plan", "effort": null, "via": "nexus", "worktree": false, "when": {"kind": "manual"},
        "enabled": true, "maxRunsPerDay": null, "catchUp": true
    }))
    .expect("an input");
    let id = workbench.save_schedule(None, input, None).expect("saved").schedule.id;
    assert_eq!(list().await, (1, true), "this sign-in made it");
    workbench.name_sign_in("ada_1", "Ada").expect("named");
    assert_eq!(list().await, (1, false));

    let (outbox, mut frames) = tokio::sync::mpsc::channel(8);
    let watch = serde_json::from_value(json!({"id": 1, "call": "watchSchedules", "args": {}})).expect("a call");
    let watching = nexus_task::spawn(super::watch::run(app.clone(), watch, 1, outbox));
    let mut pushed = async || {
        let frame = json!(frames.recv().await.expect("a frame").frame);
        let (count, unknown) = seen(&frame["payload"]);
        (count, frame["payload"]["removed"].clone(), unknown)
    };
    pushed().await; // The answer.
    assert_eq!(pushed().await, (1, json!([]), false));

    assert_eq!(app.answer(sign_in("bea_1", "acme")).await, Ok(Default::default()));
    assert_eq!(pushed().await, (0, json!([id]), true));
    let there = json!({"schedule": id});
    assert_eq!(ask("getSchedule", there.clone()).await, Err("engine_signed_out".into()));
    workbench.name_sign_in("bea_1", "Bea").expect("named");
    assert_eq!(pushed().await, (0, json!([]), false));
    let never = json!({"schedule": "s_never"});
    let refused = ask("getSchedule", never).await;
    assert!(refused.is_err());
    assert_eq!(ask("getSchedule", there.clone()).await, refused);
    for call in ["runSchedule", "deleteSchedule"] {
        let args = |id: &str| json!({"schedule": id, "idempotencyKey": format!("{call}-{id}")});
        assert_eq!(ask(call, args(&id)).await, ask(call, args("s_never")).await, "{call}");
    }

    // Another sign-in of Ada's.
    assert_eq!(app.answer(sign_in("ada_2", "acme")).await, Ok(Default::default()));
    workbench.name_sign_in("ada_2", "Ada").expect("named");
    assert_eq!(list().await, (1, false));
    assert!(ask("getSchedule", there).await.is_ok());
    watching.abort();
}
