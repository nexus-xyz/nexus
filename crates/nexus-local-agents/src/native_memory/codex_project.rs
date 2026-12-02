use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use nexus_agent_memory::{Entry, NativeEntry, Repository, markdown};

use super::{lock, marked, note_metadata, read, write};

const DIRECTORY: &str = ".codex/memory/project";
const EXPORT: &str = ".codex/memory/project/nexus-shared-memory.md";

pub(super) fn read_worktrees(cwd: &Path, repository: &Repository) -> io::Result<Vec<(String, NativeEntry)>> {
    let mut entries = Vec::new();
    for checkout in Repository::worktrees(cwd) {
        entries.extend(read_checkout(&checkout, repository)?);
    }
    Ok(entries)
}

pub(super) fn read_checkout(checkout: &Path, repository: &Repository) -> io::Result<Vec<(String, NativeEntry)>> {
    if !checkout.join(DIRECTORY).is_dir() {
        return Ok(Vec::new());
    }
    let files = git(
        checkout,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "-z",
            "--",
            DIRECTORY,
        ],
    )?;
    if !files.status.success() {
        return Err(io::Error::other(format!(
            "Could not list local Codex notes in {}.",
            checkout.display()
        )));
    }

    let mut entries = Vec::new();
    let profile = checkout.to_string_lossy().into_owned();
    for file in files
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
    {
        let relative = Path::new(file);
        if relative.parent() != Some(Path::new(DIRECTORY)) || relative.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let source = checkout.join(relative);
        if fs::symlink_metadata(&source)?.is_file()
            && let Some(text) = read(&source)?
        {
            let text = marked::without(&text, |key| file == EXPORT && key == "project");
            let (metadata, body) = note_metadata(&text);
            entries.push((
                profile.clone(),
                NativeEntry {
                    scope: repository.scope(),
                    file: file.into(),
                    name: metadata.name,
                    description: metadata.description,
                    text: body.into(),
                },
            ));
        }
    }
    Ok(entries)
}

pub(super) fn write_checkout(checkout: &Path, entries: &[Entry]) -> io::Result<()> {
    let path = checkout.join(EXPORT);
    if entries.is_empty() && !path.exists() {
        return Ok(());
    }
    let exclude = exclude_path(checkout)?;
    let _lock = lock(exclude.parent().expect("Git exclude folder"))?;
    ensure_ignored(checkout, &exclude)?;
    let mut folder = checkout.to_path_buf();
    for component in [".codex", "memory", "project"] {
        folder.push(component);
        match fs::symlink_metadata(&folder) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(io::Error::other("Choose a checkout with a local Codex memory folder.")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => match fs::create_dir(&folder) {
                Ok(()) => {}
                Err(error)
                    if error.kind() == io::ErrorKind::AlreadyExists && fs::symlink_metadata(&folder)?.is_dir() => {}
                Err(error) => return Err(error),
            },
            Err(error) => return Err(error),
        }
    }
    if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::Error::other(
            "Use a regular file for the Codex project memory export.",
        ));
    }
    let old = read(&path)?.unwrap_or_default();
    write(&path, &marked::replace(&old, "project", &markdown(entries)))
}

fn exclude_path(checkout: &Path) -> io::Result<PathBuf> {
    let result = git(
        checkout,
        &["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"],
    )?;
    let path = String::from_utf8(result.stdout)
        .ok()
        .map(|path| PathBuf::from(path.trim_end_matches(['\r', '\n'])));
    let Some(path) = path.filter(|path| result.status.success() && path.is_absolute()) else {
        return Err(io::Error::other("Could not open the checkout's Git exclude file."));
    };
    Ok(path)
}

fn ensure_ignored(checkout: &Path, path: &Path) -> io::Result<()> {
    let ignored = || git(checkout, &["check-ignore", "-q", "--", EXPORT]).map(|output| output.status.success());
    if ignored()? {
        return Ok(());
    }
    let tracked = git(checkout, &["ls-files", "-z", "--", EXPORT])?;
    if !tracked.status.success() || !tracked.stdout.is_empty() {
        return Err(io::Error::other(
            "Remove the Codex memory export from Git tracking before exporting.",
        ));
    }
    let old = read(path)?.unwrap_or_default();
    let rule = format!("/{EXPORT}");
    if !old.lines().any(|line| line == rule) {
        let separator = if old.is_empty() || old.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        write(path, &format!("{old}{separator}{rule}\n"))?;
    }
    if ignored()? {
        Ok(())
    } else {
        Err(io::Error::other(
            "Ignore the Codex project memory export in Git before exporting.",
        ))
    }
}

fn git(checkout: &Path, args: &[&str]) -> io::Result<Output> {
    let mut command = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x08000000);
    }
    command.current_dir(checkout).args(args).output()
}
