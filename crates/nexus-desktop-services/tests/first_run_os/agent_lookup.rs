//! Finding Claude Code or Codex for the first session, as the launch (`find_agent`) and the readiness check
//! (`find_in` over `search_path`) do. The two must agree, or the composer offers a send that cannot start.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nexus_agents::Agent;
use nexus_local_agents::{find_agent, find_in, login_shell_path, profile_dir, search_path};

/// An empty agent file at `dir/name`: executable on Unix. Windows goes by its extension.
fn place(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).expect("folder");
    let path = dir.join(name);
    std::fs::write(&path, "").expect("agent file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    }
    path
}

fn env(pairs: &[(&str, &Path)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.display().to_string()))
        .collect()
}

/// The launch's and the readiness check's answer for `agent`, lowercased: Windows finds `claude.EXE` for `claude.exe`.
fn found(agent: Agent, env: &HashMap<String, String>) -> (Option<String>, Option<String>) {
    let lookup = |name: &str| env.get(name).cloned();
    let text = |path: Option<PathBuf>| path.map(|path| path.display().to_string().to_lowercase());
    let launch = find_agent(agent, env, cfg!(windows), Path::new(".")).expect("no NEXUS_<AGENT>_BIN set");
    (text(launch), text(find_in(agent, &search_path(&lookup), &lookup)))
}

/// Claude Code's own installer and npm's Codex on `PATH`: `claude.exe` and npm's `codex.cmd` shim on Windows, plain
/// executables elsewhere. Both lookups find each, and agree.
#[test]
fn claude_and_codex_on_path_are_found_by_the_launch_and_the_readiness_check() {
    let root = tempfile::tempdir().expect("folder");
    let bin = root.path().join("bin");
    let (claude, codex) = if cfg!(windows) {
        ("claude.exe", "codex.cmd")
    } else {
        ("claude", "codex")
    };
    let claude = place(&bin, claude).display().to_string().to_lowercase();
    let codex = place(&bin, codex).display().to_string().to_lowercase();
    let mut env = env(&[("PATH", &bin)]);
    if cfg!(windows) {
        // Windows' own default.
        env.insert("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into());
    }
    assert_eq!(found(Agent::Claude, &env), (Some(claude.clone()), Some(claude)));
    assert_eq!(found(Agent::Codex, &env), (Some(codex.clone()), Some(codex)));

    let empty = root.path().join("empty");
    std::fs::create_dir_all(&empty).expect("folder");
    env.insert("PATH".into(), empty.display().to_string());
    assert_eq!(found(Agent::Claude, &env), (None, None), "not installed");
}

/// Windows takes the extensions `PATHEXT` names and no other: npm's `codex.cmd` is missed when `PATHEXT` leaves
/// `.CMD` out, and a file with no extension is never an agent.
#[cfg(windows)]
#[test]
fn windows_finds_an_agent_only_by_a_pathext_extension() {
    let root = tempfile::tempdir().expect("folder");
    let bin = root.path().join("bin");
    place(&bin, "codex.cmd");
    place(&bin, "claude");
    let mut env = env(&[("PATH", &bin)]);
    env.insert("PATHEXT".into(), ".EXE".into());
    assert_eq!(found(Agent::Codex, &env), (None, None));
    env.remove("PATHEXT");
    assert!(found(Agent::Codex, &env).0.is_some(), "the default PATHEXT has .CMD");
    assert_eq!(found(Agent::Claude, &env), (None, None));
}

/// Unix: Claude Code's installer puts it in `~/.local/bin`, which an app started from the Dock or the desktop menu
/// often lacks on `PATH`. The lookup adds that folder under `HOME`, and the profile folder is `~/.claude`.
#[cfg(unix)]
#[test]
fn claude_in_its_install_folder_is_found_through_home() {
    let home = tempfile::tempdir().expect("home");
    let empty = home.path().join("empty");
    std::fs::create_dir_all(&empty).expect("folder");
    let claude = place(&home.path().join(".local/bin"), "claude");
    let env = env(&[("PATH", &empty), ("HOME", home.path())]);
    let claude = claude.display().to_string().to_lowercase();
    assert_eq!(found(Agent::Claude, &env), (Some(claude.clone()), Some(claude)));
    let lookup = |name: &str| env.get(name).cloned();
    assert_eq!(profile_dir(Agent::Claude, &lookup), Some(home.path().join(".claude")));
}

/// Windows today: no install folder is searched, and the profile folder comes from `HOME`, which Windows does not
/// set (`USERPROFILE` is its home). So Claude Code in `%USERPROFILE%\.local\bin`, where its installer puts it, is found
/// only when that folder is on the app's `PATH`, and `profile_dir` has no answer. This pins today's behaviour: no
/// onboarding rule says where an agent must be found.
#[cfg(windows)]
#[test]
fn windows_searches_path_only_and_reads_home_not_userprofile() {
    let home = tempfile::tempdir().expect("home");
    let empty = home.path().join("empty");
    std::fs::create_dir_all(&empty).expect("folder");
    place(&home.path().join(".local").join("bin"), "claude.exe");
    let env = env(&[("PATH", &empty), ("USERPROFILE", home.path())]);
    assert_eq!(found(Agent::Claude, &env), (None, None));
    let lookup = |name: &str| env.get(name).cloned();
    assert_eq!(profile_dir(Agent::Claude, &lookup), None);
    // Even with HOME set (Git Bash sets it), the install folder is not searched.
    let env = self::env(&[("PATH", &empty), ("HOME", home.path())]);
    assert_eq!(found(Agent::Claude, &env), (None, None));
}

/// The login shell's `PATH`, asked when an agent is not found otherwise, has a 3 s deadline: a slower profile (nvm,
/// oh-my-zsh) gives no `PATH`, and the agent reads as not installed. Linux and macOS.
#[cfg(unix)]
#[test]
fn a_login_shell_slower_than_its_deadline_gives_no_path() {
    let dir = tempfile::tempdir().expect("folder");
    let shell = dir.path().join("slow-shell");
    nexus_workbench::process::write_fake_script(
        &shell,
        "#!/bin/sh\nsleep 6\nprintf '__NEXUS_PATH__/late/bin__NEXUS_PATH__'\n",
    );
    let shell = shell.display().to_string();
    let started = std::time::Instant::now();
    assert_eq!(login_shell_path(&|name| (name == "SHELL").then(|| shell.clone())), None);
    let took = started.elapsed();
    assert!(
        took >= std::time::Duration::from_secs(3) && took < std::time::Duration::from_secs(5),
        "{took:?}"
    );

    let quick = dir.path().join("quick-shell");
    nexus_workbench::process::write_fake_script(&quick, "#!/bin/sh\nprintf '__NEXUS_PATH__/quick/bin__NEXUS_PATH__'\n");
    let quick = quick.display().to_string();
    assert_eq!(
        login_shell_path(&|name| (name == "SHELL").then(|| quick.clone())).as_deref(),
        Some("/quick/bin")
    );
}

/// macOS: the real login shell (`zsh -ilc`), with this machine's profile, answers within the deadline and gives a
/// `PATH` with the system folders. An app started from the Finder gets only `/usr/bin:/bin:/usr/sbin:/sbin`.
#[cfg(target_os = "macos")]
#[test]
fn the_macos_login_shell_answers_within_its_deadline() {
    let lookup = |name: &str| match name {
        "SHELL" => Some("/bin/zsh".to_string()),
        other => std::env::var(other).ok(),
    };
    let started = std::time::Instant::now();
    let path = login_shell_path(&lookup).expect("zsh -ilc gave its PATH within 3 s");
    assert!(path.split(':').any(|dir| dir == "/usr/bin"), "{path}");
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
}

/// Windows has no login shell to ask, even with `SHELL` set (Git Bash sets it).
#[cfg(windows)]
#[test]
fn windows_asks_no_login_shell() {
    assert_eq!(
        login_shell_path(&|name| (name == "SHELL").then(|| "bash".to_string())),
        None
    );
}
