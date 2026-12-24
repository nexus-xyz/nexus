use std::cell::RefCell;

use super::*;

struct Root(PathBuf);

impl Root {
    fn new() -> Root {
        let root = std::env::temp_dir().join(format!("wb-cloud-clone-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).expect("a folder");
        Root(root)
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shop() -> Vec<Repository> {
    repositories(&["acme/Web".into(), "acme/api".into()]).expect("two repositories")
}

/// What `git clone` of `url` leaves in `folder`.
fn cloned(folder: &Path, url: &str) {
    std::fs::create_dir_all(folder.join(".git")).expect("a folder");
    let config = format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n\tfetch = +refs/heads/*\n");
    std::fs::write(folder.join(".git/config"), config).expect("a config");
}

fn github(source: &str, made: &Path, _: &dyn Fn(Progress)) -> Result<(), String> {
    assert!(!made.exists(), "git clones into a new folder");
    cloned(made, &format!("git@github.com:{source}.git"));
    Ok(())
}

fn names(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).expect("a folder");
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn picked(root: &Root, name: &str) -> PathBuf {
    free_folder(&root.0, name, |folder| fits(folder, &shop(), false)).expect("a free name")
}

#[test]
fn a_folder_with_anything_else_in_it_is_never_used() {
    let root = Root::new();
    let shop_folder = root.folder("Shop");
    cloned(&shop_folder.join("Web"), "https://github.com/acme/web.git");
    std::fs::create_dir(shop_folder.join(".nexus-clone-old")).expect("a folder");
    assert_eq!(picked(&root, "Shop"), shop_folder, "a clone that was cut off continues");

    std::fs::write(shop_folder.join("notes.txt"), "mine").expect("a file");
    assert_eq!(picked(&root, "Shop"), root.0.join("Shop-2"));
    assert!(
        fits(&shop_folder, &shop(), true),
        "the project's own copy may hold more"
    );

    // The right name with another repository in it, with none, and as a file.
    cloned(&root.0.join("Shop-2/api"), "https://github.com/someone/api");
    std::fs::create_dir_all(root.0.join("Shop-3/api")).expect("a folder");
    std::fs::write(root.0.join("Shop-4"), "a file").expect("a file");
    assert_eq!(picked(&root, "Shop"), root.0.join("Shop-5"));
    assert!(!fits(&root.0.join("Shop-3"), &shop(), true));
}

#[test]
fn a_clone_that_half_failed_continues_and_keeps_what_was_there() {
    let root = Root::new();
    let folder = root.0.join("Shop");
    let heard = RefCell::new(Vec::new());
    let hear = |at: usize, step: Step| {
        if let Step::Ended(ended) = step {
            heard.borrow_mut().push((at, ended));
        }
    };
    let no_web = |source: &str, made: &Path, hear: &dyn Fn(Progress)| match source {
        "acme/Web" => Err("no access".to_owned()),
        _ => github(source, made, hear),
    };
    assert_eq!(clone_all(&folder, &shop(), ".nexus-clone-1", &no_web, &hear), Ok(false));
    assert_eq!(heard.take(), [(0, Err("no access".to_owned())), (1, Ok(()))]);
    assert_eq!(names(&folder), ["api"], "the hidden folder went away");

    std::fs::write(folder.join("api/work.txt"), "mine").expect("a file");
    let only_web = |source: &str, made: &Path, hear: &dyn Fn(Progress)| {
        assert_eq!(source, "acme/Web");
        github(source, made, hear)
    };
    assert_eq!(
        clone_all(&folder, &shop(), ".nexus-clone-2", &only_web, &hear),
        Ok(true)
    );
    assert_eq!(names(&folder), ["Web", "api"]);
    assert_eq!(
        std::fs::read_to_string(folder.join("api/work.txt")).expect("the file"),
        "mine"
    );
}

#[test]
fn a_folder_that_comes_while_git_works_stays() {
    let root = Root::new();
    let folder = root.0.join("Shop");
    let place = folder.join("Web");
    let meanwhile = |source: &str, made: &Path, hear: &dyn Fn(Progress)| {
        std::fs::create_dir_all(&place).expect("a folder");
        std::fs::write(place.join("work.txt"), "mine").expect("a file");
        github(source, made, hear)
    };
    let all = clone_all(&folder, &shop()[..1], ".nexus-clone-1", &meanwhile, &|_, _| {});
    assert_eq!(all, Ok(false));
    assert_eq!(names(&folder), ["Web"]);
    assert_eq!(names(&place), ["work.txt"]);
}

#[test]
fn repositories_with_one_name_get_two_folders() {
    let two = repositories(&["acme/web".into(), "other/Web".into(), "acme/api".into()]).expect("the repositories");
    let folders: Vec<&str> = two.iter().map(|repository| repository.folder.as_str()).collect();
    assert_eq!(folders, ["acme-web", "other-Web", "api"]);
    assert!(repositories(&["../up".into()]).is_err());
}

#[test]
fn a_projects_name_stays_one_folder_in_its_parent() {
    assert_eq!(folder_name("Web / App: 2"), "Web - App- 2");
    assert_eq!(folder_name(" .. "), "project");
    assert_eq!(folder_name("Shop."), "Shop");
}
