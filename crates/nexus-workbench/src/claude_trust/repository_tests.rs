use super::*;

#[test]
fn every_spelling_of_a_remote_is_one_name() {
    for remote in [
        "https://github.com/Acme/App.git",
        "https://token@github.com/acme/app",
        "https://github.com:443/acme/app/",
        "ssh://git@github.com/acme/app.git",
        "git@github.com:acme/app.git",
    ] {
        assert_eq!(remote_name(remote).as_deref(), Some("github.com/acme/app"), "{remote}");
    }
}

#[test]
fn only_an_address_that_proves_who_answers_is_asked() {
    for (remote, asked) in [
        (
            "https://token@GitHub.com/Acme/App.git",
            Some("https://GitHub.com/Acme/App"),
        ),
        ("git@github.com:acme/app.git", Some("git@github.com:acme/app")),
        ("ssh://me@github.com/acme/app", Some("ssh://git@github.com/acme/app")),
        ("http://github.com/acme/app", None),
        ("git://github.com/acme/app", None),
        ("ext::sh -c x% acme/app", None),
    ] {
        assert_eq!(address(remote).as_deref(), asked, "{remote}");
    }
}

#[test]
fn an_unusual_remote_has_no_name() {
    for remote in [
        "/srv/app.git",
        "file:///srv/acme/app",
        "C:\\acme\\app",
        "ext::sh -c x% acme/app",
        "https://github.com/acme/../acme/app",
        "https://github.com/acme/app?x=1",
        "https://-oProxyCommand=x/acme/app",
        "https://github.com/app",
        "",
    ] {
        assert_eq!(remote_name(remote), None, "{remote}");
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    std::fs::write(path, text).expect("written");
}

/// A repository with a worktree beside it, as git lays them out.
fn repository() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-repository-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let dir = dir.canonicalize().expect("resolved");
    let git = dir.join("app/.git");
    write(&git.join("HEAD"), "ref: refs/heads/main\n");
    write(
        &git.join("config"),
        "[remote \"origin\"]\n\turl = git@github.com:acme/app.git\n",
    );
    std::fs::create_dir_all(git.join("objects")).expect("a folder");
    std::fs::create_dir_all(git.join("refs")).expect("a folder");
    let own = git.join("worktrees/tree");
    write(&own.join("HEAD"), "ref: refs/heads/x\n");
    write(&own.join("commondir"), "../..\n");
    write(&own.join("gitdir"), &format!("{}\n", dir.join("tree/.git").display()));
    write(&dir.join("tree/.git"), &format!("gitdir: {}\n", own.display()));
    dir
}

#[test]
fn a_worktree_is_the_main_checkouts_repository_and_a_subfolder_has_its_own_place_in_it() {
    let dir = repository();
    std::fs::create_dir_all(dir.join("tree/sub")).expect("a folder");
    let main = Repository::of(&dir.join("app"));
    assert_eq!(main.folder, dir.join("app").display().to_string());
    assert_eq!(main.remote.as_deref(), Some("github.com/acme/app"));
    assert_eq!(Repository::of(&dir.join("tree")), main);
    let sub = Repository::of(&dir.join("tree/sub"));
    assert_eq!(sub.folder, dir.join("app").join("sub").display().to_string());
    assert_eq!(sub.remote, main.remote);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_folder_that_only_says_it_is_a_worktree_is_its_own() {
    let dir = repository();
    let own = dir.join("app/.git/worktrees/tree");
    // Somebody hands over a folder whose `.git` names a repository of this computer.
    write(&dir.join("other/.git"), &format!("gitdir: {}\n", own.display()));
    let other = Repository::of(&dir.join("other"));
    assert_eq!(other.folder, dir.join("other").display().to_string());
    assert_eq!(other.remote, None);
    std::fs::remove_dir_all(dir).ok();
}
