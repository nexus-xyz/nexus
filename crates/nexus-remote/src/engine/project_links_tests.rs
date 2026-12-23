//! The local route of a project links write asks its authority again on the database worker (#2061).
use super::interrupt_tests::IsolatedHost;
use super::*;
use nexus_workbench::{Config, project_links::ProjectLink, store::Store};
use std::sync::atomic::{AtomicUsize, Ordering};

fn engine() -> Engine {
    let wb = Workbench::new(
        Store::in_memory().expect("in-memory store"),
        Arc::new(IsolatedHost),
        Config::default(),
    )
    .expect("local API");
    Engine::here(Arc::new(Api::new(wb, Arc::new(IsolatedHost))))
}

fn link() -> Vec<ProjectLink> {
    vec![ProjectLink {
        gateway_project_id: "g1".into(),
        repo_key: "github.com/acme/web".into(),
        local_project_id: "p1".into(),
        manual: true,
        linked_at: 1,
        rev: 1,
    }]
}

/// A window that leaves the account after its write is queued, before a database worker takes it, writes nothing.
#[tokio::test]
async fn a_links_write_whose_authority_ends_while_it_waits_writes_nothing() {
    let engine = engine();
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    // Valid when the engine first asks; ended by the time the worker asks.
    let left = Arc::new(move || counted.fetch_add(1, Ordering::SeqCst) == 0);
    let written = engine
        .project_links_set("https://gw.test".into(), link(), Vec::new(), left)
        .await;
    assert!(written.is_err(), "the write ran under the account the window left");
    assert_eq!(
        asked.load(Ordering::SeqCst),
        2,
        "asked before queuing and on the worker"
    );

    let written = engine
        .project_links_set("https://gw.test".into(), link(), Vec::new(), Arc::new(|| true))
        .await;
    assert_eq!(written, Ok(()), "a write whose authority holds goes through");
}
