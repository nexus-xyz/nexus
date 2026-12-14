use super::*;
use crate::install_method::SystemPackage;

fn installation(method: InstallMethod) -> Installation {
    Installation {
        method,
        launcher: PathBuf::from("/home/x/bin/agent"),
        binary: PathBuf::from("/home/x/bin/agent"),
    }
}

#[test]
fn runs_only_writable_matching_installations_and_never_runs_sudo() {
    use InstallMethod as Method;
    let methods = [
        (Method::Homebrew(BrewKind::Formula), &[][..]),
        (Method::Homebrew(BrewKind::Cask), &[][..]),
        (Method::Nix, &[][..]),
        (Method::Volta, &[][..]),
        (Method::Bun, &[][..]),
        (Method::Pnpm, &[][..]),
        (
            Method::Npm {
                prefix: PathBuf::from("/home/x/.npm-global"),
            },
            &[Agent::Claude, Agent::Codex][..],
        ),
        (Method::Cargo, &[][..]),
        (Method::Mise, &[][..]),
        (Method::WinGet, &[][..]),
        (Method::ClaudeInstaller, &[Agent::Claude][..]),
        (
            Method::CodexInstaller {
                root: PathBuf::from("/home/x/.codex/packages/standalone"),
            },
            if cfg!(unix) { &[Agent::Codex][..] } else { &[][..] },
        ),
        (Method::GrokInstaller, &[Agent::Grok][..]),
        (Method::AntigravityInstaller, &[Agent::Antigravity][..]),
        (Method::Unknown, &[][..]),
    ];
    let system_methods = [
        PackageManager::Pacman,
        PackageManager::Apt,
        PackageManager::Dnf,
        PackageManager::Apk,
    ]
    .map(|manager| {
        (
            Method::SystemPackage(SystemPackage {
                manager,
                package: "test-agent".into(),
                version: Some("1.0".into()),
            }),
            &[][..],
        )
    });
    for (method, runnable) in methods.into_iter().chain(system_methods) {
        for agent in Agent::ALL
            .into_iter()
            .chain([Agent::Grok])
            .collect::<std::collections::HashSet<_>>()
        {
            let readonly = plan(agent, &installation(method.clone()), None, false);
            assert!(matches!(readonly, UpdatePlan::Show { .. }));
            let writable = plan(agent, &installation(method.clone()), None, true);
            assert_eq!(
                matches!(writable, UpdatePlan::Run(_)),
                runnable.contains(&agent),
                "{agent:?} {method:?}"
            );
            if let UpdatePlan::Run(command) = writable {
                assert!(!format!("{command:?}").contains("sudo"));
                if !matches!(method, Method::Npm { .. }) {
                    assert!(!matches!(command.action, Action::Npm(_)));
                }
            }
        }
    }
}

#[test]
fn shows_the_arch_package_hint_and_exact_terminal_commands() {
    let method = InstallMethod::SystemPackage(SystemPackage {
        manager: PackageManager::Pacman,
        package: "openai-codex".into(),
        version: Some("0.177.4-1".into()),
    });
    assert_eq!(
        plan(Agent::Codex, &installation(method), Some("0.177.4"), true),
        UpdatePlan::Show {
            text: "Codex 0.177.4 comes from the Arch package openai-codex. Update it in your terminal.".into(),
            command: Some("sudo pacman -Syu".into()),
        }
    );
    for (agent, command) in [
        (Agent::Claude, "brew upgrade claude-code"),
        (Agent::Codex, "brew upgrade --cask codex"),
    ] {
        assert!(matches!(
            plan(agent, &installation(InstallMethod::Homebrew(BrewKind::Cask)), None, true),
            UpdatePlan::Show { command: Some(actual), .. } if actual == command
        ));
    }
    assert_eq!(
        plan(Agent::Codex, &installation(InstallMethod::Unknown), None, true),
        UpdatePlan::Show {
            text: "Update Codex the same way you installed it.".into(),
            command: None,
        }
    );
}

#[test]
fn prefers_the_npm_error_to_the_log_location() {
    assert_eq!(
        error_detail(
            "npm error code EACCES\nnpm error You do not have permission\nnpm error A complete log of this run can be found in: /home/x/npm.log"
        ),
        Some("npm error code EACCES")
    );
    assert_eq!(
        error_detail(
            "npm ERR! code E404\nnpm ERR! registry returned 404\nnpm ERR! A complete log of this run can be found in:\nnpm ERR!     /home/x/npm.log"
        ),
        Some("npm ERR! code E404")
    );
    assert_eq!(
        error_detail("npm error A complete log of this run can be found in: /home/x/npm.log"),
        None
    );
}

#[test]
fn shows_selectable_commands_for_known_managed_packages() {
    for (agent, method, command) in [
        (
            Agent::Claude,
            InstallMethod::Volta,
            "volta install @anthropic-ai/claude-code@latest",
        ),
        (Agent::Codex, InstallMethod::Bun, "bun add -g @openai/codex@latest"),
        (Agent::Codex, InstallMethod::Pnpm, "pnpm add -g @openai/codex@latest"),
        (
            Agent::Codex,
            InstallMethod::WinGet,
            "winget upgrade --id OpenAI.Codex --exact",
        ),
        (
            Agent::Codex,
            InstallMethod::Homebrew(BrewKind::Formula),
            "brew upgrade codex",
        ),
    ] {
        assert_eq!(
            plan(agent, &installation(method), None, true),
            UpdatePlan::Show {
                text: format!("Update {} in your terminal.", agent.entry().identity.name),
                command: Some(command.into()),
            }
        );
    }
}

#[cfg(unix)]
fn fake_executable(path: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().expect("the executable parent")).expect("the fake bin folder");
    std::fs::write(path, script).expect("the fake executable contents");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("the fake is executable");
}

#[cfg(unix)]
#[tokio::test]
async fn update_runs_the_detected_binary_and_says_why_it_failed() {
    let temp = tempfile::tempdir().expect("a fake install folder");
    let first = temp.path().join("path-first");
    let detected = temp.path().join(".grok/bin/grok");
    fake_executable(&first.join("grok"), "#!/bin/sh\necho 'ran the PATH copy' >&2\nexit 1");
    fake_executable(
        &detected,
        "#!/bin/sh\n[ \"$1\" = update ] || exit 2\necho 'The detected copy could not update.' >&2\nexit 1",
    );
    let install = Installation::detect(&detected, Some(temp.path()), None);
    let UpdatePlan::Run(command) = plan_for_installation(Agent::Grok, &install, None) else {
        panic!("the detected Grok should have an Update command");
    };
    assert_eq!(
        command.execute_with_path(&[first]).await,
        Err("The detected copy could not update.".into())
    );
}

#[cfg(unix)]
#[tokio::test]
async fn npm_runs_against_the_detected_prefix() {
    let temp = tempfile::tempdir().expect("a fake install folder");
    let prefix = temp.path().join("npm with spaces");
    let modules = prefix.join("lib/node_modules/@openai/codex");
    let binary = modules.join("codex");
    fake_executable(&binary, "#!/bin/sh\nexit 9");
    let launcher = prefix.join("bin/codex");
    std::fs::create_dir_all(launcher.parent().expect("the launcher parent")).expect("the npm bin folder");
    std::os::unix::fs::symlink(&binary, &launcher).expect("the launcher points into node_modules");
    let npm_dir = temp.path().join("npm-bin");
    fake_executable(
        &npm_dir.join("npm"),
        "#!/bin/sh\n[ \"$1 $2 $3 $5\" = 'i -g --prefix @openai/codex@latest' ] || exit 2\nprintf '%s' \"$4\" >&2\nexit 1",
    );
    let install = Installation::detect(&launcher, Some(temp.path()), None);
    let UpdatePlan::Run(command) = plan_for_installation(Agent::Codex, &install, None) else {
        panic!("the detected npm install should have an Update command");
    };
    assert_eq!(
        command.execute_with_path(&[npm_dir]).await,
        Err(prefix
            .canonicalize()
            .expect("the npm prefix")
            .to_string_lossy()
            .into_owned())
    );
}

#[cfg(unix)]
#[tokio::test]
async fn codex_installer_uses_the_detected_launcher_folder_and_codex_home() {
    let temp = tempfile::tempdir().expect("a fake install folder");
    let bin_dir = temp.path().join("bin");
    let codex_home = temp.path().join("codex home");
    let binary = codex_home.join("packages/standalone/releases/1/codex");
    let launcher = bin_dir.join("codex");
    fake_executable(&binary, "#!/bin/sh\nexit 9");
    std::fs::create_dir_all(&bin_dir).expect("the launcher folder");
    std::os::unix::fs::symlink(binary, &launcher).expect("the launcher points to the standalone release");
    fake_executable(
        &bin_dir.join("curl"),
        "#!/bin/sh\necho 'ran the launcher folder copy' >&2\nexit 1",
    );
    let tools = temp.path().join("tools");
    fake_executable(
        &tools.join("curl"),
        r#"#!/bin/sh
printf '%s\n' 'printf "%s|%s" "$CODEX_INSTALL_DIR" "$CODEX_HOME" >&2' 'exit 1'
"#,
    );
    std::os::unix::fs::symlink("/bin/sh", tools.join("sh")).expect("the interpreter for the fake installer");
    let install = Installation::detect(&launcher, Some(temp.path()), Some(&codex_home));
    let UpdatePlan::Run(command) = plan_for_installation(Agent::Codex, &install, None) else {
        panic!("the standalone Codex should have an Update command");
    };
    let codex_home = codex_home.canonicalize().expect("the Codex home");
    assert_eq!(
        command.execute(vec![tools]).await,
        Err(format!("{}|{}", bin_dir.display(), codex_home.display()))
    );
}
