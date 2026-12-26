use super::*;
// The glob import of gpui_kit brings its own `test` macro: name the built-in one.
use core::prelude::v1::test;

#[path = "../budgets_test_support.rs"]
#[allow(dead_code)] // This page uses only the backend and page context from the shared fixture.
mod support;

use std::sync::Arc;

use gpui_kit::{Bounds, KeyUpEvent, Keystroke, Pixels, TestAppContext, VisualTestContext, px, size};
use support::backend::BackendFixture;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).expect("a JSON sample")
}

fn tree() -> Value {
    parse(
        r#"{
        "default": "web",
        "tree": [
            {
                "id": "t_eng", "slug": "eng", "name": "Engineering", "level": "department", "depth": 1,
                "createdAt": "2026-01-01T00:00:00Z", "members": 2, "pending": 1, "myRole": "member",
                "leads": [{ "userId": "u_1", "name": "Ada" }, { "email": "new@acme.com", "pending": true }],
                "headcount": 5,
                "children": [
                    { "id": "t_web", "slug": "web", "name": "Web", "depth": 2, "createdAt": "2026-01-02T00:00:00Z",
                      "members": 2, "pending": 0, "leads": [], "headcount": 2, "myRole": "lead", "isDefault": true, "children": [] },
                    { "id": "t_api", "slug": "api", "name": "API", "depth": 2, "createdAt": "2026-01-02T00:00:00Z",
                      "members": 1, "pending": 0, "leads": [], "headcount": 1, "children": [
                        { "id": "t_edge", "slug": "edge", "name": "Edge", "depth": 3, "createdAt": "2026-01-03T00:00:00Z",
                          "members": 1, "pending": 0, "leads": [], "headcount": 1, "children": [] }
                      ] }
                ]
            },
            { "id": "t_ops", "slug": "ops", "name": "Operations", "depth": 1, "createdAt": "2026-01-01T00:00:00Z",
              "members": 1, "pending": 0, "leads": [], "headcount": 1, "children": [] }
        ]
    }"#,
    )
}

#[test]
fn reads_a_team_s_spend() {
    let spend = super::parse_spend(&serde_json::json!({
        "totals": { "spentUsd": 12.5, "spentUsdDecimal": "12.504", "calls": 1204 },
        "groups": [ { "key": "usr_1", "label": "Ana", "spentUsd": 0.001 }, { "key": "usr_2", "spentUsd": 3 } ]
    }));
    assert_eq!(spend.spent, Some(12.504), "the decimal twin first");
    assert_eq!(spend.calls, 1204);
    assert_eq!(super::spent_text(spend.people[0].1), "$0.001");
    assert_eq!(super::spent_text(spend.people[1].1), "$3.00");
}

/// Each row as text: its indent, slug and fold state, so a test reads the shape at a glance.
fn shape(rows: &[TreeRow], lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            let fold = match line.fold {
                Some(true) => " open",
                Some(false) => " folded",
                None => "",
            };
            format!("{}{}{}", "  ".repeat(line.indent), rows[line.row].slug, fold)
        })
        .collect()
}

#[test]
fn nested_teams_are_indented_rows_that_fold() {
    let rows = parse_tree(&tree());
    let lines = layout(&rows, &HashSet::new());
    assert_eq!(
        shape(&rows, &lines),
        ["eng open", "  api open", "    edge", "  web", "ops"],
        "each level indents under its parent and a team with nothing under it does not fold"
    );
    assert_eq!((lines[0].indent, lines[0].fold), (0, Some(true)));
    assert_eq!((lines[1].row, lines[1].indent), (1, 1));
    assert_eq!(lines[2].indent, 2);
}

#[test]
fn a_folded_team_hides_the_teams_under_it() {
    let rows = parse_tree(&tree());
    let folded = HashSet::from(["api".to_string()]);
    assert_eq!(
        shape(&rows, &layout(&rows, &folded)),
        ["eng open", "  api folded", "  web", "ops"]
    );
    let folded = HashSet::from(["eng".to_string()]);
    let lines = layout(&rows, &folded);
    assert_eq!(shape(&rows, &lines), ["eng folded", "ops"]);
    assert_eq!(lines[0].fold, Some(false));
}

#[test]
fn leaves_hang_off_a_guide_that_stops_at_the_last_one() {
    let node = |slug: &str, depth: u64, children: Value| json!({ "id": slug, "slug": slug, "name": slug, "depth": depth, "headcount": 0, "children": children });
    let rows = parse_tree(&json!({ "tree": [node("core", 1, json!([node("group", 2, json!([
        node("area", 3, json!([node("pod-a", 4, json!([])), node("pod-b", 4, json!([node("sub", 5, json!([]))]))])),
    ]))]))] }));
    let lines = layout(&rows, &HashSet::new());
    assert_eq!(
        shape(&rows, &lines),
        [
            "core open",
            "  group open",
            "    area open",
            "      pod-a",
            "      pod-b open",
            "        sub"
        ]
    );
    let leaves: Vec<(usize, bool)> = lines[3..].iter().map(|line| (line.indent, line.last)).collect();
    assert_eq!(leaves, [(3, false), (3, true), (4, true)]);
}

#[test]
fn flattens_the_tree_by_name() {
    let rows = parse_tree(&tree());
    let order: Vec<&str> = rows.iter().map(|row| row.slug.as_str()).collect();
    assert_eq!(order, ["eng", "api", "edge", "web", "ops"]);
    assert_eq!(rows[0].leads, ["Ada", "new@acme.com · pending"]);
    assert_eq!(row_counts(&rows[0]), "2 +1 pending");
    assert_eq!(rows[2].depth, 3);
    assert!(rows[3].is_default);
    assert_eq!(rows[3].my_role, "lead");
}

#[test]
fn a_team_cannot_move_under_itself() {
    let rows = parse_tree(&tree());
    let blocked = subtree(&rows, "api");
    assert!(blocked.contains("api") && blocked.contains("edge"));
    assert!(!blocked.contains("web") && !blocked.contains("eng"));
    assert_eq!(subtree(&rows, "eng").len(), 4);
}

#[test]
fn reads_one_team() {
    let detail = parse_detail(&parse(
        r#"{
        "id": "t_eng", "slug": "eng", "name": "Engineering", "description": "Builds it", "level": "department",
        "parentId": "t_root", "parent": "root", "depth": 2, "createdAt": "2026-01-01T00:00:00Z",
        "members": 2, "pending": 1, "childCount": 1, "myRole": "member", "isDefault": false,
        "memberList": [
            { "userId": "u_2", "email": "bo@acme.com", "role": "member", "isDefault": true, "joinedAt": "2026-01-05T00:00:00Z" },
            { "userId": "u_1", "email": "ada@acme.com", "name": "Ada", "role": "lead", "isDefault": false, "joinedAt": "2026-01-04T00:00:00Z" }
        ],
        "pendingList": [
            { "id": "p_1", "teamId": "t_eng", "team": "eng", "email": "new@acme.com", "role": "lead", "home": true, "createdAt": "2026-01-06T00:00:00Z" }
        ],
        "path": [{ "id": "t_root", "slug": "root", "name": "Acme" }],
        "children": [{ "id": "t_web", "slug": "web", "name": "Web", "members": 2, "pending": 0, "childCount": 0 }]
    }"#,
    ));
    assert_eq!(detail.parent, "root");
    assert_eq!(detail.member_list[0].who(), "Ada");
    assert!(detail.member_list[0].lead);
    assert!(detail.member_list[1].is_default);
    assert_eq!(detail.pending_list.len(), 1);
    assert!(detail.pending_list[0].lead && detail.pending_list[0].home);
    assert_eq!(detail.path, [("root".to_string(), "Acme".to_string())]);
    assert_eq!(counts_text(detail.children[0].members, detail.children[0].pending), "2");
}

#[test]
fn groups_pending_people() {
    let entries = parse_pending(&parse(
        r#"{
        "pending": [
            { "id": "p_1", "teamId": "t_web", "team": "web", "email": "zed@acme.com", "role": "member", "home": false, "createdAt": "2026-01-06T00:00:00Z" },
            { "id": "p_2", "teamId": "t_api", "team": "api", "email": "amy@acme.com", "role": "lead", "home": true, "createdAt": "2026-01-07T00:00:00Z" },
            { "id": "p_3", "teamId": "t_ops", "team": "ops", "email": "zed@acme.com", "role": "member", "home": true, "createdAt": "2026-01-08T00:00:00Z" }
        ]
    }"#,
    ));
    let people = pending_people(&entries);
    assert_eq!(people.len(), 2);
    assert_eq!(people[0].0, "amy@acme.com");
    assert_eq!(people[1].1.len(), 2);
}

#[test]
fn checks_slugs_and_levels() {
    assert_eq!(slug_from("Platform Team!"), "platform-team");
    assert_eq!(slug_from("  Ünïcode & Co "), "n-code-co");
    assert!(valid_label("platform-2", 127));
    assert!(!valid_label("-platform", 127));
    assert!(!valid_label("Platform", 127));
    assert!(!valid_label("", 32));
    assert!(!valid_label(&"a".repeat(33), 32));
}

#[test]
fn says_who_was_added() {
    assert_eq!(
        added_text(
            &parse(
                r#"{ "pending": false, "team": "web", "member": { "userId": "u_2", "email": "bo@acme.com", "role": "member", "isDefault": true, "joinedAt": "2026-01-01T00:00:00Z" } }"#
            ),
            "Web"
        ),
        "Added bo@acme.com to Web; it is now their default team."
    );
    assert_eq!(
        added_text(
            &parse(
                r#"{ "pending": true, "team": "web", "entry": { "id": "p_1", "email": "new@acme.com", "role": "member", "home": false } }"#
            ),
            "Web"
        ),
        "new@acme.com is not in your organization yet: they join Web when they sign up with that email."
    );
}

#[test]
fn reads_who_is_looking() {
    let me = parse_me(&parse(
        r#"{
        "tenant": { "id": "t", "name": "Acme", "createdAt": "2026-01-01T00:00:00Z", "kind": "company" },
        "user": { "id": "u_1" }, "role": "admin", "permissions": ["teams.manage", "teams.use"]
    }"#,
    ));
    assert!(me.manage && !me.personal);
    assert_eq!(
        refusal("only the org's owner or admins can create teams (teams.manage)"),
        "Only organization admins can change this."
    );
}

// Test the content column, not the whole window.
const AT_860: f32 = 540.;
const AT_1024: f32 = 640.;

struct Column(Entity<TeamsPage>, ScrollHandle);

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.1)
            .child(self.0.clone())
    }
}

fn fixture(
    width: f32,
    manage: bool,
    cx: &mut TestAppContext,
) -> (Arc<BackendFixture>, Entity<TeamsPage>, &mut VisualTestContext) {
    support::init(cx);
    let gateway = BackendFixture::new();
    let backend = gateway.clone();
    let (column, cx) = cx.add_window_view(move |window, cx| {
        let ctx = support::ctx(window, backend);
        let scroll = ctx.settings_fields.scroll();
        let page = cx.new(|cx| {
            let mut page = TeamsPage::new(ctx, window, cx);
            page.me = Load::Ready(Me {
                user_id: "u_me".into(),
                manage,
                personal: false,
            });
            page.open = Some("web".into());
            page.team = Load::Ready(parse_detail(&json!({
                "slug":"web", "name":"Web", "members":2, "pending":1,
                "memberList":[
                    {"userId":"u_me", "email":"ada@example.test", "name":"Ada Lovelace", "role":"lead"},
                    {"userId":"u_other", "email":"grace@example.test", "name":"Grace Hopper"}
                ],
                "pendingList":[{"id":"p_1", "email":"new@example.test", "home":true}]
            })));
            page
        });
        Column(page, scroll)
    });
    cx.simulate_resize(size(px(width), px(1600.)));
    cx.update(|window, _| window.activate_window());
    draw(cx);
    (gateway, column.read_with(cx, |column, _| column.0.clone()), cx)
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} draws"))
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let control = bounds(cx, selector);
    cx.simulate_click(control.center(), Default::default());
    draw(cx);
}

fn count(gateway: &BackendFixture, verb: Verb, path: &str) -> usize {
    let pending = gateway.pending.lock().unwrap();
    pending.iter().filter(|r| r.verb == verb && r.path == path).count()
}

#[gpui_kit::test]
fn rows_fit_at_860_and_1024_and_with_a_wider_sidebar(cx: &mut TestAppContext) {
    let (_, _, cx) = fixture(AT_860, true, cx);
    for width in [AT_860, AT_1024, 436., 342.] {
        cx.simulate_resize(size(px(width), px(1600.)));
        draw(cx);
        for (name, button) in [
            ("teams-member-identity-0", "teams-member-actions-0"),
            ("teams-entry-identity-0", "teams-entry-actions-0"),
        ] {
            let identity = bounds(cx, name);
            assert!(identity.size.width >= px(150.), "{name} at {width}: {identity:?}");
            let action = bounds(cx, button);
            assert!(!action.intersects(&identity) && action.right() <= px(width));
        }
    }
}

#[gpui_kit::test]
fn only_authorized_rows_offer_default_and_destructive_actions(cx: &mut TestAppContext) {
    let (gateway, _, cx) = fixture(AT_860, false, cx);
    cx.update(|window, _| {
        window.force_a11y_active();
        window.refresh();
    });
    draw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    assert!(tree.contains("Actions for Ada Lovelace"));
    assert!(cx.debug_bounds("teams-member-actions-1").is_none());
    assert!(cx.debug_bounds("teams-entry-actions-0").is_none());
    click(cx, "teams-member-actions-0");
    assert!(cx.debug_bounds("teams-member-make-default-0").is_some());
    assert!(cx.debug_bounds("teams-member-remove-0").is_none());
    let path = nexus_client::org_teams::DEFAULT_TEAM;
    assert_eq!(count(&gateway, Verb::Put, path), 0);
    click(cx, "teams-member-make-default-0");
    assert_eq!(count(&gateway, Verb::Put, path), 1);
    let pending = gateway.pending.lock().unwrap();
    let request = pending.iter().find(|r| r.verb == Verb::Put && r.path == path).unwrap();
    assert_eq!(request.body, Some(json!({"team":"web"})));
}

fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    draw(cx);
}

fn enter(cx: &mut VisualTestContext) {
    press(cx, "enter");
}

#[gpui_kit::test]
fn trigger_dismissal_returns_keyboard_focus(cx: &mut TestAppContext) {
    let (_, _, cx) = fixture(AT_860, true, cx);
    click(cx, "teams-member-actions-1");
    click(cx, "teams-member-actions-1");
    assert!(cx.debug_bounds("teams-member-menu-1").is_none());
    enter(cx);
    assert!(
        cx.debug_bounds("teams-member-menu-1").is_some(),
        "Enter after trigger dismissal"
    );
}

#[gpui_kit::test]
fn return_focus_follows_the_member_after_refresh(cx: &mut TestAppContext) {
    let (_, page, cx) = fixture(AT_860, true, cx);
    click(cx, "teams-member-actions-1");
    page.update(cx, |page, cx| {
        let Load::Ready(team) = &mut page.team else {
            unreachable!()
        };
        team.member_list.swap(0, 1);
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("teams-member-menu-0").is_some());
    cx.simulate_keystrokes("escape");
    draw(cx);
    enter(cx);
    assert!(
        cx.debug_bounds("teams-member-menu-0").is_some(),
        "return to Grace, not the original index"
    );
}

#[gpui_kit::test]
fn scrolling_past_the_member_disarms_removal(cx: &mut TestAppContext) {
    let (gateway, page, cx) = fixture(AT_860, true, cx);
    let button = bounds(cx, "teams-member-actions-1");
    cx.simulate_resize(size(px(AT_860), button.bottom() + px(140.)));
    draw(cx);
    click(cx, "teams-member-actions-1");
    click(cx, "teams-member-remove-1");
    assert!(cx.debug_bounds("teams-member-keep-1").is_some());
    let scroll = page.read_with(cx, |p, _| p.ctx.settings_fields.scroll());
    scroll.set_offset(point(px(0.), -button.bottom() - px(8.)));
    draw(cx);
    draw(cx);
    assert!(
        bounds(cx, "teams-member-actions-1").bottom() < px(0.),
        "fixture must scroll the row out of sight"
    );
    assert!(
        page.read_with(cx, |p, _| p.row_menu.is_none() && p.confirm.is_none()),
        "scroll must disarm removal"
    );
    assert_eq!(
        count(
            &gateway,
            Verb::Delete,
            &nexus_client::org_teams::member("web", "u_other")
        ),
        0
    );
}

#[gpui_kit::test]
fn deactivating_the_window_disarms_cancellation(cx: &mut TestAppContext) {
    let (_, page, cx) = fixture(AT_860, true, cx);
    click(cx, "teams-entry-actions-0");
    click(cx, "teams-entry-cancel-0");
    assert!(cx.debug_bounds("teams-entry-keep-0").is_some());
    cx.deactivate_window();
    draw(cx);
    assert!(
        page.read_with(cx, |p, _| p.row_menu.is_none() && p.confirm.is_none()),
        "deactivation must disarm cancellation"
    );
}

#[gpui_kit::test]
fn removing_a_member_confirms_and_escape_or_cancel_disarms_without_writing(cx: &mut TestAppContext) {
    let (gateway, _, cx) = fixture(AT_1024, true, cx);
    let target = nexus_client::org_teams::member("web", "u_other");
    click(cx, "teams-member-actions-1");
    assert!(cx.debug_bounds("teams-member-make-default-1").is_none());
    click(cx, "teams-member-remove-1");
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    click(cx, "teams-member-keep-1");
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    click(cx, "teams-member-remove-1");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    assert!(cx.debug_bounds("teams-member-menu-1").is_none());
    enter(cx);
    assert!(cx.debug_bounds("teams-member-menu-1").is_some());
    click(cx, "teams-member-remove-1");
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    click(cx, "teams-member-remove-1");
    assert_eq!(count(&gateway, Verb::Delete, &target), 1);
}

#[gpui_kit::test]
fn cancelling_a_pending_invitation_confirms_and_escape_disarms_without_writing(cx: &mut TestAppContext) {
    let (gateway, _, cx) = fixture(AT_860, true, cx);
    let target = nexus_client::org_teams::cancel_pending_entry("p_1");
    click(cx, "teams-entry-actions-0");
    click(cx, "teams-entry-cancel-0");
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    cx.update(|window, cx| window.blur(cx));
    draw(cx);
    assert!(cx.debug_bounds("teams-entry-menu-0").is_none());
    click(cx, "teams-entry-actions-0");
    click(cx, "teams-entry-cancel-0");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    assert!(cx.debug_bounds("teams-entry-menu-0").is_none());
    click(cx, "teams-entry-actions-0");
    click(cx, "teams-entry-cancel-0");
    assert_eq!(count(&gateway, Verb::Delete, &target), 0);
    click(cx, "teams-entry-cancel-0");
    assert_eq!(count(&gateway, Verb::Delete, &target), 1);
}

/// Nested teams, one joined and one pending, the same people in two teams, and an empty row.
fn count_tree() -> Value {
    parse(
        r#"{
        "tree": [
            { "id": "t_platform", "slug": "platform", "name": "Platform", "level": "department", "depth": 1,
              "members": 0, "pending": 0, "headcount": 3, "leads": [],
              "children": [
                { "id": "t_api", "slug": "api", "name": "API", "level": "team", "depth": 2,
                  "members": 1, "pending": 0, "headcount": 1, "leads": [], "children": [] },
                { "id": "t_web", "slug": "web", "name": "Web", "level": "team", "depth": 2,
                  "members": 1, "pending": 1, "headcount": 2,
                  "leads": [{ "userId": "u_ada", "name": "Ada" }], "children": [] }
              ] },
            { "id": "t_ops", "slug": "ops", "name": "Operations", "level": "team", "depth": 1,
              "members": 1, "pending": 1, "headcount": 2,
              "leads": [{ "userId": "u_ada", "name": "Ada" }], "children": [] },
            { "id": "t_empty", "slug": "empty", "name": "Empty", "level": "team", "depth": 1,
              "members": 0, "pending": 0, "headcount": 0, "leads": [], "children": [] }
        ]
    }"#,
    )
}

fn count_detail() -> Value {
    parse(
        r#"{
        "id": "t_ops", "slug": "ops", "name": "Operations", "level": "team", "createdAt": "2026-01-01T00:00:00Z",
        "members": 1, "pending": 1,
        "memberList": [{ "userId": "u_ada", "name": "Ada", "email": "ada@example.test", "role": "lead" }],
        "pendingList": [{ "id": "p_1", "team": "ops", "email": "new@example.test", "role": "member", "home": true, "createdAt": "2026-01-02T00:00:00Z" }],
        "path": [],
        "children": [{ "id": "t_web", "slug": "web", "name": "Web", "level": "team", "members": 2, "pending": 3, "childCount": 0 }]
    }"#,
    )
}

#[test]
fn tree_rows_report_direct_members_and_pending_not_inclusive_headcount() {
    let rows = parse_tree(&count_tree());
    let row = |slug: &str| rows.iter().find(|row| row.slug == slug).expect("fixture team");
    assert_eq!(row("web").leads, ["Ada"]);
    assert_eq!(row("ops").leads, ["Ada"], "the same person leads two teams");
    assert_eq!(tree_summary(&rows, 2), "5 teams · 2 levels · 3 memberships · 2 pending");
    assert_eq!(row_counts(row("ops")), "1 +1 pending");
    assert_eq!(row_counts(row("web")), "1 +1 pending");
    assert_eq!(
        row_counts(row("platform")),
        "0",
        "the parent does not report its subtree headcount"
    );
    assert_eq!(row_counts(row("api")), "1");
    assert_eq!(row_counts(row("empty")), "0");
}

#[test]
fn detail_reports_direct_members_pending_and_child_counts() {
    let detail = parse_detail(&count_detail());
    assert_eq!(counts_text(detail.members, detail.pending), "1 +1 pending");
    assert_eq!(detail.member_list.len(), 1);
    assert_eq!(detail.pending_list.len(), 1);
    assert_eq!(
        counts_text(detail.children[0].members, detail.children[0].pending),
        "2 +3 pending"
    );
}

fn tree_fixture(
    width: f32,
    tree: Value,
    cx: &mut TestAppContext,
) -> (Arc<BackendFixture>, Entity<TeamsPage>, &mut VisualTestContext) {
    let (gateway, page, cx) = fixture(width, true, cx);
    page.update(cx, |page, cx| {
        page.open = None;
        page.tree = Load::Ready(parse_tree(&tree));
        page.relayout();
        cx.notify();
    });
    draw(cx);
    (gateway, page, cx)
}

fn a11y_nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.update(|window, cx| {
        window.force_a11y_active();
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    let text = cx
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .expect("an accessibility tree");
    let tree: Value = serde_json::from_str(&text).expect("the tree is JSON");
    tree["nodes"].as_object().expect("nodes").values().cloned().collect()
}

fn disclosure_expanded(nodes: &[Value], label: &str) -> Option<bool> {
    nodes.iter().find_map(|node| {
        let aria = &node["aria"];
        (aria["role"].as_str()? == "Button" && aria["label"].as_str()? == label).then(|| aria["expanded"].as_bool())?
    })
}

fn long_tree() -> Value {
    json!({ "tree": [
        { "id": "t_long", "slug": "eng", "name": "A very long platform engineering team name that keeps going across the row",
          "level": "division", "depth": 1, "headcount": 1,
          "children": [{ "id": "t_api", "slug": "api", "name": "API", "level": "squad", "depth": 2, "headcount": 1 }] },
        { "id": "t_ops", "slug": "ops", "name": "Operations", "level": "department", "depth": 1, "headcount": 1 }
    ] })
}

#[gpui_kit::test]
fn tree_indents_and_folds_with_accessible_keyboard_controls(cx: &mut TestAppContext) {
    let (_, page, cx) = tree_fixture(AT_860, tree(), cx);
    let parent = bounds(cx, "teams-fold-0");
    let child = bounds(cx, "teams-fold-1");
    assert!(child.left() > parent.left() + px(15.), "nested rows indent");
    let open = |cx: &mut VisualTestContext| disclosure_expanded(&a11y_nodes(cx), "Teams under Engineering");
    assert_eq!(open(cx), Some(true), "open fold is expanded");
    click(cx, "teams-fold-0");
    assert!(cx.debug_bounds("teams-row-1").is_none(), "children hidden");
    assert!(cx.debug_bounds("teams-row-4").is_some(), "Operations visible");
    assert_eq!(open(cx), Some(false), "fold is collapsed");
    let focused = cx.update(|window, cx| window.focused(cx));
    assert!(focused.is_some(), "disclosure focused");
    press(cx, "space");
    assert!(cx.debug_bounds("teams-row-1").is_some(), "Space expands");
    assert_eq!(cx.update(|window, cx| window.focused(cx)), focused, "focus kept");
    press(cx, "enter");
    assert!(cx.debug_bounds("teams-row-1").is_none(), "Enter collapses");
    assert!(page.read_with(cx, |page, _| page.open.is_none()), "no open");
}

#[gpui_kit::test]
fn long_names_keep_one_type_label_inside_the_row(cx: &mut TestAppContext) {
    let (_, _, cx) = tree_fixture(540., long_tree(), cx);
    for width in [540., 896.] {
        cx.simulate_resize(size(px(width), px(1600.)));
        draw(cx);
        let row = bounds(cx, "teams-row-0");
        let fold = bounds(cx, "teams-fold-0");
        let level = bounds(cx, "teams-level-0");
        let fits = |at: Bounds<Pixels>| at.left() >= row.left() && at.right() <= row.right();
        assert!(fits(fold), "fold fits at {width}");
        assert!(fits(level) && level.left() >= fold.right(), "level fits at {width}");
    }
    let nodes = a11y_nodes(cx);
    for label in ["Division", "Squad", "Department"] {
        let matches = |node: &&Value| node["aria"]["label"].as_str() == Some(label);
        assert_eq!(nodes.iter().filter(matches).count(), 1, "{label} once");
    }
}

#[test]
fn absent_and_null_direct_counts_show_an_unknown_marker() {
    let rows = parse_tree(&parse(
        r#"{
        "tree": [
            { "slug": "absent", "name": "Absent", "pending": 1, "headcount": 2, "children": [] },
            { "slug": "nulled", "name": "Nulled", "members": null, "pending": 1, "headcount": 2,
              "children": [] },
            { "slug": "no-pending", "name": "No pending", "members": 1, "headcount": 1, "children": [] },
            { "slug": "zero", "name": "Zero", "members": 0, "pending": 0, "headcount": 3, "children": [] },
            { "slug": "complete", "name": "Complete", "members": 2, "pending": 1, "headcount": 9,
              "children": [] }
        ]
    }"#,
    ));
    let row = |slug: &str| rows.iter().find(|row| row.slug == slug).expect("fixture team");
    assert_eq!(row_counts(row("absent")), "—", "missing members is not zero");
    assert_eq!(row_counts(row("nulled")), "—", "null members is not zero");
    assert_eq!(row_counts(row("no-pending")), "—", "missing pending is not zero");
    assert_eq!(row_counts(row("zero")), "0", "explicit zero stays a count");
    assert_eq!(
        row_counts(row("complete")),
        "2 +1 pending",
        "complete counts stay intact"
    );
}

#[test]
fn tree_summary_does_not_sum_unknown_counts_as_zero() {
    let mixed = parse_tree(&parse(
        r#"{
        "tree": [
            { "slug": "one", "name": "One", "members": 1, "pending": 1, "headcount": 4, "children": [] },
            { "slug": "two", "name": "Two", "pending": 2, "headcount": 3, "children": [] }
        ]
    }"#,
    ));
    assert_eq!(
        tree_summary(&mixed, 1),
        "2 teams · 1 level · — memberships · 3 pending",
        "known pending still sums while missing members blocks only that total"
    );
    let incomplete = parse_tree(&parse(
        r#"{
        "tree": [
            { "slug": "one", "name": "One", "members": 1, "pending": null, "headcount": 4, "children": [] },
            { "slug": "two", "name": "Two", "members": null, "pending": 2, "headcount": 3, "children": [] }
        ]
    }"#,
    ));
    assert_eq!(
        tree_summary(&incomplete, 1),
        "2 teams · 1 level · — memberships · — pending",
        "null counts do not become zero totals"
    );
    assert_eq!(
        tree_summary(&parse_tree(&count_tree()), 2),
        "5 teams · 2 levels · 3 memberships · 2 pending",
        "complete data keeps its totals"
    );
}

#[test]
fn direct_emptiness_ignores_inclusive_headcount() {
    let rows = parse_tree(&parse(
        r#"{
        "tree": [
            { "slug": "parent", "name": "Parent", "members": 0, "pending": 0, "headcount": 3,
              "children": [
                { "slug": "child", "name": "Child", "members": 0, "pending": 0, "headcount": 0,
                  "children": [] }
              ] },
            { "slug": "joined", "name": "Joined", "members": 1, "pending": 0, "headcount": 0, "children": [] },
            { "slug": "unknown", "name": "Unknown", "pending": 0, "headcount": 0, "children": [] }
        ]
    }"#,
    ));
    let row = |slug: &str| rows.iter().find(|row| row.slug == slug).expect("fixture team");
    assert!(
        row_is_empty(row("parent")),
        "headcount 3 cannot hide direct 0/0 with descendants"
    );
    assert!(row_is_empty(row("child")), "direct 0/0 is empty");
    assert!(
        !row_is_empty(row("joined")),
        "a joined member with headcount 0 is not empty"
    );
    assert!(!row_is_empty(row("unknown")), "an unknown direct count is not empty");
}

#[test]
fn detail_absent_and_null_counts_are_unknown() {
    let detail = parse_detail(&parse(
        r#"{
        "id": "t_ops", "slug": "ops", "name": "Operations",
        "pending": 1,
        "memberList": [],
        "pendingList": [],
        "children": [{ "slug": "web", "name": "Web", "members": 2, "pending": null, "childCount": 0 }]
    }"#,
    ));
    assert_eq!(
        counts_text(detail.members, detail.pending),
        "—",
        "absent members is not zero"
    );
    assert_eq!(
        counts_text(detail.children[0].members, detail.children[0].pending),
        "—",
        "null pending is not zero"
    );
    let complete = parse_detail(&count_detail());
    assert_eq!(counts_text(complete.members, complete.pending), "1 +1 pending");
    assert_eq!(
        counts_text(complete.children[0].members, complete.children[0].pending),
        "2 +3 pending"
    );
}

fn set_create_fields(cx: &mut VisualTestContext, page: &Entity<TeamsPage>, name: &str, slug: &str) {
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.create
                .name
                .update(cx, |state, cx| state.set_value(name.to_string(), window, cx));
            page.create
                .slug
                .update(cx, |state, cx| state.set_value(slug.to_string(), window, cx));
            cx.notify();
        });
    });
}

#[gpui_kit::test]
fn team_form_reflows_and_keeps_the_parent_selection_at_860(cx: &mut TestAppContext) {
    let (gateway, page, cx) = tree_fixture(AT_860, tree(), cx);
    click(cx, "teams-create-open");
    let form = bounds(cx, "teams-create-form");
    let name = bounds(cx, "teams-create-name");
    let slug = bounds(cx, "teams-create-slug");
    let level = bounds(cx, "teams-create-level");
    assert!(name.size.width >= px(200.), "long name field keeps room: {name:?}");
    assert!(level.top() >= name.bottom(), "the fields wrap at 860");
    for field in [name, slug, level] {
        assert!(
            field.left() >= form.left() && field.right() <= form.right(),
            "field stays inside the form: {field:?}"
        );
    }
    let long_name = "A very long platform engineering team name that keeps going across the row";
    set_create_fields(cx, &page, long_name, "Bad Slug!");
    draw(cx);
    click(cx, "teams-create-parent-1");
    assert_eq!(
        page.read_with(cx, |page, _| page.create.parent.clone()),
        Some("api".into())
    );
    click(cx, "teams-create-submit");
    assert_eq!(count(&gateway, Verb::Post, nexus_client::org_teams::TEAMS), 0);
    assert!(
        page.read_with(cx, |page, _| page.creating
            && page.create.parent == Some("api".into())
            && page.create_outcome.as_ref().is_some_and(|outcome| outcome.error)),
        "a bad slug stays in the form with its parent selected"
    );
    set_create_fields(cx, &page, long_name, "platform-team");
    press(cx, "escape");
    assert!(cx.debug_bounds("teams-create-form").is_none(), "Escape closes the form");
    assert_eq!(count(&gateway, Verb::Post, nexus_client::org_teams::TEAMS), 0);
    assert_eq!(
        page.read_with(cx, |page, _| page.create.parent.clone()),
        Some("api".into()),
        "Escape keeps the parent selection"
    );
    click(cx, "teams-create-open");
    click(cx, "teams-create-cancel");
    assert!(cx.debug_bounds("teams-create-form").is_none(), "Cancel closes the form");
    assert_eq!(count(&gateway, Verb::Post, nexus_client::org_teams::TEAMS), 0);
}

#[gpui_kit::test]
fn corrected_team_form_submits_with_the_selected_parent_and_long_name(cx: &mut TestAppContext) {
    let (gateway, page, cx) = tree_fixture(AT_860, tree(), cx);
    click(cx, "teams-create-open");
    let long_name = "A very long platform engineering team name that keeps going across the row";
    set_create_fields(cx, &page, long_name, "Bad Slug!");
    click(cx, "teams-create-parent-1");
    click(cx, "teams-create-submit");
    assert_eq!(count(&gateway, Verb::Post, nexus_client::org_teams::TEAMS), 0);
    set_create_fields(cx, &page, long_name, "platform-team");
    draw(cx);
    click(cx, "teams-create-submit");
    let request = gateway.take(nexus_client::org_teams::TEAMS);
    assert_eq!(request.verb, Verb::Post);
    assert_eq!(
        request.body,
        Some(json!({
            "slug": "platform-team",
            "name": long_name,
            "parent": "api"
        }))
    );
    support::answer(request, json!({"slug": "platform-team"}), cx);
    draw(cx);
    assert!(
        !page.read_with(cx, |page, _| page.creating),
        "the corrected form submits"
    );
}

#[gpui_kit::test]
fn the_pending_note_stays_inside_a_narrow_column(cx: &mut TestAppContext) {
    let (_, page, cx) = fixture(AT_860, true, cx);
    page.update(cx, |page, cx| {
        page.open = None;
        page.tree = Load::Ready(Vec::new());
        page.pending = Some(Load::Ready(parse_pending(&json!({"pending": [
            {"id": "p_1", "team": "web", "email": "new@example.test", "home": true}
        ]}))));
        cx.notify();
    });
    for width in [AT_860, AT_1024, 436., 342.] {
        cx.simulate_resize(size(px(width), px(1600.)));
        draw(cx);
        let note = bounds(cx, "teams-pending-note");
        let link = bounds(cx, "teams-pending-members");
        assert!(note.right() <= px(width + 0.5), "{width}: {note:?}");
        assert!(
            link.right() <= note.right() + px(0.5),
            "{width}: {link:?} leaves {note:?}"
        );
    }
}
