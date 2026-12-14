use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use super::{PackageManager, SystemPackage};

const QUERY_TIMEOUT: Duration = Duration::from_secs(1);

fn query(program: &str, args: &[&OsStr]) -> Option<String> {
    let mut command = crate::command(Path::new(program));
    command.args(args).env("LC_ALL", "C");
    let (status, stdout, _) = crate::run_with_deadline(command, QUERY_TIMEOUT)?;
    (status == Some(0)).then_some(stdout)
}

pub(super) fn system_owner(path: &Path) -> Option<SystemPackage> {
    // Package ownership comes from the host's package database.
    for (manager, program) in [
        (PackageManager::Pacman, "/usr/bin/pacman"),
        (PackageManager::Apt, "/usr/bin/dpkg"),
        (PackageManager::Dnf, "/usr/bin/rpm"),
        (PackageManager::Apk, "/sbin/apk"),
        (PackageManager::Apk, "/usr/sbin/apk"),
        (PackageManager::Apk, "/usr/bin/apk"),
    ] {
        if let Some(found) = owner_with(
            manager,
            path,
            |args| query(program, args),
            |package| {
                query(
                    "/usr/bin/dpkg-query",
                    &["-W".as_ref(), "-f=${Version}".as_ref(), "--".as_ref(), package.as_ref()],
                )
            },
        ) {
            return Some(found);
        }
    }
    None
}

fn owner_with(
    manager: PackageManager,
    path: &Path,
    query: impl FnOnce(&[&OsStr]) -> Option<String>,
    apt_version: impl FnOnce(&str) -> Option<String>,
) -> Option<SystemPackage> {
    let requested = path.to_str()?;
    let path = path.as_os_str();
    let args: &[&OsStr] = match manager {
        PackageManager::Pacman => &["-Qo".as_ref(), "--".as_ref(), path],
        PackageManager::Apt => &["-S".as_ref(), "--".as_ref(), path],
        PackageManager::Dnf => &[
            "-qf".as_ref(),
            "--qf".as_ref(),
            "%{NAME} %{VERSION}-%{RELEASE}".as_ref(),
            "--".as_ref(),
            path,
        ],
        PackageManager::Apk => &["info".as_ref(), "--who-owns".as_ref(), path],
    };
    let output = query(args)?;
    let line = output.lines().next()?.trim();
    let (package, version) = match manager {
        PackageManager::Pacman => {
            let (file, installed) = line.split_once(" is owned by ")?;
            if file != requested {
                return None;
            }
            let mut fields = installed.split_whitespace();
            (fields.next()?, fields.next().map(str::to_owned))
        }
        PackageManager::Apt => {
            let package = output.lines().find_map(|line| {
                let (package, file) = line.split_once(": ")?;
                (file == requested).then_some(package)
            })?;
            let package = package.split(", ").next()?;
            let version = apt_version(package).map(|value| value.trim().to_owned());
            (package, version)
        }
        PackageManager::Dnf => {
            let mut fields = line.split_whitespace();
            (fields.next()?, fields.next().map(str::to_owned))
        }
        PackageManager::Apk => {
            let (file, installed) = line.split_once(" is owned by ")?;
            if file != requested {
                return None;
            }
            let (name_and_version, release) = installed.rsplit_once("-r")?;
            if release.is_empty() || !release.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let i = name_and_version.rfind('-')?;
            (&installed[..i], Some(installed[i + 1..].to_owned()))
        }
    };
    if package.is_empty() {
        return None;
    }
    Some(SystemPackage {
        manager,
        package: package.to_owned(),
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_system_package_database_response() {
        let cases = [
            (
                PackageManager::Pacman,
                "/usr/bin/codex is owned by openai-codex 0.177.4-1",
                "openai-codex",
                "0.177.4-1",
            ),
            (
                PackageManager::Apt,
                "openai-codex:amd64: /usr/bin/codex",
                "openai-codex:amd64",
                "0.177.4-2",
            ),
            (
                PackageManager::Dnf,
                "openai-codex 0.177.4-3.fc43",
                "openai-codex",
                "0.177.4-3.fc43",
            ),
            (
                PackageManager::Apk,
                "/usr/bin/codex is owned by openai-2-codex-0.177.4-r0",
                "openai-2-codex",
                "0.177.4-r0",
            ),
        ];
        for (manager, stdout, package, version) in cases {
            let result = owner_with(
                manager,
                Path::new("/usr/bin/codex"),
                |_| Some(stdout.into()),
                |name| {
                    assert_eq!(name, "openai-codex:amd64");
                    Some("0.177.4-2".into())
                },
            );
            assert_eq!(
                result,
                Some(SystemPackage {
                    manager,
                    package: package.into(),
                    version: Some(version.into()),
                })
            );
        }
    }
}
