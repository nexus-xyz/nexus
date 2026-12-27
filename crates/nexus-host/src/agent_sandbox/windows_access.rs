use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use nexus_desktop_core::agent_sandbox::{Plan, WindowsAccess, icacls_args, icacls_has_entry};
use nexus_workbench::process;

use super::sandbox_start_error;

pub(super) fn icacls() -> io::Result<PathBuf> {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .map(|root| root.join("System32").join("icacls.exe"))
        .ok_or_else(|| sandbox_start_error("Restore the path to the Windows system folder."))
}

pub(super) fn folder_dacl(dir: &Path, icacls: &Path) -> io::Result<String> {
    let temp = tempfile::tempdir()?;
    let file = temp.path().join("acl");
    run_icacls(icacls, |command| command.arg(dir).arg("/save").arg(&file))?;
    let bytes = std::fs::read(file)?;
    if bytes.len() % 2 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Windows returned an invalid permissions listing",
        ));
    }
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    let listing = String::from_utf16_lossy(&units);
    listing
        .lines()
        .nth(1)
        .filter(|line| line.starts_with("D:"))
        .map(str::to_owned)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Windows did not list the folder permissions",
            )
        })
}

fn run_icacls(
    icacls: &Path,
    args: impl FnOnce(&mut std::process::Command) -> &mut std::process::Command,
) -> io::Result<()> {
    let output = args(&mut process::command(icacls)).stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = detail.trim();
    Err(io::Error::other(if detail.is_empty() {
        output.status.to_string()
    } else {
        detail.to_owned()
    }))
}

/// Apply the access rules before starting the restricted process.
pub fn close_folders(plan: &Plan) -> io::Result<()> {
    close_folders_with(plan, &icacls()?)
}

pub(super) fn close_folders_with(plan: &Plan, icacls: &Path) -> io::Result<()> {
    use WindowsAccess::*;

    // A file's folder comes first, so nobody puts another file in its place. A closed folder already refuses that, and
    // its own entries reach what is in it.
    let held: std::collections::BTreeSet<&Path> = plan
        .files
        .iter()
        .filter_map(|file| file.parent())
        .filter(|dir| !plan.closed.iter().any(|closed| closed == dir))
        .collect();
    let paths = plan
        .closed
        .iter()
        .map(|dir| (dir, &[Closed, Owner][..]))
        .chain(plan.open.iter().map(|dir| (dir, &[Open][..])))
        .chain(
            plan.read_only
                .iter()
                .map(|dir| (dir, &[DenyChanges, ReadExecute, Owner][..])),
        )
        .map(|(dir, entries)| (dir.as_path(), entries, true))
        .chain(held.into_iter().map(|dir| (dir, &[HeldFolder, OwnerHere][..], true)))
        .chain(
            plan.files
                .iter()
                .map(|file| (file.as_path(), &[ClosedFile, OwnerHere][..], false)),
        );
    for (dir, entries, folder) in paths {
        let with_folder = |error: io::Error| {
            sandbox_start_error(&format!(
                "Nexus cannot set sandbox access for {}. {error}. Check its permissions and try again.",
                dir.display(),
            ))
        };
        match dir.metadata() {
            Ok(metadata) if metadata.is_dir() == folder => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(with_folder(error)),
            _ if folder => return Err(with_folder(io::Error::other("The path must be a folder"))),
            _ => return Err(with_folder(io::Error::other("The path must be a file"))),
        }
        let dacl = folder_dacl(dir, icacls).map_err(with_folder)?;
        for &entry in entries {
            if !icacls_has_entry(&dacl, entry) {
                run_icacls(icacls, |command| command.args(icacls_args(dir, entry))).map_err(with_folder)?;
            }
        }
    }
    Ok(())
}
