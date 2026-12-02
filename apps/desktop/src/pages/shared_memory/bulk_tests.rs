use super::*;
use gpui_kit::VisualTestContext;
use nexus_agent_memory::Destination;

fn click(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let target = cx.debug_bounds(id).unwrap_or_else(|| panic!("Missing {id}"));
    cx.simulate_click(target.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn select_all_moves_every_note_in_the_repository_filter(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let repo = Scope::Repository("remote:github.com/o/r".into());
    let other = Scope::Repository("remote:github.com/o/other".into());
    let repo_ids: Vec<_> = (0..12)
        .map(|index| {
            store
                .remember(repo.clone(), Source::Person, &format!("Note {index}"))
                .expect("save")
                .id
        })
        .collect();
    let outside = store
        .remember(other.clone(), Source::Person, "Other repository")
        .expect("save");
    let shared = store
        .remember(Scope::Personal, Source::Person, "Already shared")
        .expect("save");
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store.clone()), None, cx))
    });
    cx.run_until_parked();
    let page = fixture.read_with(cx, |fixture, _| fixture.0.clone());
    click(cx, "memory-filter-1");
    click(cx, "memory-select-all");
    page.read_with(cx, |page, _| {
        assert_eq!(page.filter, Filter::Repository(scope_key(&repo)));
        assert_eq!(page.selected_notes.len(), repo_ids.len());
    });
    click(cx, "memory-bulk-move");
    click(cx, "memory-move-all");
    click(cx, "memory-move");
    page.read_with(cx, |page, _| {
        assert_eq!(page.notice.as_deref(), Some("Moved 12 notes to Shared."));
        assert!(page.selected_notes.is_empty());
    });
    for id in repo_ids {
        assert_eq!(store.locate(id).expect("scope"), Some(Scope::Personal));
    }
    assert_eq!(store.locate(outside.id).expect("scope"), Some(other));
    assert_eq!(store.locate(shared.id).expect("scope"), Some(Scope::Personal));
}

#[gpui_kit::test]
fn selection_drops_missing_notes_on_refresh_and_clears_on_filter_change(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let missing = store
        .remember(Scope::Personal, Source::Person, "Removed")
        .expect("save");
    let kept = store.remember(Scope::Personal, Source::Person, "Kept").expect("save");
    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    page.update(cx, |page, cx| page.select_all_notes(cx));
    assert!(store.forget_by_id(missing.id).expect("forget"));
    page.update(cx, |page, cx| page.operate(|_, _| Ok(None), cx));
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(page.read(cx).selected_notes, [kept.id].into()));
    page.update(cx, |page, cx| page.pick_filter(Filter::AllProjects, cx));
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(page.read(cx).filter, Filter::AllProjects);
        assert!(page.read(cx).selected_notes.is_empty());
    });
}

#[gpui_kit::test]
fn bulk_move_reports_a_missing_note_and_moves_the_rest(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let repo = Scope::Repository("remote:github.com/o/r".into());
    let missing = store.remember(repo.clone(), Source::Person, "Removed").expect("save");
    let kept = store.remember(repo, Source::Person, "Kept").expect("save");
    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    page.update(cx, |page, cx| page.select_all_notes(cx));
    assert!(store.forget_by_id(missing.id).expect("forget"));
    page.update(cx, |page, cx| {
        page.start_bulk_transfer(false, cx);
        page.moving.as_mut().expect("destination panel").to = Some(Destination::AllProjects);
        page.finish_moving(false, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        assert_eq!(
            page.notice.as_deref(),
            Some("Moved 1 note to Shared. 1 note could not be moved.")
        );
        assert!(page.selected_notes.is_empty());
        assert_eq!(shown(page), ["Kept"]);
    });
    assert_eq!(store.locate(kept.id).expect("scope"), Some(Scope::Personal));
}

#[gpui_kit::test]
fn bulk_forget_confirms_once_and_forgets_only_checked_notes(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let first = store.remember(Scope::Personal, Source::Person, "First").expect("save");
    let second = store.remember(Scope::Personal, Source::Person, "Second").expect("save");
    let kept = store.remember(Scope::Personal, Source::Person, "Kept").expect("save");
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store.clone()), None, cx))
    });
    cx.run_until_parked();
    click(cx, format!("memory-select-{}", first.id).leak());
    click(cx, format!("memory-select-{}", second.id).leak());
    click(cx, "memory-bulk-forget");
    assert_eq!(store.all_entries().expect("read").entries.len(), 3);
    click(cx, "memory-bulk-confirm");
    let page = fixture.read_with(cx, |fixture, _| fixture.0.clone());
    page.read_with(cx, |page, _| {
        assert_eq!(page.notice.as_deref(), Some("Forgot 2 notes."));
        assert!(page.selected_notes.is_empty());
    });
    assert_eq!(store.all_entries().expect("read").entries[0].id, kept.id);
}

#[gpui_kit::test]
fn bulk_copy_keeps_originals_and_skips_notes_already_in_the_destination(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let repo = Scope::Repository("remote:github.com/o/r".into());
    let from_repo = store
        .remember(repo.clone(), Source::Person, "From the repository")
        .expect("save");
    let shared = store
        .remember(Scope::Personal, Source::Person, "Already shared")
        .expect("save");
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store.clone()), None, cx))
    });
    cx.run_until_parked();
    click(cx, "memory-select-all");
    click(cx, "memory-bulk-copy");
    click(cx, "memory-move-all");
    click(cx, "memory-copy");
    let page = fixture.read_with(cx, |fixture, _| fixture.0.clone());
    page.read_with(cx, |page, _| {
        assert_eq!(
            page.notice.as_deref(),
            Some("Copied 1 note to Shared. 1 note was already there.")
        );
        assert!(page.selected_notes.is_empty());
    });
    let notes = store.all_entries().expect("read").entries;
    assert_eq!(notes.len(), 3);
    assert!(notes.iter().any(|note| note.id == from_repo.id && note.scope == repo));
    assert!(
        notes
            .iter()
            .any(|note| note.id != from_repo.id && note.text == from_repo.text && note.scope == Scope::Personal)
    );
    assert!(notes.iter().any(|note| note.id == shared.id));
}
