#[path = "budgets_test_support.rs"]
mod support;

use super::{Access, ConnectorsPage, Group, Load, Rights, group_cards};
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext};
use serde_json::{Value, json};
use std::sync::Arc;
use support::{answer, backend::BackendFixture};

fn fixture(cx: &mut TestAppContext) -> (Entity<ConnectorsPage>, Arc<BackendFixture>, AnyWindowHandle) {
    fixture_on(super::Side::Org, cx)
}

fn fixture_on(
    side: super::Side,
    cx: &mut TestAppContext,
) -> (Entity<ConnectorsPage>, Arc<BackendFixture>, AnyWindowHandle) {
    support::init(cx);
    let gateway = BackendFixture::new();
    let mut page = None;
    let window = cx.add_window(|window, cx| {
        let view = super::build(support::ctx(window, gateway.clone()), side, window, cx).unwrap();
        page = Some(view.clone().downcast::<ConnectorsPage>().ok().unwrap());
        support::Host(view)
    });
    cx.run_until_parked();
    (page.unwrap(), gateway, window.into())
}

fn availability(level: &str) -> Value {
    json!({"name":"github","availability":level,"teams":[],"default":false})
}

fn settle_refresh(gateway: &BackendFixture, level: &str, usable: bool, cx: &mut TestAppContext) {
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["policy.manage","connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":[],"offered":true,"usable":usable}]}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    answer(
        gateway.take("/v1/policies/connectors"),
        json!({"connectors":[availability(level)]}),
        cx,
    );
    answer(
        gateway.take("/v1/policies/chat-writes"),
        json!({"enabled":true,"default":false,"operations":[{"connector":"other","operation":"keep"}]}),
        cx,
    );
}

#[gpui_kit::test]
fn an_expanded_service_uses_only_the_current_list_of_writes(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"one\"".into());
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.open = Some("github".into());
        page.load(cx);
    });
    settle_refresh(&gateway, "available", true, cx);
    answer(
        gateway.take("/v1/connectors/github"),
        json!({"name":"github","operations":[{"name":"monitor_create","effect":"mutate"}]}),
        cx,
    );
    page.update(cx, |page, cx| {
        let detail = &page.chat_editor.details["github"];
        assert!(super::policy::writes("github", detail).contains("monitor_create"));
        page.load(cx);
        assert!(page.chat_editor.details.is_empty());
    });
    settle_refresh(&gateway, "available", true, cx);
    answer(
        gateway.take("/v1/connectors/github"),
        json!({"name":"different","operations":[{"name":"monitor_delete","effect":"mutate"}]}),
        cx,
    );
    page.read_with(cx, |page, _| assert!(page.chat_editor.details.is_empty()));
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn only_an_explicit_review_can_replace_the_complete_chat_allowlist(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"reviewed\"".into());
    settle_refresh(&gateway, "available", true, cx);
    *gateway.version.lock().unwrap() = Some("\"later\"".into());
    page.update(cx, |page, cx| {
        page.open = Some("github".into());
        let detail = json!({"name":"github", "operations":[
            {"name":"monitor_list", "effect":"read"},
            {"name":"monitor_create", "effect":"mutate"},
            {"name":"monitor_update", "effect":"mutate"},
            {"name":"monitor_pause", "effect":"mutate"},
            {"name":"monitor_delete", "effect":"mutate"}
        ]});
        let groups = super::write_groups::groups("github", &super::policy::writes("github", &detail));
        assert_eq!(groups["monitor"].len(), 4);
        page.chat_editor.details.insert("github".into(), detail);
        page.select_writes("github", &["monitor_list".into()], true, cx);
        assert!(page.chat_editor.draft.is_none());
        page.select_writes("github", &groups["monitor"], true, cx);
        page.select_writes("github", &["monitor_delete".into()], false, cx);
        page.save_chat(cx);
        page.review_chat(None, cx);
        assert!(page.chat_editor.review.is_none());
        page.review_chat(Some("github"), cx);
        let review = page.chat_editor.review.as_ref().expect("review the batch");
        assert!(review.removed.is_empty());
        assert_eq!(
            review.added,
            ["monitor_create", "monitor_pause", "monitor_update"].map(|id| ("github".to_owned(), id.to_owned()))
        );
        assert!(gateway.pending.lock().unwrap().is_empty());
        page.save_chat(cx);
        page.save_chat(cx);
    });
    let write = gateway.take("/v1/policies/chat-writes");
    let matched = gateway.matched.lock().unwrap().clone();
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].1, "\"reviewed\"");
    *gateway.version.lock().unwrap() = None;
    assert_eq!(
        write.body,
        Some(json!({"enabled": true, "operations":[
            {"connector":"github", "operation":"monitor_create"},
            {"connector":"github", "operation":"monitor_pause"},
            {"connector":"github", "operation":"monitor_update"},
            {"connector":"other", "operation":"keep"}
        ]}))
    );
    answer(write, json!({"enabled":true}), cx);
    settle_refresh(&gateway, "available", true, cx);
    let detail = gateway.take("/v1/connectors/github");
    page.read_with(cx, |page, _| {
        assert!(
            matches!(page.notice, Some((_, Err(_)))),
            "the switch alone cannot confirm an allowlist"
        );
        assert!(page.chat_editor.details.is_empty());
        assert!(page.chat_editor.review.is_none());
        assert!(!page.may_edit_chat());
    });
    answer(detail, json!({"name":"github","operations":[]}), cx);
    page.read_with(cx, |page, _| {
        assert!(page.chat_editor.details.contains_key("github"));
        assert!(
            !page.may_edit_chat(),
            "new detail does not replace a missing policy version"
        );
    });
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn the_switch_requires_an_explicit_review_of_the_current_version(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.review_chat(None, cx);
        assert!(page.chat_editor.review.is_none());
        *gateway.version.lock().unwrap() = Some("\"reviewed\"".into());
        page.load(cx);
    });
    settle_refresh(&gateway, "available", true, cx);
    *gateway.version.lock().unwrap() = Some("\"later\"".into());
    page.update(cx, |page, cx| {
        page.save_chat(cx);
        page.review_chat(None, cx);
        assert!(page.chat_editor.review.is_some());
        page.review_access("github".into(), "enabled_for_all", cx);
        assert!(page.access_review.is_none());
        assert!(gateway.pending.lock().unwrap().is_empty());
        page.save_chat(cx);
        page.save_chat(cx);
    });
    let write = gateway.take("/v1/policies/chat-writes");
    let matched = gateway.matched.lock().unwrap().clone();
    assert_eq!(matched.len(), 1);
    assert!(!matched[0].0.is_empty());
    assert_eq!(matched[0].1, "\"reviewed\"");
    assert!(matches!(write.verb, crate::gateway::Verb::Put));
    assert_eq!(write.body, Some(json!({"enabled":false})));
    assert!(gateway.pending.lock().unwrap().is_empty());
    answer(write, json!({"enabled":false,"default":false,"operations":[]}), cx);
    settle_refresh(&gateway, "available", true, cx);
    page.read_with(cx, |page, _| {
        assert!(
            matches!(page.notice, Some((_, Err(_)))),
            "the response lost a permission"
        );
        assert!(page.chat_editor.review.is_none());
    });
}

#[gpui_kit::test]
fn refresh_during_a_save_still_checks_the_result_and_reloads_the_policy(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"one\"".into());
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.review_chat(None, cx);
        page.save_chat(cx);
    });
    let write = gateway.take("/v1/policies/chat-writes");
    page.update(cx, |page, cx| page.load(cx));
    settle_refresh(&gateway, "available", true, cx);
    write
        .answer
        .send(Err(
            nexus_client::error::core_error(412, &json!({"message":"refused"})).into()
        ))
        .unwrap();
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert!(matches!(&page.notice, Some((_, Err(error))) if error.contains("policy changed")));
        assert!(page.busy.is_none());
    });
    settle_refresh(&gateway, "available", true, cx);
    assert_eq!(gateway.matched.lock().unwrap().len(), 1);
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_conflict_requires_another_review_and_never_replays_the_write(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"one\"".into());
    settle_refresh(&gateway, "available", true, cx);
    for status in [412, 428, 403] {
        page.update(cx, |page, cx| {
            page.review_chat(None, cx);
            page.save_chat(cx);
        });
        let write = gateway.take("/v1/policies/chat-writes");
        assert_eq!(write.body, Some(json!({"enabled":false})));
        write
            .answer
            .send(Err(nexus_client::error::core_error(
                status,
                &json!({"message":"refused"}),
            )
            .into()))
            .unwrap();
        cx.run_until_parked();
        settle_refresh(&gateway, "available", true, cx);
        page.update(cx, |page, cx| {
            assert!(matches!(page.notice, Some((_, Err(_)))));
            if status == 428 {
                assert!(matches!(&page.notice, Some((_, Err(error))) if error.contains("requires a policy version")));
            }
            assert!(page.chat_editor.review.is_none());
            page.save_chat(cx);
        });
        assert!(gateway.pending.lock().unwrap().is_empty());
    }
}

#[gpui_kit::test]
fn reopening_checks_the_current_writes_without_cancelling_a_switch_review(cx: &mut TestAppContext) {
    let (page, gateway, window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"current\"".into());
    settle_refresh(&gateway, "available", true, cx);
    let toggle = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            page.update(cx, |page, cx| {
                let Load::Ready(catalog) = &page.catalog else {
                    panic!("catalog")
                };
                let card = super::card(&catalog[0], &[], None, Rights::default());
                page.toggle(&card, window, cx);
            });
        })
        .unwrap();
    };
    page.update(cx, |page, cx| page.review_chat(None, cx));
    toggle(cx);
    page.update(cx, |page, _| assert!(page.chat_editor.review.take().is_some()));
    let writes = json!({"name":"github", "operations":[{"name":"edit","effect":"mutate"}]});
    answer(gateway.take("/v1/connectors/github"), writes.clone(), cx);
    page.update(cx, |page, cx| page.select_writes("github", &["edit".into()], true, cx));
    toggle(cx);
    let mut visual = gpui_kit::VisualTestContext::from_window(window, cx);
    visual.update(|window, cx| window.draw(cx).clear(cx));
    assert!(visual.debug_bounds("cancel-pending-writes").is_some());
    toggle(cx);
    page.update(cx, |page, cx| {
        assert!(page.chat_editor.details.is_empty());
        page.review_chat(Some("github"), cx);
        assert!(page.chat_editor.review.is_none());
    });
    answer(gateway.take("/v1/connectors/github"), writes, cx);
    page.update(cx, |page, cx| {
        page.review_chat(Some("github"), cx);
        assert!(page.chat_editor.review.is_some());
    });
    toggle(cx);
    toggle(cx);
    answer(
        gateway.take("/v1/connectors/github"),
        json!({"name":"github","operations":[]}),
        cx,
    );
    page.update(cx, |page, cx| {
        page.review_chat(Some("github"), cx);
        page.save_chat(cx);
        assert!(page.chat_editor.draft.is_none());
        assert!(matches!(page.notice, Some((_, Err(_)))));
    });
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_saved_write_without_detail_wraps_its_full_id_in_narrow_settings(cx: &mut TestAppContext) {
    use gpui_kit::{VisualTestContext, px, size};
    let (page, gateway, window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"current\"".into());
    settle_refresh(&gateway, "available", true, cx);
    // The drawer slides in: measure it at rest.
    cx.update(|cx| cx.set_reduce_motion(true));
    page.update(cx, |page, cx| {
        page.open = Some("github".into());
        let saved = page.chat_editor.saved.as_mut().unwrap();
        saved
            .operations
            .insert(("github".into(), "retired_operation_".repeat(8)));
        cx.notify();
    });
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_resize(size(px(320.), px(2400.)));
    visual.update(|window, cx| window.draw(cx).clear(cx));
    let caption = visual.debug_bounds("saved-write-caption").expect("retained write");
    assert!(caption.right() <= px(320.), "{caption:?}");
    assert!(caption.size.height > px(40.), "{caption:?}");
    assert!(
        visual.debug_bounds("listed-write-count").is_none(),
        "No count without verified writes"
    );
}

#[gpui_kit::test]
fn refresh_requires_a_new_detail_before_an_operation_can_change(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"one\"".into());
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.open = Some("github".into());
        page.load(cx);
    });
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["policy.manage"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","offered":true,"operations":[{"name":"save"}]}]}),
        cx,
    );
    answer(
        gateway.take("/v1/policies/connectors"),
        json!({"connectors":[availability("available")]}),
        cx,
    );
    answer(
        gateway.take("/v1/policies/chat-writes"),
        json!({"enabled":true,"default":false,"operations":[{"connector":"github","operation":"retired"},{"connector":"other","operation":"keep"}]}),
        cx,
    );
    let detail = gateway.take("/v1/connectors/github");
    detail
        .answer
        .send(Err(nexus_client::error::Transport::Other("offline".into()).into()))
        .unwrap();
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert!(matches!(page.abilities.get("github"), Some(Load::Failed(_))));
        page.select_writes("github", &["save".into()], true, cx);
        page.review_chat(Some("github"), cx);
        assert!(page.chat_editor.review.is_none());
        page.select_writes("github", &["retired".into()], false, cx);
        page.review_chat(Some("github"), cx);
        let review = page
            .chat_editor
            .review
            .as_ref()
            .expect("an existing permission can be revoked without granting another");
        assert!(review.added.is_empty());
        assert_eq!(review.removed, [("github".to_owned(), "retired".to_owned())]);
        assert_eq!(
            review.body["operations"],
            json!([{"connector":"other","operation":"keep"}])
        );
    });
}

#[gpui_kit::test]
fn an_older_catalog_cannot_restore_a_removed_service(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(gateway.take("/v1/tenants/me"), json!({"permissions":[]}), cx);
    let old = gateway.take("/v1/connectors");
    page.update(cx, |page, cx| page.load(cx));
    answer(gateway.take("/v1/tenants/me"), json!({"permissions":[]}), cx);
    answer(gateway.take("/v1/connectors"), json!({"connectors":[]}), cx);
    answer(old, json!({"connectors":[{"name":"retired"}]}), cx);
    page.read_with(cx, |page, _| {
        assert!(page.gallery.shelves.is_empty());
        assert!(matches!(&page.catalog, Load::Ready(items) if items.is_empty()));
    });
}

#[gpui_kit::test]
fn escape_returns_to_the_filtered_gallery_and_restores_search_focus(cx: &mut TestAppContext) {
    use gpui_kit::Focusable as _;
    let (page, gateway, window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github", "connects":["user"]}]}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    cx.update_window(window, |_, window, cx| {
        page.update(cx, |page, cx| {
            page.filter.update(cx, |filter, cx| {
                filter.set_value("github", window, cx);
                filter.focus(window, cx);
            });
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(window, "enter");
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert_eq!(page.open.as_deref(), Some("github")));
    cx.simulate_keystrokes(window, "escape");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        let page = page.read(cx);
        assert!(page.open.is_none());
        assert_eq!(page.filter.read(cx).value().as_ref(), "github");
        assert!(page.filter.read(cx).focus_handle(cx).is_focused(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn denied_personal_accounts_do_not_imply_organization_setup(cx: &mut TestAppContext) {
    let (page, gateway, window) = fixture_on(super::Side::Mine, cx);
    answer(gateway.take("/v1/tenants/me"), json!({"permissions":[]}), cx);
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"mail", "connects":["user"], "oauth":true, "usable":true}]}),
        cx,
    );
    cx.update_window(window, |_, window, cx| {
        page.update(cx, |page, cx| {
            let (group, cards) = &page.gallery.shelves[0];
            assert_eq!(*group, super::Shelf::Restricted);
            let card = cards[0].clone();
            assert!(!page.footer_connect(&card, Rights::default()));
            page.toggle(&card, window, cx);
            page.key_form = Some("mail".into());
            page.toggle(&card, window, cx);
            assert!(page.key_form.is_none(), "closing a tile must discard its form");
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        gateway.pending.lock().unwrap().is_empty(),
        "no account, policy or authorization requests"
    );
}

#[gpui_kit::test]
fn an_admins_own_page_reads_no_organization_rules(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["policy.manage","connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":["user"],"offered":true,"usable":true,
            "operations":[{"name":"repo","summary":"Repository metadata."}]}]}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    // Who can use each connector and chat's switch belong to the organization's page.
    assert!(gateway.pending.lock().unwrap().is_empty());
    page.read_with(cx, |page, _| {
        assert!(page.availability.is_none() && page.chat.is_none());
    });

    cx.update_window(_window, |_, window, cx| {
        page.update(cx, |page, cx| {
            page.open_result(window, cx);
            assert!(page.open.is_none(), "Enter without a search must not select a service");
        });
    })
    .unwrap();
    // Opening a row reads what agents can do with it, once.
    let card = page.read_with(cx, |page, _| {
        let Load::Ready(catalog) = &page.catalog else {
            panic!("the catalog must be ready")
        };
        super::card(&catalog[0], &[], None, Rights::default())
    });
    cx.update_window(_window, |_, window, cx| {
        page.update(cx, |page, cx| page.toggle(&card, window, cx));
    })
    .unwrap();
    answer(
        gateway.take("/v1/connectors/github"),
        json!({"operations":[{"name":"repo","summary":"Repository metadata.","effect":"read"}]}),
        cx,
    );
    page.read_with(cx, |page, _| {
        assert!(matches!(page.abilities.get("github"), Some(Load::Ready(list)) if list.len() == 1));
    });
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn legacy_accounts_still_display_but_cannot_prove_a_return(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":["user"],"usable":true}]}),
        cx,
    );
    let accounts = json!({"connections":[
        {"connector":"github", "account":"legacy"},
        {"connector":"github", "account":"current", "scope":"user", "status":"active"}
    ]});
    answer(gateway.take("/v1/connections"), accounts.clone(), cx);
    page.read_with(cx, |page, _| {
        assert!(matches!(&page.connections, Load::Ready(items) if items.len() == 2));
        assert!(super::return_check::snapshot(&accounts).is_err());
    });
}

/// GitHub connected from Settings › Connectors: the page opens GitHub's consent page, then reads its connections every
/// 3 s until the new account lands. Answers whether the app heard of it: `CloudSetupChanged` is what the cloud setup
/// card and the repository list's ask listen for (`workspace/mod.rs`).
fn connect_github_in_settings(cx: &mut TestAppContext) -> bool {
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":["user"],"offered":true,"usable":true}]}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    page.update(cx, |page, cx| page.start_oauth("github".into(), "user", cx));
    answer(
        gateway.take(&nexus_client::connectors::oauth("github")),
        json!({"authorizeUrl":"https://github.example.test/oauth"}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    answer(
        gateway.take("/v1/connections"),
        json!({"connections":[{"connector":"github","scope":"user","status":"active","account":"ada"}]}),
        cx,
    );
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        let landed =
            matches!(&page.connections, Load::Ready(items) if items.iter().any(|item| item.connector == "github"));
        assert!(landed, "the account landed");
    });
    assert!(gateway.pending.lock().unwrap().is_empty(), "the watch stopped");
    cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>())
}

#[gpui_kit::test]
fn only_the_selected_account_can_confirm_a_personal_reconnect(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":["user"],"offered":true,"usable":true,"oauth":true}]}),
        cx,
    );
    let mut rows =
        json!({"connections":[{"connector":"github","scope":"user","account":"a","status":"needs_reconnect"}]});
    answer(gateway.take("/v1/connections"), rows.clone(), cx);
    page.update(cx, |page, cx| {
        page.begin_oauth("github".into(), "user", Some("a".into()), cx)
    });
    let consent = gateway.take(&nexus_client::connectors::oauth("github"));
    assert_eq!(consent.body, Some(json!({"scope":"user"})));
    answer(consent, json!({"authorizeUrl":"https://github.example.test/oauth"}), cx);
    // A previous connection completed after this page first loaded. It belongs in the fresh baseline.
    rows["connections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"connector":"github","scope":"user","account":"c","status":"active"}));
    answer(gateway.take("/v1/connections"), rows.clone(), cx);
    let tick = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(std::time::Duration::from_secs(30));
        cx.run_until_parked();
    };
    tick(cx);
    rows["connections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"connector":"github","scope":"org","account":"b","status":"active"}));
    answer(gateway.take("/v1/connections"), rows.clone(), cx);
    tick(cx);
    assert!(
        !cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>()),
        "another scope cannot confirm the return"
    );
    rows["connections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"connector":"github","scope":"user","account":"different","status":"active"}));
    answer(gateway.take("/v1/connections"), rows.clone(), cx);
    assert!(
        !cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>()),
        "a different personal account cannot confirm a reconnect"
    );
    page.read_with(cx, |page, _| {
        assert!(matches!(&page.notice, Some((_, Ok(line))) if line.contains("Waiting")));
    });
    tick(cx);
    let pending = gateway.take("/v1/connections");
    tick(cx);
    assert!(gateway.pending.lock().unwrap().is_empty(), "one request at a time");
    rows["connections"][0]["status"] = json!("active");
    answer(pending, rows, cx);
    tick(cx);
    assert!(cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>()));
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_manual_refresh_keeps_the_return_check_but_revoked_access_stops_it(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    let reload = |cx: &mut TestAppContext, own: bool| {
        let rights = if own {
            json!(["connections.manage_own"])
        } else {
            json!([])
        };
        answer(gateway.take("/v1/tenants/me"), json!({"permissions":rights}), cx);
        answer(
            gateway.take("/v1/connectors"),
            json!({"connectors":[{"name":"github","connects":["user"],"usable":true,"oauth":true}]}),
            cx,
        );
        if own {
            answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
        }
    };
    reload(cx, true);
    page.update(cx, |page, cx| page.start_oauth("github".into(), "user", cx));
    answer(
        gateway.take(&nexus_client::connectors::oauth("github")),
        json!({"authorizeUrl":"https://example.test/consent"}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    page.update(cx, |page, cx| page.load(cx));
    reload(cx, true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let pending = gateway.take("/v1/connections");
    page.update(cx, |page, cx| page.load(cx));
    reload(cx, false);
    answer(
        pending,
        json!({"connections":[{"connector":"github","scope":"user","account":"late","status":"active"}]}),
        cx,
    );
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert!(!cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>()));
    assert!(gateway.pending.lock().unwrap().is_empty());
    page.read_with(cx, |page, _| {
        assert!(matches!(&page.connections, Load::Ready(items) if items.is_empty()))
    });
}

#[gpui_kit::test]
fn an_unanswered_account_check_expires_without_claiming_success(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (page, gateway, _window) = fixture_on(super::Side::Mine, cx);
    answer(
        gateway.take("/v1/tenants/me"),
        json!({"permissions":["connections.manage_own"]}),
        cx,
    );
    answer(
        gateway.take("/v1/connectors"),
        json!({"connectors":[{"name":"github","connects":["user"],"offered":true,"usable":true}]}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    page.update(cx, |page, cx| page.start_oauth("github".into(), "user", cx));
    answer(
        gateway.take(&nexus_client::connectors::oauth("github")),
        json!({"authorizeUrl":"https://github.example.test/oauth"}),
        cx,
    );
    answer(gateway.take("/v1/connections"), json!({"connections":[]}), cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let pending = gateway.take("/v1/connections");
    cx.executor().advance_clock(Duration::from_secs(298));
    cx.run_until_parked();
    assert!(pending.answer.is_canceled());
    assert!(!cx.read(|cx| cx.has_global::<crate::CloudSetupChanged>()));
    page.read_with(cx, |page, _| assert!(matches!(page.notice, Some((_, Err(_))))));
    assert!(gateway.pending.lock().unwrap().is_empty());
}

/// Connect spec CN-seen-everywhere, journey `github-connected-in-settings`: GitHub connected in Settings clears the
/// cloud setup card and the repository list's ask at once.
#[gpui_kit::test]
fn github_connected_in_settings_tells_the_cloud_setup(cx: &mut TestAppContext) {
    assert!(connect_github_in_settings(cx));
}

#[gpui_kit::test]
fn an_access_review_cannot_replace_an_unseen_team_change(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.review_access("github".into(), "enabled_for_all", cx);
        assert!(page.access_review.is_some());
        page.save_access(cx);
    });
    let mut other = availability("available");
    other["teams"] = json!(["restricted"]);
    answer(
        gateway.take("/v1/policies/connectors"),
        json!({"connectors":[other]}),
        cx,
    );
    page.read_with(cx, |page, _| {
        assert!(page.access_review.is_none());
        assert!(matches!(page.notice, Some((_, Err(_)))));
    });
    assert!(
        gateway.pending.lock().unwrap().is_empty(),
        "no PUT for the stale review"
    );
}

#[gpui_kit::test]
fn a_save_names_the_reviewed_version_and_a_conflict_reloads_without_a_replay(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    let versioned = |version: &str| {
        let mut rule = availability("available");
        rule["version"] = json!(version);
        json!({"connectors":[rule]})
    };
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, _| {
        let rules = super::access_review::access_snapshot(&versioned("7")).unwrap();
        page.availability = Some(Load::Ready(rules));
    });
    page.update(cx, |page, cx| {
        page.review_access("github".into(), "enabled_for_all", cx);
        page.save_access(cx);
    });
    answer(gateway.take("/v1/policies/connectors"), versioned("7"), cx);
    let write = gateway.take("/v1/policies/connectors/github");
    let matched = gateway.matched.lock().unwrap().clone();
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].1, "\"7\"");
    write
        .answer
        .send(Err(
            nexus_client::error::core_error(412, &json!({"message":"refused"})).into()
        ))
        .unwrap();
    cx.run_until_parked();
    settle_refresh(&gateway, "disabled", false, cx);
    page.read_with(cx, |page, _| {
        let Some((_, Err(message))) = &page.notice else {
            panic!("the refused save says so");
        };
        assert!(message.contains("Someone else changed this"), "{message}");
        assert!(page.access_review.is_none());
    });
    assert!(
        gateway.pending.lock().unwrap().is_empty(),
        "the write is not sent again"
    );
}

#[gpui_kit::test]
fn a_missing_team_scope_cannot_confirm_an_organization_wide_change(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.review_access("github".into(), "enabled_for_all", cx);
        page.save_access(cx);
    });
    answer(
        gateway.take("/v1/policies/connectors"),
        json!({"connectors":[availability("available")]}),
        cx,
    );
    answer(
        gateway.take("/v1/policies/connectors/github"),
        json!({"name":"github","availability":"enabled_for_all"}),
        cx,
    );
    page.read_with(cx, |page, _| assert!(matches!(page.notice, Some((_, Err(_))))));
}

#[gpui_kit::test]
fn a_preview_explains_the_saved_access_in_narrow_settings(cx: &mut TestAppContext) {
    use gpui_kit::{VisualTestContext, px, size};
    let (page, gateway, window) = fixture(cx);
    settle_refresh(&gateway, "available", true, cx);
    // The drawer slides in: measure it at rest.
    cx.update(|cx| cx.set_reduce_motion(true));
    page.update(cx, |page, cx| {
        let Load::Ready(items) = &mut page.catalog else {
            panic!("catalog")
        };
        items[0].offered = false;
        items[0].display_name = "Monitoring and project management".into();
        page.open = Some(items[0].name.clone());
        page.unfolded.push("In preview");
        cx.notify();
    });
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_resize(size(px(320.), px(2400.)));
    visual.update(|window, cx| window.draw(cx).clear(cx));
    let note = visual.debug_bounds("preview-access").expect("preview scope");
    assert!(note.right() <= px(320.), "{note:?}");
    assert!(note.size.height > px(40.), "{note:?}");
}

#[gpui_kit::test]
fn a_refresh_cancels_an_access_review(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    *gateway.version.lock().unwrap() = Some("\"one\"".into());
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        page.review_access("github".into(), "enabled_for_all", cx);
        assert!(page.access_review.is_some());
        page.review_chat(None, cx);
        assert!(page.chat_editor.review.is_none());
        page.load(cx);
        assert!(page.access_review.is_none());
    });
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| page.save_access(cx));
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn successful_policy_changes_refresh_the_catalog_access_in_both_directions(cx: &mut TestAppContext) {
    let (page, gateway, _window) = fixture(cx);
    settle_refresh(&gateway, "disabled", false, cx);

    for (level, usable, access, group) in [
        ("available", true, Access::Usable, Group::On),
        ("disabled", false, Access::Unavailable, Group::Off),
    ] {
        page.update(cx, |page, cx| page.review_access("github".into(), level, cx));
        assert!(gateway.pending.lock().unwrap().is_empty(), "review sends nothing");
        page.update(cx, |page, cx| page.save_access(cx));
        let original = if usable { "disabled" } else { "available" };
        answer(
            gateway.take("/v1/policies/connectors"),
            json!({"connectors":[availability(original)]}),
            cx,
        );
        let write = gateway.take("/v1/policies/connectors/github");
        assert!(matches!(write.verb, crate::gateway::Verb::Put));
        assert_eq!(write.body, Some(json!({"availability":level})));
        answer(write, availability(level), cx);

        // The successful write must initiate a fresh catalog read, not only patch the policy label.
        settle_refresh(&gateway, level, usable, cx);
        page.read_with(cx, |page, _| {
            let (Load::Ready(catalog), Some(Load::Ready(availability))) = (&page.catalog, &page.availability) else {
                panic!("the refreshed catalog and availability must be ready");
            };
            assert_eq!(catalog[0].usable, access);
            let groups = group_cards(
                catalog,
                &[],
                Some(availability),
                Rights {
                    manage: true,
                    own: true,
                },
            );
            assert_eq!(groups[0].0, group);
            assert_eq!(groups[0].1[0].connector.usable, access);
            assert!(page.refresh_errors.is_empty());
        });
    }
    assert!(gateway.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn the_organization_drawer_survives_a_reload_and_escape_keeps_typed_teams(cx: &mut TestAppContext) {
    let (page, gateway, window) = fixture(cx);
    settle_refresh(&gateway, "available", true, cx);
    cx.update_window(window, |_, window, cx| {
        page.update(cx, |page, cx| {
            let card = page.org_groups()[0].1[0].clone();
            page.toggle(&card, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        page.load(cx);
        assert!(matches!(page.drawer_card("github"), Some(None)));
    });
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert_eq!(page.open.as_deref(), Some("github")));
    settle_refresh(&gateway, "available", true, cx);
    page.update(cx, |page, cx| {
        assert!(matches!(page.drawer_card("github"), Some(Some(_))));
        page.review_access("github".into(), "enabled_for_all", cx);
        assert!(page.access_review.is_some());
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(window, "escape");
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert!(page.open.is_none());
        assert!(page.access_review.is_none());
        assert!(page.inputs.contains_key("github|teams"));
    });
}
