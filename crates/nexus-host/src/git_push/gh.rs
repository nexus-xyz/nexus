use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::GH_MARKER;
use crate::files::Paths;

const SHIM: &str = include_str!("gh-wrapper.sh");

/// Installs the wrapper only on a machine with a push grant.
pub fn install(paths: &Paths, home: &Path) -> Result<(), String> {
    if !crate::cloud::CloudFile::load(&paths.cloud()).is_some_and(|file| file.push.is_some()) {
        return Err("This machine has no GitHub push grant".into());
    }
    let bin = home.join(".local/bin");
    let shim = bin.join("gh");
    let installed = shim.symlink_metadata().is_ok_and(|meta| meta.is_file())
        && fs::read_to_string(&shim).is_ok_and(|text| text == SHIM);
    if installed && paths.dir.join("gh-binary").is_file() {
        return enable(paths);
    }
    if !installed && shim.symlink_metadata().is_ok() {
        return Err("There is already a GitHub CLI in ~/.local/bin".into());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let real = std::env::split_paths(&path)
        .map(|dir| dir.join("gh"))
        .find(|file| {
            file.is_absolute()
                && file != &shim
                && file
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
        .ok_or("Could not find the GitHub CLI")?;
    let real = real
        .to_str()
        .filter(|name| !name.contains(['\n', '\r']))
        .ok_or("Invalid GitHub CLI path")?;
    fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
    nexus_client::config::write_private(&paths.dir.join("gh-binary"), format!("{real}\n").as_bytes())
        .map_err(|error| error.to_string())?;
    let file = tempfile::NamedTempFile::new_in(&bin).map_err(|error| error.to_string())?;
    fs::write(file.path(), SHIM).map_err(|error| error.to_string())?;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())?;
    if !installed
        && let Err(error) = file.persist_noclobber(&shim)
        && !fs::read_to_string(&shim).is_ok_and(|text| text == SHIM)
    {
        return Err(error.error.to_string());
    }
    enable(paths)
}

fn enable(paths: &Paths) -> Result<(), String> {
    fs::File::create(paths.dir.join(GH_MARKER)).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn granted_machine_uses_per_call_auth_without_a_hosts_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let paths = Paths::at(home.join(".nexus/host"));
        let real = home.join("real-gh");
        let shim = home.join("gh");
        let host = paths.dir.join("version/nexus-host");
        fs::create_dir_all(host.parent().unwrap()).unwrap();
        fs::write(&paths.cloud(), r#"{"machineId":"cm_1","push":{"grant":"sealed"}}"#).unwrap();
        nexus_workbench::process::write_fake_script(&shim, SHIM);
        nexus_workbench::process::write_fake_script(
            &real,
            r#"#!/bin/sh
if [ "$1 $2" = 'auth token' ]; then
    [ -f "$HOME/.config/gh/hosts.yml" ] || exit 1
    exit 0
fi
printf '%s %s=%s\n' "$1" "$2" "${GH_TOKEN:-}"
"#,
        );
        nexus_workbench::process::write_fake_script(
            &host,
            "#!/bin/sh\n[ \"$1\" = gh-token ] || exit 1\nprintf '%s\\n' \"$TEST_TOKEN\"\n",
        );
        fs::write(paths.dir.join("gh-binary"), format!("{}\n", real.display())).unwrap();

        let run = |args: &[&str]| {
            let output = Command::new(&shim)
                .args(args)
                .env("HOME", home)
                .env("NEXUS_HOST_DIR", &paths.dir)
                .env("TEST_TOKEN", "in-memory-fixture")
                .env_remove("GH_TOKEN")
                .env_remove("GITHUB_TOKEN")
                .env_remove("GH_CONFIG_DIR")
                .output()
                .unwrap();
            assert!(output.status.success(), "{:?}", output.stderr);
            String::from_utf8(output.stdout).unwrap()
        };
        assert_eq!(run(&["pr", "create"]), "pr create=\n");
        enable(&paths).unwrap();
        assert_eq!(run(&["pr", "create"]), "pr create=in-memory-fixture\n");
        assert_eq!(
            run(&["api", "user/repos?affiliation=owner,collaborator,organization_member"]),
            "api user/repos?affiliation=owner,collaborator,organization_member=in-memory-fixture\n"
        );

        let user_config = home.join(".config/gh/hosts.yml");
        assert!(!user_config.exists());
        assert_no_token(home);

        fs::create_dir_all(user_config.parent().unwrap()).unwrap();
        fs::write(&user_config, "existing login").unwrap();
        assert_eq!(run(&["pr", "create"]), "pr create=\n");
        assert_eq!(fs::read_to_string(user_config).unwrap(), "existing login");
    }

    fn assert_no_token(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                assert_no_token(&entry.path());
            } else {
                let bytes = fs::read(entry.path()).unwrap();
                assert!(
                    !bytes
                        .windows(b"in-memory-fixture".len())
                        .any(|bytes| bytes == b"in-memory-fixture")
                );
            }
        }
    }
}
