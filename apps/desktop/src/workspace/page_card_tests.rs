use super::{CardShare, NOT_YOURS};
use crate::library::Lists;
use gpui_kit::assets::IconName as Lucide;
use serde_json::{Value, json};

fn lists(with: Value, by: Value, pages: Option<Value>) -> Lists {
    Lists::from_responses(&with, &by, pages.as_ref(), None)
}

fn own_page() -> Option<Value> {
    Some(json!({ "pages": [{ "id": "pag_1", "title": "Plan" }] }))
}

#[test]
fn share_is_unknown_until_the_lists_have_the_page() {
    assert_eq!(CardShare::of(None, "pag_1", false), CardShare::Unknown);
    let empty = lists(json!({}), json!({}), None);
    assert_eq!(CardShare::of(Some(&empty), "pag_1", false), CardShare::Unknown);
    // Until then Share shows the private face, and a click reads the lists.
    assert!(matches!(CardShare::Unknown.face(), (Lucide::Lock, _)));
}

#[test]
fn share_on_your_page_has_the_page_headers_faces() {
    let private = lists(json!({}), json!({}), own_page());
    assert_eq!(CardShare::of(Some(&private), "pag_1", false), CardShare::Mine(false));
    assert!(matches!(
        CardShare::Mine(false).face(),
        (Lucide::Lock, "Only you can open this Artifact: share it")
    ));

    let share = json!({ "artifacts": [{ "id": "art_1", "kind": "page", "pageId": "pag_1", "mine": true }] });
    let shared = lists(json!({}), share, own_page());
    assert_eq!(CardShare::of(Some(&shared), "pag_1", false), CardShare::Mine(true));
    assert!(matches!(
        CardShare::Mine(true).face(),
        (Lucide::Users, "Shared: change who can open this Artifact")
    ));
}

/// A card's Share opens the Library's Share sheet over the conversation, with no page open. Before the lists have
/// read the page, it waits for them and then opens.
#[gpui_kit::test]
fn a_cards_share_opens_the_share_sheet_over_the_conversation(cx: &mut gpui_kit::TestAppContext) {
    use super::super::machine_source::MachineSource;
    use super::super::{Auth, Workspace};

    let _agents = crate::code_run::fixture_agents(Vec::new());
    cx.update(gpui_kit::init);
    // The sheet reads the page, its shares and the organization as it opens. On the `nexus-code` runtime those reads
    // answer from its threads, and GPUI's test scheduler aborts the binary on that. This runtime is never driven: the
    // reads wait, and when the test ends they are dropped on this thread.
    let idle = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let gateway = crate::gateway::Gateway::for_view_test(idle.handle().clone());
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = Auth::SignedIn;
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        // Nothing read yet: Share waits for the lists.
        workspace.share_card_page("pag_1", window, cx);
        assert_eq!(workspace.library.card_share_pending.as_deref(), Some("pag_1"));
        assert!(workspace.library.dialog.is_none());

        // The lists arrive with the page: the sheet opens, over the conversation.
        workspace.library_loaded(Ok(lists(json!({}), json!({}), own_page())));
        workspace.share_pending_card(window, cx);
        assert!(workspace.library.card_share_pending.is_none());
        assert!(workspace.library.dialog.is_some(), "Share opens the Share sheet");
        assert!(workspace.library.dialog_from_card);
        assert!(workspace.page.is_none(), "no page is open");
        assert!(
            workspace.render_library_dialog(cx).is_some(),
            "the sheet shows over the conversation"
        );
    });
}

/// More on your shared page: the Library's actions less Open and Share, which the card has, and less Stop sharing
/// and Delete, which stay in the Library.
#[test]
fn more_lists_the_librarys_actions_but_never_ends_access() {
    use crate::library::Action;
    let share = json!({ "artifacts": [{ "id": "art_1", "kind": "page", "pageId": "pag_1", "mine": true,
        "url": "/app/acme/artifacts/art_1" }] });
    let shared = lists(json!({}), share, own_page());
    let row = shared.item_for(None, Some("pag_1")).expect("your page");
    let all = row.actions(true);
    assert!(all.contains(&Action::Delete), "the Library offers Delete");
    let more: Vec<Action> = all
        .into_iter()
        .filter(|action| !super::MORE_SKIPS.contains(action))
        .collect();
    assert!(more.contains(&Action::Browser));
    assert!(more.contains(&Action::Versions));
    for gone in [Action::Open, Action::Share, Action::Revoke, Action::Delete] {
        assert!(!more.contains(&gone), "More leaves out {gone:?}");
    }
}

#[test]
fn share_is_off_on_someone_elses_page() {
    let with = json!({ "artifacts": [{ "id": "art_2", "kind": "page", "pageId": "pag_2", "mine": false }] });
    let theirs = lists(with, json!({}), None);
    assert_eq!(CardShare::of(Some(&theirs), "pag_2", true), CardShare::NotYours);
    assert!(matches!(CardShare::NotYours.face(), (Lucide::Lock, NOT_YOURS)));
}
