//! Whose a session is on a computer that two people use, one after the other.

use crate::support;

use support::*;

#[tokio::test]
async fn a_session_is_of_the_person_and_the_organization_that_ran_it() {
    let s = setup("signed-ins", bounded());
    let id = root(&s, new_root(&s.project, "hello")).await.id;
    let signs_in = |person: Option<&str>| {
        *s.host.choice_identity.lock().unwrap_or_else(|p| p.into_inner()) = person.map(str::to_owned);
    };
    assert!(s.workbench.is_the_signed_ins(&id));
    for person in [Some("another-person"), None] {
        signs_in(person);
        assert!(!s.workbench.is_the_signed_ins(&id), "{person:?}");
    }
    signs_in(Some("test-person"));
    s.workbench.set_scope("gw|other");
    assert!(!s.workbench.is_the_signed_ins(&id), "another organization");
    s.workbench.set_scope("gw|org");
    assert!(s.workbench.is_the_signed_ins(&id));
    assert!(!s.workbench.is_the_signed_ins("deleted"));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
