//! `signInEngine` on the service of a person's own computer, and whose folders `addProject` trusts there. The shared
//! scenarios run on a cloud machine, which signs itself in.

use std::sync::Arc;

use nexus_protocol::envelope::Call;
use nexus_protocol::hello::Limits;
use nexus_workbench::mcp_servers::Handed;
use serde_json::{Value, json};

use super::calls::Client;
use super::commands::Running;
use crate::app_relay::{AppRelay, AppTools};
use crate::server::{Peer, Server, SignInBody, tests::local_service};

pub(super) fn client(server: &Arc<Server>, peer: Peer) -> Client {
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

pub(super) fn sign_in(token: &str, org: &str) -> Call {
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
