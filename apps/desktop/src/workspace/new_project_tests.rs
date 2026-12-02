//! New project against a scripted Backend, drawn: each state of the dialog, its writes and their keys.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use harness::*;
use serde_json::json;

use super::Workspace;
use super::new_project::{Load, NewProjectDialog, Picker};
use crate::gateway::Verb;
use crate::models::project_create::Owner;
use crate::projects_mode::Mode;

fn people() -> serde_json::Value {
    json!({"members": [
        {"userId": "p1", "email": "alice@acme.test", "name": "Alice Admin", "role": "owner"},
        {"userId": "u2", "email": "bob@acme.test", "name": "Bob Ortiz", "role": "admin"},
        {"userId": "u3", "email": "carol@acme.test", "name": "Carol Platt", "role": "member"}
    ]})
}

fn teams() -> serde_json::Value {
    json!({"teams": [{"id": "t1", "slug": "platform", "name": "platform", "members": 2}]})
}

/// The open dialog.
fn dialog(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<NewProjectDialog> {
    workspace.read_with(cx, |workspace, _| {
        workspace.groups.new_project.as_ref().expect("the dialog").0.clone()
    })
}

fn is_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| workspace.groups.new_project.is_some())
}

/// Why Create is off, if it is.
fn blocked(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<&'static str> {
    let dialog = dialog(workspace, cx);
    dialog.read_with(cx, |dialog, cx| dialog.blocked(cx))
}

/// Open the dialog and answer its three reads.
fn open(workspace: &Entity<Workspace>, backend: &BackendFixture, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    answer(backend, LINKED_REPOS, Ok(linked()), cx);
    answer(backend, ORG_MEMBERS, Ok(people()), cx);
    answer(backend, TEAMS, Ok(teams()), cx);
}

fn type_name(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
    let name = name.to_string();
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.name.update(cx, |state, cx| state.set_value(name, window, cx));
    });
    cx.run_until_parked();
}

/// Pick `full_name` and add `person` (by id), as the person would.
fn fill(workspace: &Entity<Workspace>, full_name: &str, person: &str, cx: &mut VisualTestContext) {
    let (full_name, person) = (full_name.to_string(), person.to_string());
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.toggle_picker(Picker::Repos, window, cx);
        let Load::Ready(linked) = &dialog.linked else {
            panic!("linked")
        };
        let repo = linked.iter().find(|repo| repo.full_name == full_name).unwrap().clone();
        dialog.toggle_repo(repo, cx);
        dialog.toggle_picker(Picker::People, window, cx);
        let Load::Ready(people) = &dialog.people else {
            panic!("people")
        };
        let who = people.iter().find(|who| who.id == person).unwrap().clone();
        dialog.toggle_member(who, cx);
    });
}

fn submit(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| dialog.submit(window, cx));
    cx.run_until_parked();
}

fn set_owner(workspace: &Entity<Workspace>, owner: Owner, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, _, cx| dialog.set_owner(owner, cx));
}

fn toggle_picker(workspace: &Entity<Workspace>, picker: Picker, cx: &mut VisualTestContext) {
    let dialog = dialog(workspace, cx);
    dialog.update_in(cx, |dialog, window, cx| dialog.toggle_picker(picker, window, cx));
}

fn made(id: &str, name: &str) -> nexus_client::Result<serde_json::Value> {
    Ok(json!({"id": id, "name": name, "role": "admin", "ownerKind": "org", "repos": []}))
}

#[test]
fn the_fade_counts_from_the_open_time_and_ends_solid() {
    use super::new_project_view::dialog_reveal;
    use std::time::Duration;
    let opened = std::time::Instant::now();
    assert_eq!(dialog_reveal(opened, opened), 0.);
    let half = dialog_reveal(opened, opened + crate::motion::UI_LONG / 2);
    assert!(half > 0. && half < 1., "halfway is part way in: {half}");
    assert_eq!(dialog_reveal(opened, opened + crate::motion::UI_LONG), 1.);
    // However the frames fell, once its time is up the dialog is solid.
    assert_eq!(dialog_reveal(opened, opened + Duration::from_secs(60)), 1.);
}

#[test]
fn the_dialog_reads_github_again_unless_it_has_a_list() {
    use super::new_project::read_github_again;
    assert!(read_github_again::<Vec<u8>, String>(&None), "nothing read yet");
    assert!(
        read_github_again::<Vec<u8>, String>(&Some(Err(crate::cloud::GITHUB_NOT_CONNECTED.into()))),
        "a cached \"not connected\" is read again: GitHub may be connected since"
    );
    assert!(
        read_github_again::<Vec<u8>, String>(&Some(Err("timed out".into()))),
        "a failure is read again"
    );
    assert!(
        !read_github_again::<Vec<u8>, String>(&Some(Ok(vec![]))),
        "a list in hand is kept"
    );
}

/// One mouse-wheel notch (three lines down) at `at`, played out: the wheel glides over the next frames.
fn notch(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>) {
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    cx.simulate_mouse_move(at, None, Modifiers::none());
    draw(cx);
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0., -3.)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    for _ in 0..30 {
        cx.executor().advance_clock(std::time::Duration::from_millis(16));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
    }
    cx.run_until_parked();
    draw(cx);
}

/// A wheel turn of `dy` pixels at `at`, with the pointer moved there first: a scroll goes to what the last hit test
/// found under the pointer.
fn wheel(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>, dy: f32) {
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point, px};
    cx.simulate_mouse_move(at, None, Modifiers::none());
    draw(cx);
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    draw(cx);
}

/// A guard, not a reproduction: on the test platform a wheel over the list never reached the dialog even before the
/// list stopped its scroll (`picker_box`), so this test passes either way. The reported chaining was seen on a real
/// Linux window; it is checked there.
#[gpui_kit::test]
fn a_picker_list_scrolls_alone_and_never_the_dialog(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "scroll", cx);
    // A short window and a long list: both the dialog and the list have more than they show.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(560.)));
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    let many: Vec<serde_json::Value> = (0..30)
        .map(|n| json!({"id": format!("bench:{n}"), "fullName": format!("acme/repo-{n:02}"), "private": false}))
        .collect();
    answer(&backend, LINKED_REPOS, Ok(json!({"repositories": many})), cx);
    answer(&backend, ORG_MEMBERS, Ok(people()), cx);
    answer(&backend, TEAMS, Ok(teams()), cx);
    toggle_picker(&workspace, Picker::Repos, cx);
    cx.executor().advance_clock(crate::motion::UI_LONG * 2);
    cx.run_until_parked();
    draw(cx);
    let add = |cx: &mut VisualTestContext| cx.debug_bounds("new-project-add-repo").expect("the Add chip");
    let rows = cx
        .debug_bounds("new-project-repo-picker-rows")
        .expect("the picker's list");
    let before = add(cx).top();
    // A mouse wheel's notches glide over frames; ten of them run past the list's end, and nothing reaches the dialog.
    for _ in 0..10 {
        notch(cx, rows.center());
    }
    assert_eq!(
        add(cx).top(),
        before,
        "a wheel over the list leaves the dialog where it is"
    );
    // The same wheel over the dialog's own fields does move it, so the check above can see a move.
    let chip = add(cx);
    wheel(
        cx,
        gpui_kit::point(chip.center().x, chip.top() - gpui_kit::px(30.)),
        -120.,
    );
    assert!(add(cx).top() < before, "a wheel over the dialog scrolls the dialog");
}

#[gpui_kit::test]
fn a_ticked_box_is_solid_and_its_check_stands_out_on_every_window(cx: &mut TestAppContext) {
    use crate::frost::Transparency;
    use crate::palette::Palette;
    cx.update(gpui_kit::init);
    for dark in [false, true] {
        for palette in [
            Palette::solid_for(dark),
            Palette::solid_for(dark).frosted(Transparency::Frost),
            Palette::solid_for(dark).frosted(Transparency::Glass),
        ] {
            let (fill, check) = (palette.primary, palette.primary_foreground);
            assert_eq!(fill.a, 1., "the fill is solid");
            assert_eq!(check.a, 1., "the check is solid");
            assert!(
                (fill.l - check.l).abs() > 0.6,
                "the check stands out: {fill:?} against {check:?}"
            );
        }
    }
}

/// The shell alone, on a window that may be see-through.
struct Shell(crate::palette::Palette);

impl gpui_kit::Render for Shell {
    fn render(&mut self, window: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
        use gpui_kit::prelude::*;
        let content = gpui_kit::div()
            .debug_selector(|| "shell-content".into())
            .h(gpui_kit::px(120.));
        gpui_kit::div().size_full().child(super::new_project_view::dialog_shell(
            "shell",
            "shell-panel",
            520.,
            self.0,
            1.,
            window,
            |_, _, _| {},
            [content.into_any_element()],
        ))
    }
}

#[gpui_kit::test]
fn on_a_see_through_window_the_dialog_lies_on_glass_under_its_content(cx: &mut TestAppContext) {
    use crate::frost::Transparency;
    use crate::palette::Palette;
    cx.update(gpui_kit::init);
    for dark in [false, true] {
        for level in [Transparency::Frost, Transparency::Glass] {
            let (_, cx) = cx.add_window_view(|_, _| Shell(Palette::solid_for(dark).frosted(level)));
            cx.run_until_parked();
            let panel = cx.debug_bounds("shell").expect("the panel is drawn");
            let glass = cx
                .debug_bounds("floating-glass")
                .expect("a see-through window frosts the panel");
            assert_eq!(glass, panel, "{level:?}: the glass covers the whole panel");
            assert!(cx.debug_bounds("shell-content").is_some(), "the content is drawn");
        }
        let (_, cx) = cx.add_window_view(|_, _| Shell(Palette::solid_for(dark)));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("floating-glass").is_none(),
            "an opaque window has a plain ground"
        );
    }
}

#[gpui_kit::test]
fn the_dialog_opens_solid_and_centred_in_the_window(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "centred", cx);
    open(&workspace, &backend, cx);
    cx.executor().advance_clock(crate::motion::UI_LONG * 2);
    cx.run_until_parked();
    assert!(drawn(cx, "new-project"));
    let dialog = dialog(&workspace, cx);
    let reveal = dialog.update_in(cx, |dialog, _, cx| {
        super::new_project_view::dialog_reveal(dialog.opened, cx.background_executor().now())
    });
    assert_eq!(reveal, 1.);
    let panel = cx.debug_bounds("new-project").unwrap();
    let window = cx.update(|window, _| window.viewport_size());
    let (above, below) = (panel.top(), window.height - panel.bottom());
    assert!(
        (above - below).abs() <= gpui_kit::px(1.),
        "centred: {above:?} above, {below:?} below"
    );
}

#[gpui_kit::test]
fn a_new_project_is_made_with_its_repo_and_member_then_opens(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-ok", cx);
    open(&workspace, &backend, cx);
    assert!(drawn(cx, "new-project"));
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    toggle_picker(&workspace, Picker::Repos, cx);
    // The person's GitHub can't be asked here: no marks, and the line that says why only with no sign-in.
    assert!(drawn(cx, "new-project-repo-picker"));
    submit(&workspace, cx);
    let create = write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    assert_eq!(create.verb, Verb::Post);
    assert_eq!(create.body, Some(json!({"name": "Checkout"})));
    assert!(create.key.is_some(), "each step carries its own key");
    let added = write(&backend, &repo("chk", "github:7"), Ok(json!({"id": "chk"})), cx);
    assert_eq!(added.verb, Verb::Put);
    let joined = write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert_eq!(joined.body, Some(json!({"role": "member"})));
    assert_ne!(create.key, added.key);
    assert_ne!(added.key, joined.key);
    // The dialog closed, the project shows at once and opens, and the list is read again.
    assert!(!is_open(&workspace, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.org_scope.projects_mode.read(cx).made(), Some("gw:chk"));
    });
    assert_eq!(names(&workspace, cx)[0], "Checkout");
    assert!(drawn(cx, "project-gw:chk"));
    assert!(waits(&backend, PROBE_PATH));
}

#[gpui_kit::test]
fn a_taken_name_is_refused_in_place_and_typing_clears_it(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-taken", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Web App", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, refused(409, "project_slug_taken"), cx);
    assert!(drawn(cx, "new-project-name-error"));
    assert!(
        project_writes(&backend).is_empty(),
        "nothing else is sent: nothing was made"
    );
    assert!(is_open(&workspace, cx));
    assert!(blocked(&workspace, cx).is_none(), "a new try is allowed");
    type_name(&workspace, "Web App 2", cx);
    assert!(!drawn(cx, "new-project-name-error"));
}

#[gpui_kit::test]
fn too_many_projects_is_said_and_the_other_owner_may_try(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-limit", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, refused(409, "project_limit"), cx);
    assert!(drawn(cx, "new-project-refused"));
    assert!(blocked(&workspace, cx).is_some(), "Create is off for the same owner");
    set_owner(&workspace, Owner::Personal, cx);
    assert!(!drawn(cx, "new-project-refused"));
    assert!(blocked(&workspace, cx).is_none());
}

#[gpui_kit::test]
fn a_failed_repo_is_retried_alone_with_its_first_key(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-partial", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let first = write(
        &backend,
        &repo("chk", "github:7"),
        refused(409, "repository_not_linked"),
        cx,
    );
    // The member still goes; the project stays, with what is missing.
    write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert!(drawn(cx, "new-project-partial"));
    assert_eq!(
        names(&workspace, cx)[0],
        "Checkout",
        "the project is kept, never deleted"
    );
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.retry_create(cx))
    });
    cx.run_until_parked();
    assert_eq!(
        project_writes(&backend),
        [repo("chk", "github:7")],
        "only the missing step"
    );
    let again = write(&backend, &repo("chk", "github:7"), Ok(json!({})), cx);
    assert_eq!(
        again.key, first.key,
        "the step keeps its key, so the Gateway applies it once"
    );
    assert!(!is_open(&workspace, cx));
}

#[gpui_kit::test]
fn a_gap_left_on_the_group_is_finished_from_its_line(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-gap", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    fill(&workspace, "acme/checkout", "u3", cx);
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let first = write(&backend, &repo("chk", "github:7"), offline(), cx);
    write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    let open_dialog = dialog(&workspace, cx);
    open_dialog.update_in(cx, |dialog, window, cx| dialog.open_partial(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx, "project-gap"));
    workspace.update_in(cx, |workspace, _, cx| workspace.retry_gap("chk", cx));
    cx.run_until_parked();
    let again = write(&backend, &repo("chk", "github:7"), Ok(json!({})), cx);
    assert_eq!(again.key, first.key);
    assert!(!drawn(cx, "project-gap"));
}

#[gpui_kit::test]
fn only_me_hides_people_and_sends_a_personal_project(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-personal", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Spikes", cx);
    fill(&workspace, "acme/web", "u3", cx);
    assert!(drawn(cx, "new-project-add-people"));
    set_owner(&workspace, Owner::Personal, cx);
    assert!(
        !drawn(cx, "new-project-add-people"),
        "a personal project has only its owner"
    );
    assert!(drawn(cx, "new-project-personal-line"));
    submit(&workspace, cx);
    let create = write(
        &backend,
        PROBE_PATH,
        Ok(json!({"id": "sp", "name": "Spikes", "ownerKind": "person", "repos": []})),
        cx,
    );
    assert_eq!(create.body, Some(json!({"name": "Spikes", "ownerKind": "person"})));
    write(&backend, &repo("sp", "github:1"), Ok(json!({})), cx);
    assert!(
        project_writes(&backend).iter().all(|path| !path.contains("/members/")),
        "no member is added"
    );
}

#[gpui_kit::test]
fn offline_create_is_off_with_the_reason_and_nothing_is_queued(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-offline", cx);
    workspace.update_in(cx, |workspace, _, cx| workspace.projects_refresh(cx));
    answer(&backend, PROBE_PATH, offline(), cx);
    // The "+" menu greys New project with why.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.open_overlay(super::overlay::Overlay::AddGroupMenu);
        cx.notify();
    });
    assert!(drawn(cx, "project-new-offline"));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.close_overlay();
        cx.notify();
    });
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    assert!(!writes(&backend, PROBE_PATH), "nothing is sent offline");
    assert_eq!(
        blocked(&workspace, cx),
        Some("You're offline. Create waits until Nexus reconnects.")
    );
    assert!(drawn(cx, "new-project"));
}

#[gpui_kit::test]
fn an_answer_for_another_account_is_dropped(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-a", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    let left = backend.take_verb(Verb::Post, PROBE_PATH);
    // Another organization meanwhile.
    crate::projects_mode::save(&scope("create-b", "p1"), Mode::Gateway).unwrap();
    *backend.marker.lock().unwrap() = Some("account-b".into());
    read(&workspace, account("create-b", "p1"), cx);
    answer(&backend, PROBE_PATH, Ok(json!({"data": []})), cx);
    let _ = left.answer.send(made("chk", "Checkout"));
    cx.run_until_parked();
    assert!(names(&workspace, cx).is_empty(), "A's project never shows in B");
    assert!(!is_open(&workspace, cx), "the dialog went with its account");
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.org_scope.projects_mode.read(cx).creating().is_none());
    });
    assert!(
        project_writes(&backend).iter().all(|path| !path.contains("/repos/")),
        "no later step is sent"
    );
}

fn picker(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Picker> {
    let dialog = dialog(workspace, cx);
    dialog.read_with(cx, |dialog, _| dialog.picker)
}

/// Click the middle of what `selector` drew.
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    draw(cx);
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    cx.run_until_parked();
}

/// Each picker closes on a press anywhere else in the dialog, and stays open for a press inside it.
#[gpui_kit::test]
fn a_press_outside_a_picker_closes_it(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-away", cx);
    open(&workspace, &backend, cx);
    for (which, trigger, inside) in [
        (Picker::People, "new-project-add-people", "new-project-people-picker"),
        (Picker::Repos, "new-project-add-repo", "new-project-repo-picker"),
    ] {
        click(cx, trigger);
        assert_eq!(picker(&workspace, cx), Some(which), "{trigger} opens its picker");
        // Its search field (a row picks, and picking a person closes it).
        draw(cx);
        let box_ = cx.debug_bounds(inside).expect(inside);
        let search = box_.origin + gpui_kit::point(gpui_kit::px(60.), gpui_kit::px(20.));
        cx.simulate_click(search, gpui_kit::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(picker(&workspace, cx), Some(which), "a press inside keeps it");
        // The dialog's title, away from both fields.
        draw(cx);
        let panel = cx.debug_bounds("new-project").expect("the dialog");
        let title = panel.origin + gpui_kit::point(gpui_kit::px(40.), gpui_kit::px(30.));
        cx.simulate_click(title, gpui_kit::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            picker(&workspace, cx),
            None,
            "a press elsewhere closes {trigger}'s picker"
        );
        assert!(is_open(&workspace, cx), "the dialog stays");
    }
}

/// The people picker stays open while the person picks, and says what is picked; Done closes it.
#[gpui_kit::test]
fn picking_keeps_the_people_picker_open_until_done(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-pick", cx);
    open(&workspace, &backend, cx);
    click(cx, "new-project-add-people");
    draw(cx);
    let before = (
        cx.debug_bounds("new-project"),
        cx.debug_bounds("new-project-candidate-u3"),
    );
    click(cx, "new-project-candidate-t1");
    draw(cx);
    assert_eq!(
        (
            cx.debug_bounds("new-project"),
            cx.debug_bounds("new-project-candidate-u3")
        ),
        before,
        "a pick changes neither the dialog nor the checklist under the pointer"
    );
    click(cx, "new-project-candidate-u3");
    assert_eq!(
        picker(&workspace, cx),
        Some(Picker::People),
        "a pick keeps the picker open"
    );
    let dialog = dialog(&workspace, cx);
    dialog.read_with(cx, |dialog, _| {
        assert_eq!(dialog.members.len(), 2);
        assert_eq!(dialog.picked_summary(), "platform and 1 person");
    });
    // A second press on a picked row takes it off.
    click(cx, "new-project-candidate-u3");
    dialog.read_with(cx, |dialog, _| assert_eq!(dialog.picked_summary(), "platform"));
    click(cx, "new-project-people-done");
    assert_eq!(picker(&workspace, cx), None);
    assert!(drawn(cx, "new-project-member-t1"));
}

/// Everyone adds each person of the organization once, with its one role; the creator and the organization's owners
/// and admins are not written (they are admins of every project already).
#[gpui_kit::test]
fn everyone_adds_each_person_once_with_its_role(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-everyone", cx);
    open(&workspace, &backend, cx);
    type_name(&workspace, "Checkout", cx);
    click(cx, "new-project-add-people");
    click(cx, "new-project-candidate-u3");
    click(cx, "new-project-candidate-everyone");
    click(cx, "new-project-people-done");
    assert!(drawn(cx, "new-project-member-everyone"));
    assert!(
        !drawn(cx, "new-project-member-u3"),
        "Everyone holds the person picked before"
    );
    let dialog = dialog(&workspace, cx);
    dialog.update_in(cx, |dialog, _, cx| {
        dialog.set_everyone_role(crate::models::project_create::MemberRole::Admin, cx)
    });
    submit(&workspace, cx);
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
    let joined = write(&backend, &member("chk", "user", "u3"), Ok(json!({})), cx);
    assert_eq!(joined.body, Some(json!({"role": "admin"})));
    let members: Vec<String> = project_writes(&backend)
        .into_iter()
        .filter(|path| path.contains("/members/"))
        .collect();
    assert!(
        members.is_empty(),
        "one write per person, none for p1 or u2: {members:?}"
    );
}

/// Clear drops every pick, Everyone and teams alike; the creator stays.
#[gpui_kit::test]
fn clear_drops_every_pick(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-clear", cx);
    open(&workspace, &backend, cx);
    assert!(!drawn(cx, "new-project-clear-people"), "nothing to clear yet");
    click(cx, "new-project-add-people");
    click(cx, "new-project-candidate-t1");
    click(cx, "new-project-candidate-everyone");
    click(cx, "new-project-people-done");
    click(cx, "new-project-clear-people");
    let dialog = dialog(&workspace, cx);
    dialog.read_with(cx, |dialog, _| {
        assert!(dialog.members.is_empty() && dialog.everyone.is_none());
    });
    assert!(!drawn(cx, "new-project-member-everyone"));
    assert!(drawn(cx, "new-project-you"));
}

/// Every part of the dialog, drawn: a part that sets a second hover style panics only when drawn.
#[gpui_kit::test]
fn every_state_of_the_dialog_draws(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    gateway(&workspace, &backend, "create-parts", cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    draw(cx);
    answer(&backend, LINKED_REPOS, Ok(json!({"repositories": []})), cx);
    answer(&backend, ORG_MEMBERS, Ok(people()), cx);
    answer(&backend, TEAMS, Ok(teams()), cx);
    assert!(drawn(cx, "new-project-no-repos"));
    toggle_picker(&workspace, Picker::People, cx);
    assert!(drawn(cx, "new-project-people-picker"));
    type_name(&workspace, "Checkout", cx);
    submit(&workspace, cx);
    assert!(drawn(cx, "new-project-note"), "the step being saved");
    write(&backend, PROBE_PATH, made("chk", "Checkout"), cx);
}
