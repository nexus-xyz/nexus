use super::{Filter, Repository, SharedMemory, Source, Store, TestAppContext, build_view};
use crate::pages::Theme;
use crate::palette::{Palette, ThemeChoice};
use gpui_kit::{Context, Entity, IntoElement, Modifiers, Render, Window, WindowAppearance, point, px};
use nexus_agent_memory::Scope;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn git_checkout(parent: &Path, name: &str) -> PathBuf {
    let checkout = parent.join(name);
    std::fs::create_dir(&checkout).expect("checkout directory");
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&checkout)
            .status()
            .expect("start git")
            .success()
    );
    Repository::checkout(&checkout).expect("checkout root")
}

pub(super) fn git(checkout: &Path, args: &[&str]) {
    let result = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(checkout)
        .output()
        .expect("run fixture Git command");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

fn shown(page: &SharedMemory) -> Vec<String> {
    page.visible
        .iter()
        .map(|index| page.snapshot.entries[*index].entry.text.clone())
        .collect()
}

#[gpui_kit::test]
fn shared_memory_restores_the_chosen_folder_across_app_restarts(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let checkout = git_checkout(temp.path(), "checkout");
    let repo = Repository::discover(&checkout).expect("fixture repository");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    store
        .remember(Scope::Personal, Source::Person, "For all projects.")
        .expect("save personal note");

    let selection_file = temp.path().join("config/shared-memory-repository.json");
    let page = cx.update(|cx| build_view(Ok(store.clone()), Some(selection_file.clone()), cx));
    cx.run_until_parked();
    page.update(cx, |page, cx| page.select_repository(checkout.clone(), cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        // Choosing a folder picks its repository, which has no notes yet.
        assert_eq!(page.filter, Filter::Repository(scope_key(&repo.scope())));
        assert!(shown(page).is_empty());
        assert_eq!(page.snapshot.repositories.len(), 1);
    });
    drop(page);

    let cx = TestAppContext::single();
    let reopened = cx.update(|cx| build_view(Ok(store), Some(selection_file), cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = reopened.read(cx);
        assert_eq!(
            page.snapshot.checkouts.exchange_checkout(&page.snapshot.selection),
            Some(checkout.as_path())
        );
        assert_eq!(page.filter, Filter::Repository(scope_key(&repo.scope())));
        assert!(shown(page).is_empty());
    });
}

pub(super) fn scope_key(scope: &Scope) -> String {
    match scope {
        Scope::Repository(key) => key.clone(),
        _ => unreachable!("a repository scope"),
    }
}

#[gpui_kit::test]
fn the_list_shows_every_scope_and_filters_by_pill(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    let a = Scope::Repository("remote:github.com/o/a".into());
    let b = Scope::Repository("remote:example.com/o/b".into());
    store.remember(Scope::Personal, Source::Person, "Mine").expect("save");
    let in_a = store.remember(a.clone(), Source::Person, "In A").expect("save");
    store.remember(b.clone(), Source::Person, "In B").expect("save");

    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        assert_eq!(shown(page), ["In B", "In A", "Mine"]);
        let titles: Vec<_> = page
            .snapshot
            .repositories
            .iter()
            .map(|pill| pill.title.as_str())
            .collect();
        assert_eq!(titles, ["example.com/o/b", "o/a"]);
        assert!(page.snapshot.entries[1].detail.starts_with("o/a · You · "));
        assert_eq!(
            page.snapshot.counts.forget_question(),
            "Forget 2 notes in 2 repositories and 1 shared note?"
        );
    });
    page.update(cx, |page, cx| page.set_filter(Filter::AllProjects, cx));
    cx.read(|cx| assert_eq!(shown(page.read(cx)), ["Mine"]));
    page.update(cx, |page, cx| page.set_filter(Filter::Repository(scope_key(&a)), cx));
    cx.read(|cx| assert_eq!(shown(page.read(cx)), ["In A"]));

    // Forget works for a note in a repository no folder was chosen for.
    page.update(cx, |page, cx| page.forget(in_a.id, cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        // The repository has no notes left, so the list falls back to All.
        assert_eq!(page.filter, Filter::All);
        assert_eq!(shown(page), ["In B", "Mine"]);
    });
    assert_eq!(store.all_entries().expect("read").entries.len(), 2);
}

#[gpui_kit::test]
fn a_deleted_chosen_folder_does_not_stop_the_page(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let checkout = git_checkout(temp.path(), "checkout");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    let note = store.remember(Scope::Personal, Source::Person, "Mine").expect("save");
    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    page.update(cx, |page, cx| page.select_repository(checkout.clone(), cx));
    cx.run_until_parked();
    std::fs::remove_dir_all(&checkout).expect("delete the folder");

    page.update(cx, |page, cx| page.forget(note.id, cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        assert_eq!(page.error, None);
        assert_eq!(page.notice.as_deref(), Some("Forgot the note."));
        assert!(
            page.snapshot
                .checkouts
                .exchange_checkout(&page.snapshot.selection)
                .is_none()
        );
    });
}

#[gpui_kit::test]
fn forget_all_asks_with_counts_read_when_it_opens(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    store.remember(Scope::Personal, Source::Person, "Mine").expect("save");
    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    // An agent saves a note after the page last read the list.
    store
        .remember(Scope::Repository("remote:github.com/o/r".into()), Source::Person, "New")
        .expect("save");
    page.update(cx, |page, cx| page.ask_forget_all(cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        assert!(page.confirming_forget == Some(super::ForgetConfirmation::All));
        assert_eq!(
            page.snapshot.counts.forget_question(),
            "Forget 1 note in 1 repository and 1 shared note?"
        );
    });
}

#[gpui_kit::test]
fn a_note_moves_or_copies_from_the_list(cx: &mut TestAppContext) {
    use nexus_agent_memory::Destination;
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    let repo = Scope::Repository("remote:github.com/o/r".into());
    let agent = Source::Session {
        agent: "claude".into(),
        session: "s".into(),
    };
    let saved = store
        .remember(repo.clone(), agent, "Saved in the wrong place")
        .expect("save");
    store.remember(Scope::Personal, Source::Person, "Mine").expect("save");
    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        page.start_moving(saved.id, cx);
        page.moving.as_mut().expect("Move to… is open").to = Some(Destination::AllProjects);
        page.finish_moving(false, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let page = page.read(cx);
        assert_eq!(page.notice.as_deref(), Some("Moved the note to all your projects."));
        assert!(page.moving.is_none());
    });
    // An agent's note for all projects is a shared one, under Shared with the person's.
    assert_eq!(store.locate(saved.id).expect("read"), Some(Scope::Shared));
    page.update(cx, |page, cx| page.set_filter(Filter::AllProjects, cx));
    cx.read(|cx| {
        let mut texts = shown(page.read(cx));
        texts.sort();
        assert_eq!(texts, ["Mine", "Saved in the wrong place"]);
    });

    page.update(cx, |page, cx| {
        page.start_moving(saved.id, cx);
        page.moving.as_mut().expect("Move to… is open").to = Some(Destination::Repository(scope_key(&repo)));
        page.finish_moving(true, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(page.read(cx).notice.as_deref(), Some("Copied the note to o/r.")));
    assert_eq!(store.all_entries().expect("read").entries.len(), 3);
}

#[gpui_kit::test]
fn the_page_lists_each_projects_memory_choice(cx: &mut TestAppContext) {
    use nexus_agent_memory::Sharing;
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    let read: super::ReadProjects = std::sync::Arc::new(|| {
        vec![super::ProjectSharing {
            id: "p1".into(),
            name: "api".into(),
            sharing: Sharing::Repository,
        }]
    });
    let page = cx.update(|cx| super::build_view_with(Ok(store), None, read, None, cx));
    cx.run_until_parked();
    cx.read(|cx| {
        let projects = &page.read(cx).snapshot.projects;
        assert_eq!(projects.len(), 1);
        assert_eq!(super::projects::label(projects[0].sharing), "This repository only");
    });
    // With no runner to keep the choice, the page says what to do.
    page.update(cx, |page, cx| page.set_project_sharing("p1".into(), Sharing::Off, cx));
    cx.read(|cx| {
        assert_eq!(
            page.read(cx).error.as_deref(),
            Some("Open Code once to change a project's memory.")
        )
    });
}

struct SettingsFixture(Entity<SharedMemory>);

impl Render for SettingsFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

#[gpui_kit::test]
fn change_lists_clones_and_closes_on_escape_outside_click_or_selection(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let first = git_checkout(temp.path(), "first");
    let second = git_checkout(temp.path(), "second");
    let third = git_checkout(temp.path(), "third");
    for checkout in [&first, &second, &third] {
        git(
            checkout,
            &["remote", "add", "origin", "https://github.com/o/repository.git"],
        );
    }
    git(&first, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let worktree = temp.path().join("linked");
    git(&first, &["worktree", "add", "--detach", worktree.to_str().unwrap()]);
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).unwrap();
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store), None, cx))
    });
    cx.run_until_parked();
    let page = fixture.read_with(cx, |fixture, _| fixture.0.clone());
    page.update_in(cx, |page, _, cx| page.select_repository(worktree, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let choose = cx.debug_bounds("memory-repository").expect("Choose folder");
    assert!(cx.debug_bounds("memory-change-checkout").is_none());

    cx.simulate_click(choose.center(), Modifiers::default());
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![second.clone()])
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let change = cx.debug_bounds("memory-change-checkout").expect("Change");
    cx.simulate_click(change.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-0").is_some());
    assert!(cx.debug_bounds("memory-checkout-1").is_some());
    assert!(cx.debug_bounds("memory-checkout-2").is_none());
    assert!(cx.debug_bounds("memory-checkout-folder").is_some());
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-menu").is_none());

    cx.simulate_click(change.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-menu").is_some());
    let title = cx.debug_bounds("shared-memory-switch").expect("page switch");
    cx.simulate_click(point(title.left() - px(40.), title.center().y), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-menu").is_none());

    cx.simulate_click(change.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let option = cx.debug_bounds("memory-checkout-0").expect("first clone");
    cx.simulate_click(option.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-menu").is_none());
    page.read_with(cx, |page, _| {
        assert_eq!(
            page.snapshot.checkouts.exchange_checkout(&page.snapshot.selection),
            Some(first.as_path())
        );
    });

    let change = cx.debug_bounds("memory-change-checkout").expect("Change");
    cx.simulate_click(change.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let folder = cx
        .debug_bounds("memory-checkout-folder")
        .expect("Choose folder in menu");
    cx.simulate_click(folder.center(), Modifiers::default());
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![third.clone()]));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-menu").is_none());
    page.read_with(cx, |page, _| {
        assert_eq!(
            page.snapshot.checkouts.exchange_checkout(&page.snapshot.selection),
            Some(third.as_path())
        );
    });

    for id in ["memory-filter-personal", "memory-filter-all"] {
        let pill = cx.debug_bounds(id).expect("shared notes filter");
        cx.simulate_click(pill.center(), Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("memory-exchange-scope").is_some());
        assert!(cx.debug_bounds("memory-change-checkout").is_none());
    }

    let repository = cx.debug_bounds("memory-filter-0").expect("repository filter");
    cx.simulate_click(repository.center(), Modifiers::default());
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert_eq!(
            page.snapshot.checkouts.exchange_checkout(&page.snapshot.selection),
            Some(third.as_path())
        );
    });
}

#[gpui_kit::test]
fn the_exchange_rows_ask_which_checkout_to_use(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let first = git_checkout(temp.path(), "first");
    let second = first.parent().expect("fixture root").join("second");
    for args in [
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.test",
            "commit",
            "--allow-empty",
            "-m",
            "Initial",
        ][..],
        &["worktree", "add", "--detach", second.to_str().expect("checkout path")],
    ] {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&first)
                .status()
                .expect("git")
                .success()
        );
    }
    let repo = Repository::discover(&first).expect("repository");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    store
        .remember(repo.scope(), Source::Person, "Repository note")
        .expect("save note");
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store), None, cx))
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let repository = cx.debug_bounds("memory-filter-0").expect("repository pill");
    cx.simulate_click(repository.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("memory-checkout-0").is_some());
    let choice = cx.debug_bounds("memory-checkout-1").expect("second checkout");
    cx.update(|_, cx| {
        let page = fixture.read(cx).0.read(cx);
        assert!(
            page.snapshot
                .checkouts
                .exchange_checkout(&page.snapshot.selection)
                .is_none()
        );
    });
    cx.simulate_click(choice.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let page = fixture.read(cx).0.read(cx);
        assert_eq!(
            page.snapshot.checkouts.exchange_checkout(&page.snapshot.selection),
            Some(second.as_path())
        );
    });
}

#[gpui_kit::test]
fn entries_scroll_and_forget_all_requires_confirmation(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    for i in 0..24 {
        store
            .remember(Scope::Personal, Source::Person, &format!("Note {i}"))
            .expect("save note");
    }
    let (fixture, cx) = cx.add_window_view(|_, cx| {
        gpui_kit::init(cx);
        cx.set_global(Theme(Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark)));
        SettingsFixture(build_view(Ok(store.clone()), None, cx))
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let track = cx.debug_bounds("memory-entries-scrollbar").expect("visible scrollbar");
    cx.simulate_click(
        point(
            track.origin.x + track.size.width - px(3.),
            track.origin.y + track.size.height * 0.75,
        ),
        Modifiers::default(),
    );
    cx.update(|_, cx| {
        let page = fixture.read(cx).0.read(cx);
        assert!(page.entries_scroll.0.borrow().base_handle.offset().y < px(0.));
    });

    let button = cx.debug_bounds("memory-forget-all").expect("bulk forget button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(store.entries(None).expect("notes before confirmation").len(), 24);

    let confirm = cx
        .debug_bounds("memory-confirm-forget-all")
        .expect("confirmation button");
    cx.simulate_click(confirm.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(store.entries(None).expect("notes after confirmation").is_empty());

    cx.update(|window, cx| window.draw(cx).clear(cx));
    let switch = cx.debug_bounds("shared-memory-switch").expect("shared memory switch");
    cx.simulate_click(switch.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(!store.enabled().expect("read switch after a single click"));
    cx.update(|_, cx| assert!(!fixture.read(cx).0.read(cx).confirming_off));
}

#[gpui_kit::test]
fn stored_notes_in_another_repository_still_prompt_for_export(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let store = Store::new(temp.path().join("memory"));
    store.set_enabled(true).expect("enable shared memory");
    store
        .remember(
            Scope::Repository("another-repo".into()),
            Source::Person,
            "Note in another repository",
        )
        .expect("store note");

    let page = cx.update(|cx| build_view(Ok(store.clone()), None, cx));
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(page.read(cx).snapshot.entries.len(), 1));
    page.update(cx, |page, cx| page.toggle(cx));
    cx.run_until_parked();
    assert!(store.enabled().expect("read switch"));
    cx.read(|cx| assert!(page.read(cx).confirming_off));
}
