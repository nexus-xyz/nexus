//! Deletes a file of a session's folder, while it is still the one that the person looked at.

use std::fs::File;
use std::path::Path;

use super::files::{hashed, unreadable};
use super::path::resolve_link;
use super::{Found, Problem};

/// Deletes the file at `path` when its hash is `base`. A folder and a link are refused: a folder holds files that the
/// person did not look at, and what a link shows is another file.
pub(super) fn delete(root: &Path, path: &str, base: &str) -> Found<()> {
    let place = resolve_link(root, path)?;
    if place.in_git() {
        return Err(Problem::of("path_protected", "path", format!("{path} is inside .git.")));
    }
    let look = || std::fs::symlink_metadata(&place.full).map_err(|error| unreadable(path, &error));
    let there = look()?;
    if !there.is_file() {
        return Err(Problem::argument("path", format!("{path} is not a file.")));
    }
    let mut file = File::open(&place.full).map_err(|error| unreadable(path, &error))?;
    let failed = |error: std::io::Error| Problem::failed(format!("Could not delete {path}: {error}"));
    let (now, _) = hashed(&mut file).map_err(failed)?;
    drop(file);
    // A large file takes a while to read, and an agent can write to it meanwhile.
    let after = look()?;
    let same = there.len() == after.len() && there.modified().ok() == after.modified().ok();
    if now != base || !same || !after.is_file() {
        let message = format!("{path} is not the file the app read.");
        return Err(Problem::of("file_changed", "baseSha256", message));
    }
    std::fs::remove_file(&place.full).map_err(failed)
}

#[cfg(test)]
mod tests {
    use sha2::{Digest as _, Sha256};

    use super::*;

    fn hash(text: &str) -> String {
        super::super::files::hex(Sha256::digest(text))
    }

    #[test]
    fn only_the_file_the_person_looked_at_goes() {
        let root = tempfile::tempdir().expect("a folder");
        let root = root.path();
        std::fs::create_dir_all(root.join("new/.git")).expect("folders");
        for name in ["new/a.txt", "new/b.txt", "new/.git/config"] {
            std::fs::write(root.join(name), "draft\n").expect("a file");
        }
        let code = |path: &str, base: &str| delete(root, path, base).map_err(|problem| problem.code);
        let seen = hash("draft\n");
        for (path, refused) in [
            ("new", "invalid_request"),
            (".", "invalid_request"),
            ("new/none.txt", "file_not_found"),
            ("new/a.txt/b", "file_not_found"),
            ("new/.git/config", "path_protected"),
            ("../a.txt", "path_outside_session"),
        ] {
            assert_eq!(code(path, &seen), Err(refused), "{path}");
        }
        // The agent wrote to it since.
        std::fs::write(root.join("new/a.txt"), "more work\n").expect("a file");
        assert_eq!(code("new/a.txt", &seen), Err("file_changed"));
        assert!(root.join("new/a.txt").exists());

        assert_eq!(code("new/b.txt", &seen), Ok(()));
        assert!(!root.join("new/b.txt").exists() && root.join("new/a.txt").exists());
        assert_eq!(code("new/b.txt", &seen), Err("file_not_found"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_never_followed_and_never_deleted() {
        use std::os::unix::fs::symlink;
        let home = tempfile::tempdir().expect("a folder");
        let root = home.path().join("session");
        std::fs::create_dir_all(root.join("src")).expect("folders");
        std::fs::create_dir(home.path().join("other")).expect("a folder");
        for file in [root.join("src/a.txt"), home.path().join("other/a.txt")] {
            std::fs::write(file, "draft\n").expect("a file");
        }
        symlink("src/a.txt", root.join("inside")).expect("a link");
        symlink(home.path().join("other/a.txt"), root.join("outside")).expect("a link");
        symlink(home.path().join("other"), root.join("away")).expect("a link");
        symlink("src", root.join("code")).expect("a link");
        let code = |path: &str| delete(&root, path, &hash("draft\n")).map_err(|problem| problem.code);
        for link in ["inside", "outside"] {
            assert_eq!(code(link), Err("invalid_request"), "{link}");
            assert!(std::fs::symlink_metadata(root.join(link)).is_ok(), "{link}");
        }
        assert_eq!(code("away/a.txt"), Err("path_outside_session"));
        assert!(home.path().join("other/a.txt").exists() && root.join("src/a.txt").exists());
        // A linked folder inside the session's folder leads to the file itself.
        assert_eq!(code("code/a.txt"), Ok(()));
        assert!(!root.join("src/a.txt").exists());
    }
}
