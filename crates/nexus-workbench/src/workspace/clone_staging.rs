//! The hidden folder that a project's repositories are cloned in, inside the project's folder, until each is whole
//! (`cloud_clone`). A crash leaves it. The next clone into the same project's folder removes it, but only when it is
//! provably this feature's and no clone uses it: it has our marker, which names it, and nobody holds the marker's lock.
//! The system lets a lock go when its process ends, however that ends.

use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

/// How the folder's name starts.
pub(super) const PREFIX: &str = ".nexus-clone-";

/// The marker's name in the folder.
const MARKER: &str = "nexus-clone-marker";

/// What the marker of folder `name` holds. A folder that was copied or renamed has another name, so it is not ours.
fn marker_text(name: &str) -> String {
    format!("Nexus clones a project in {name}. The next clone removes what a crash left here.\n")
}

/// The hidden folder of a clone that runs. It goes away with the clone.
pub(super) struct Staging {
    pub(super) folder: PathBuf,
    /// Its marker, locked.
    marker: Option<File>,
}

impl Staging {
    /// A new folder in `project` for clone `id`. One of that name that is there already is an error.
    pub(super) fn make(project: &Path, id: &str) -> std::io::Result<Staging> {
        let name = format!("{PREFIX}{id}");
        let folder = project.join(&name);
        std::fs::create_dir(&folder)?;
        let mut staging = Staging { folder, marker: None };
        let mut marker = File::create_new(staging.folder.join(MARKER))?;
        // Locked before it says anything, so no other clone sees a marker that is free. With no locks on this disk, a
        // clone elsewhere gets none either and leaves the folder.
        let _ = marker.try_lock();
        marker.write_all(marker_text(&name).as_bytes())?;
        staging.marker = Some(marker);
        Ok(staging)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // Windows removes no file that is open.
        drop(self.marker.take());
        if let Err(error) = std::fs::remove_dir_all(&self.folder) {
            eprintln!("nexus-workbench: could not remove {}: {error}", self.folder.display());
        }
    }
}

/// Removes from `project` each hidden folder that a clone left when its process ended.
pub(super) fn sweep(project: &Path) {
    for entry in std::fs::read_dir(project).into_iter().flatten().flatten() {
        let folder = entry.path();
        if is_left(&folder)
            && let Err(error) = std::fs::remove_dir_all(&folder)
        {
            eprintln!("nexus-workbench: could not remove {}: {error}", folder.display());
        }
    }
}

/// Whether `folder` is ours and no clone uses it. Anything that cannot be read is not ours.
fn is_left(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let marker = folder.join(MARKER);
    // Of the entries themselves: a link to one of ours is not ours.
    let real = |path: &Path, is: fn(&std::fs::Metadata) -> bool| path.symlink_metadata().is_ok_and(|entry| is(&entry));
    if !name.starts_with(PREFIX) || !real(folder, |entry| entry.is_dir()) || !real(&marker, |entry| entry.is_file()) {
        return false;
    }
    // Written to, so that every file system can lock it.
    let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&marker) else {
        return false;
    };
    if file.try_lock().is_err() {
        return false;
    }
    let mut text = String::new();
    file.read_to_string(&mut text).is_ok() && text == marker_text(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_with_our_marker_that_no_clone_holds_is_removed() {
        let project = tempfile::tempdir().expect("a folder");
        let project = project.path();
        let left = |name: &str, marker: Option<String>| {
            let folder = project.join(name);
            std::fs::create_dir_all(folder.join("web")).expect("a folder");
            if let Some(marker) = marker {
                std::fs::write(folder.join(MARKER), marker).expect("a marker");
            }
        };
        let ours = |name: &str| Some(marker_text(name));
        left(".nexus-clone-crashed", ours(".nexus-clone-crashed"));
        left(".nexus-clone-no-marker", None);
        left(".nexus-clone-cut-off", Some(String::new()));
        left(".nexus-clone-a-copy", ours(".nexus-clone-other"));
        left("web", ours("web"));
        let runs = Staging::make(project, "runs").expect("a hidden folder");

        sweep(project);

        let mut names: Vec<String> = std::fs::read_dir(project)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let kept = [
            ".nexus-clone-a-copy",
            ".nexus-clone-cut-off",
            ".nexus-clone-no-marker",
            ".nexus-clone-runs",
            "web",
        ];
        assert_eq!(names, kept);
        drop(runs);
        assert!(!project.join(".nexus-clone-runs").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_never_followed() {
        let root = tempfile::tempdir().expect("a folder");
        let (project, elsewhere) = (root.path().join("project"), root.path().join("elsewhere"));
        let name = ".nexus-clone-link";
        std::fs::create_dir_all(&project).expect("a folder");
        std::fs::create_dir_all(&elsewhere).expect("a folder");
        std::fs::write(elsewhere.join(MARKER), marker_text(name)).expect("a marker");
        std::os::unix::fs::symlink(&elsewhere, project.join(name)).expect("a link");
        sweep(&project);
        assert!(elsewhere.join(MARKER).exists() && project.join(name).symlink_metadata().is_ok());
    }
}
