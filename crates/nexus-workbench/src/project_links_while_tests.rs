//! A guarded project links write asks its authority under the store's lock (#2061).
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;

use crate::event::Usage;
use crate::project_links::ProjectLink;
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { Err("no agent starts here".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

/// A window that leaves the account while its write waits for the store (another session holds it) writes nothing.
#[test]
fn a_links_write_whose_authority_ends_while_it_waits_for_the_store_writes_nothing() {
    let wb =
        Workbench::new(Store::in_memory().expect("a store"), Arc::new(Quiet), Config::default()).expect("a workbench");
    let link = ProjectLink {
        gateway_project_id: "g1".into(),
        repo_key: "github.com/acme/web".into(),
        local_project_id: "p1".into(),
        manual: true,
        linked_at: 1,
        rev: 1,
    };
    let valid = Arc::new(AtomicBool::new(true));
    let held = wb.store();
    let writer = {
        let (wb, valid, link) = (wb.clone(), valid.clone(), link.clone());
        std::thread::spawn(move || wb.set_project_links_while("gw", &[link], &[], &|| valid.load(Ordering::SeqCst)))
    };
    // The writer waits for the store meanwhile; a slow start can only make the test pass without testing the wait.
    std::thread::sleep(Duration::from_millis(200));
    valid.store(false, Ordering::SeqCst);
    drop(held);
    assert!(
        writer.join().expect("the writer").is_err(),
        "it wrote under the account the window left"
    );
    assert!(wb.store().project_links("gw").expect("links").is_empty());

    valid.store(true, Ordering::SeqCst);
    wb.set_project_links_while("gw", &[link], &[], &|| valid.load(Ordering::SeqCst))
        .expect("a write whose authority holds");
    assert_eq!(wb.store().project_links("gw").expect("links").len(), 1);
}
