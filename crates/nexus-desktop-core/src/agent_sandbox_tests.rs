use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::*;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    move |name| map.get(name).cloned()
}

#[test]
fn the_switch_is_off_unless_turned_on() {
    for value in [None, Some(""), Some("0"), Some("off"), Some("yes")] {
        assert!(!flag_on(value), "{value:?}");
    }
    for value in ["on", "1", "true", " TRUE "] {
        assert!(flag_on(Some(value)), "{value}");
    }
}

#[test]
fn only_codex_on_macos_is_left_out() {
    use nexus_workbench::event::SessionAgent;
    assert!(left_out(Os::Mac, SessionAgent::Codex));
    assert!(!left_out(Os::Mac, SessionAgent::Claude));
    assert!(!left_out(Os::Linux, SessionAgent::Codex));
    assert!(!left_out(Os::Windows, SessionAgent::Codex));
}

#[test]
fn every_plan_keeps_pages_writable_and_the_cli_read_only() {
    let home = Path::new("/home/a");
    for os in [Os::Mac, Os::Linux, Os::Windows] {
        let plan = plan(os, home, &env(&[]), None, false, None, Some(1000));
        assert_eq!(plan.closed[0], home.join(".nexus"), "{os:?}");
        let nexus = home.join(".nexus");
        assert_eq!(plan.open, [nexus.join("pages")], "{os:?}");
        assert_eq!(plan.read_only, [nexus.join("bin"), nexus.join("lib")], "{os:?}");
    }
}

#[test]
fn linux_closes_the_default_and_configured_runtime_sockets() {
    let home = Path::new("/home/a");
    let default = Path::new("/run/user/1000");
    let custom = Path::new("/tmp/custom-runtime");
    for configured in [None, Some(""), Some("relative"), default.to_str(), custom.to_str()] {
        let vars = |name: &str| {
            if name == "XDG_RUNTIME_DIR" {
                configured.map(str::to_owned)
            } else {
                None
            }
        };
        for keyring in [false, true] {
            let plan = plan(Os::Linux, home, &vars, None, keyring, None, Some(1000));
            let runtimes = [default, custom]
                .into_iter()
                .take(if configured == custom.to_str() { 2 } else { 1 });
            assert_eq!(
                plan.files,
                runtimes.clone().map(|dir| dir.join("bus")).collect::<Vec<_>>(),
                "{configured:?}"
            );
            let mut closed = Vec::new();
            for dir in runtimes {
                closed.push(dir.join("systemd"));
                if keyring {
                    closed.push(dir.join("keyring"));
                }
            }
            closed.push(home.join(".dbus"));
            assert_eq!(plan.runtime_dirs, closed, "{configured:?}, keyring={keyring}");
        }
    }
}

#[test]
fn linux_closes_the_config_folder() {
    let home = Path::new("/home/a");
    let default = plan(Os::Linux, home, &env(&[]), None, false, None, Some(1000));
    assert_eq!(
        default.closed,
        [
            home.join(".nexus"),
            home.join(".config").join("xyz.nexus.desktop"),
            home.join(".nexus-secrets")
        ]
    );

    assert_eq!(default.files, [PathBuf::from("/run/user/1000/bus")]);

    let moved = plan(
        Os::Linux,
        home,
        &env(&[("XDG_CONFIG_HOME", "/cfg")]),
        None,
        false,
        None,
        Some(1000),
    );
    assert!(moved.closed.contains(&PathBuf::from("/cfg/xyz.nexus.desktop")));
    // A relative XDG_CONFIG_HOME is ignored, as the spec says.
    let relative = plan(
        Os::Linux,
        home,
        &env(&[("XDG_CONFIG_HOME", "cfg")]),
        None,
        false,
        None,
        Some(1000),
    );
    assert!(
        relative
            .closed
            .contains(&home.join(".config").join("xyz.nexus.desktop"))
    );
}

#[test]
fn windows_closes_the_sealed_vault_and_macos_only_the_secrets() {
    let home = Path::new("/home/a");
    let sealed = Path::new("/local/nexus-desktop-gpui/sealed");
    let windows = plan(Os::Windows, home, &env(&[]), Some(sealed), false, None, None);
    assert_eq!(windows.closed, [home.join(".nexus"), sealed.to_path_buf()]);
    let mac = plan(Os::Mac, home, &env(&[]), Some(sealed), true, None, None);
    assert_eq!(mac.closed, [home.join(".nexus"), home.join(".nexus-secrets")]);
    assert!(mac.files.is_empty());
}

#[test]
fn only_the_launching_sessions_folder_is_open_in_the_secrets_base() {
    let home = Path::new("/home/a");
    let base = secrets_base(home);
    assert_eq!(base, home.join(".nexus-secrets"));
    let session = base.join("launching");
    let other = base.join("other");
    for os in [Os::Linux, Os::Mac, Os::Windows] {
        let baseline = plan(os, home, &env(&[]), None, false, None, Some(1000));
        let with_session = plan(os, home, &env(&[]), None, false, Some(&session), Some(1000));
        assert!(!with_session.closed.contains(&other), "{os:?}");
        assert!(!with_session.open.contains(&other), "{os:?}");
        if os == Os::Windows {
            // All sandboxed agents share the RESTRICTED SID there: the folder stays open.
            assert!(!with_session.closed.contains(&base));
            assert_eq!(with_session, baseline);
        } else {
            assert!(with_session.closed.contains(&base), "{os:?}");
            assert_eq!(with_session.closed, baseline.closed, "{os:?}");
            assert_eq!(with_session.open, [baseline.open, vec![session.clone()]].concat());
        }
    }
}

#[test]
fn an_open_folder_whose_link_leaves_its_closed_folder_is_dropped() {
    let home = Path::new("/home/a");
    let base = secrets_base(home);
    let session = base.join("launching");
    let plan = plan(Os::Linux, home, &env(&[]), None, false, Some(&session), Some(1000));
    let pages = home.join(".nexus").join("pages");
    let no_links = |_: &Path| None;
    assert_eq!(without_escaping_open(&plan, &no_links), (plan.clone(), Vec::new()));

    // `~/.nexus/pages` is a link to the secrets base, or to another session's folder in it.
    for target in [base.clone(), base.join("other")] {
        let linked = |path: &Path| (path == pages).then(|| target.clone());
        let (safe, dropped) = without_escaping_open(&plan, &linked);
        assert_eq!(dropped, std::slice::from_ref(&pages), "{target:?}");
        assert!(!safe.open.contains(&pages));
        assert!(safe.open.contains(&session));
        assert_eq!(safe.closed, plan.closed);
    }
    // A link inside the closed folder that holds another open folder is dropped too.
    let holder = |path: &Path| (path == pages).then(|| home.join(".nexus"));
    assert_eq!(without_escaping_open(&plan, &holder).1, std::slice::from_ref(&pages));
    // The session folder as a link out of the secrets base is dropped. (`secret_files` refuses a linked one.)
    let moved = |path: &Path| (path == session).then(|| home.join("elsewhere"));
    assert_eq!(without_escaping_open(&plan, &moved).1, std::slice::from_ref(&session));
    let bin = home.join(".nexus/bin");
    let moved = |path: &Path| (path == bin).then(|| home.join("elsewhere"));
    let (safe, dropped) = without_escaping_open(&plan, &moved);
    assert_eq!(dropped, [bin]);
    assert_eq!(safe.read_only, [home.join(".nexus/lib")]);
}

// Seatbelt is the Mac's, and the profile joins Unix paths.
#[cfg(unix)]
#[test]
fn the_seatbelt_profile_denies_then_allows_again() {
    let plan = Plan {
        closed: vec![PathBuf::from("/Users/a/.nexus"), PathBuf::from("/Users/a/we\"ird\\dir")],
        open: vec![PathBuf::from("/Users/a/.nexus/pages")],
        read_only: vec![PathBuf::from("/Users/a/.nexus/bin")],
        files: vec![PathBuf::from("/run/bus")],
        ..Plan::default()
    };
    let held = BTreeSet::from([PathBuf::from("/Users/a")]);
    let profile = seatbelt_profile(&plan, &held);
    assert!(profile.starts_with("(version 1)\n(allow default)\n"));
    let deny = profile
        .find("(deny file-read* file-write* file-link file-clone\n")
        .expect("a deny rule");
    let allow = profile
        .find("(allow file-read* file-write* file-link file-clone\n")
        .expect("an allow rule");
    assert!(deny < allow, "the open folders come last, so they win");
    assert!(profile.contains("(subpath \"/Users/a/.nexus\")"));
    assert!(profile.contains("(deny network-outbound\n  (remote unix-socket (path-literal \"/run/bus\"))"));
    assert!(profile.contains("(remote unix-socket (subpath \"/Users/a/.nexus/run\"))"));
    assert!(profile.contains("(subpath \"/Users/a/we\\\"ird\\\\dir\")"), "{profile}");
    assert!(profile.contains("(literal \"/run/bus\")"));
    assert!(profile.contains("(subpath \"/Users/a/.nexus/pages\")"));
    let read_only = "(allow file-read* file-clone\n  (subpath \"/Users/a/.nexus/bin\"))";
    assert!(profile.find(read_only).is_some_and(|at| deny < at));
    assert!(profile.contains("(deny file-write-unlink\n  (literal \"/Users/a\"))"));
    let clones = "(deny file-clone\n  (literal \"/Users\")\n  (literal \"/Users/a\")\n  (literal \"/run\"))\n";
    assert!(profile.ends_with(clones), "{profile}");
    // Balanced parentheses outside strings: sandbox-exec refuses a profile that is not.
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for ch in profile.chars() {
        match ch {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '(' if !in_string => depth += 1,
            ')' if !in_string => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0);
    }
    assert_eq!(depth, 0);
    assert_eq!(
        seatbelt_profile(&Plan::default(), &BTreeSet::new()),
        "(version 1)\n(allow default)\n"
    );
}

#[cfg(unix)]
#[test]
fn the_folders_and_the_links_to_a_closed_path_are_held() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("a folder");
    let root = temp.path().canonicalize().expect("its real path");
    std::fs::create_dir_all(root.join("real/config")).expect("folders");
    symlink("real", root.join("second")).expect("a link");
    symlink(root.join("second/config"), root.join("first")).expect("a link to a link");
    let plan = Plan {
        files: vec![root.join("first/token")],
        ..Plan::default()
    };
    let held = held_places(&plan);
    for place in ["", "first", "second", "real", "real/config", "real/config/token"] {
        let place = if place.is_empty() {
            root.clone()
        } else {
            root.join(place)
        };
        assert!(held.contains(&place), "{} is not in {held:?}", place.display());
    }
    assert!(held.iter().all(|place| place.parent().is_some()), "{held:?}");
}

#[test]
fn bwrap_hides_closed_paths_and_binds_the_open_folders_back() {
    let plan = Plan {
        closed: vec![
            PathBuf::from("/home/a/.nexus"),
            PathBuf::from("/home/a/.config/xyz.nexus.desktop"),
        ],
        open: vec![PathBuf::from("/home/a/.nexus/pages")],
        read_only: vec![PathBuf::from("/home/a/.nexus/bin")],
        files: ["/home/a/.nexus/pages/runtime/bus"].map(PathBuf::from).to_vec(),
        runtime_dirs: ["/home/a/.nexus/pages/runtime/systemd"].map(PathBuf::from).to_vec(),
    };
    let folders = [
        "--dev-bind",
        "/home",
        "/home",
        "--dev-bind",
        "/home/a",
        "/home/a",
        "--dev-bind",
        "/home/a/.config",
        "/home/a/.config",
        "--tmpfs",
        "/home/a/.nexus",
        "--tmpfs",
        "/home/a/.config/xyz.nexus.desktop",
        "--bind",
        "/home/a/.nexus/pages",
        "/home/a/.nexus/pages",
        "--ro-bind",
        "/home/a/.nexus/bin",
        "/home/a/.nexus/bin",
        "--tmpfs",
        "/home/a/.nexus/pages/runtime/systemd",
        "--ro-bind",
        "/dev/null",
        "/home/a/.nexus/pages/runtime/bus",
    ];
    let isolation = [
        "--dev-bind",
        "/",
        "/",
        "--unshare-ipc",
        "--unshare-pid",
        "--proc",
        "/proc",
        "--die-with-parent",
    ];
    assert_eq!(bwrap_args(&plan), [&isolation[..], &folders[..]].concat());
}

#[test]
fn icacls_replaces_an_older_modify_grant_for_read_only_folders() {
    let dir = Path::new("dir");
    assert_eq!(
        icacls_args(dir, WindowsAccess::ReadExecute),
        ["dir", "/grant:r", "*S-1-5-12:(OI)(CI)(RX)"]
    );
}

#[test]
fn a_closed_file_gets_an_entry_of_its_own() {
    use WindowsAccess::*;
    assert_eq!(
        icacls_args(Path::new("token"), ClosedFile),
        ["token", "/deny", "*S-1-5-12:(F)"]
    );
    // Windows writes the same rights as a number or as names.
    for held in ["0xc0042", "DCDTWDWO"] {
        let folder = format!("D:AI(D;;{held};;;RC)(A;;FA;;;OW)(A;OICIID;FA;;;BA)");
        assert!(icacls_has_entry(&folder, HeldFolder) && icacls_has_entry(&folder, OwnerHere));
        assert!(!icacls_has_entry(&folder, Closed) && !icacls_has_entry(&folder, Owner));
    }
    // An entry that a file has from its folder is not its own.
    assert!(!icacls_has_entry("D:AI(D;ID;FA;;;RC)", ClosedFile));
}

#[test]
fn an_entry_already_there_is_not_added_again() {
    use WindowsAccess::*;
    let closed = "D:AI(D;OICI;FA;;;RC)(A;OICI;FA;;;OW)";
    assert!(icacls_has_entry(closed, Closed));
    assert!(icacls_has_entry(closed, Owner));
    assert!(!icacls_has_entry(closed, Open));
    let open = "D:AI(A;OICI;0x1301bf;;;RC)(D;OICIID;FA;;;RC)";
    assert!(icacls_has_entry(open, Open));
    assert!(
        !icacls_has_entry(open, Closed),
        "an inherited deny is not this folder's own"
    );
    assert!(!icacls_has_entry(open, ReadExecute));
    for read_only in [
        "D:AI(D;OICI;0xd0156;;;S-1-5-12)(A;OICI;FRFX;;;S-1-5-12)",
        "D:AI(D;OICI;DCLCRPDTCRSDWDWO;;;RC)(A;OICI;0x1200a9;;;RC)",
    ] {
        assert!(icacls_has_entry(read_only, ReadExecute));
        assert_eq!(icacls_entry_count(read_only, DenyChanges), 1);
    }
    let other_account = "D:AI(D;OICI;FA;;;BU)(A;OICI;0x1200a9;;;BU)(A;OICI;FA;;;BA)";
    assert!(!icacls_has_entry(other_account, Closed));
    assert!(!icacls_has_entry(other_account, ReadExecute));
    assert!(!icacls_has_entry(other_account, Owner));
}

#[test]
fn claude_gets_read_denies_merged_into_its_settings() {
    let home = Path::new("/home/a");
    let plan = Plan {
        closed: vec![home.join(".nexus"), PathBuf::from("/opt/sealed")],
        open: vec![home.join(".nexus/pages"), PathBuf::from("/opt/sealed/open")],
        ..Plan::default()
    };
    let mut args = vec!["-p".to_string()];
    with_claude_denies(&mut args, &plan, home, &[]);
    assert_eq!(args[1], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&args[2]).expect("JSON");
    assert_eq!(
        settings["permissions"]["deny"],
        serde_json::json!(["Read(~/.nexus/**)", "Read(//opt/sealed/**)"])
    );

    let mut fast = vec![
        "--settings".to_string(),
        r#"{"fastMode":true,"permissions":{"deny":["Bash(rm:*)"]}}"#.to_string(),
    ];
    with_claude_denies(&mut fast, &plan, home, &[]);
    assert_eq!(fast.len(), 2, "one --settings, not two");
    let settings: serde_json::Value = serde_json::from_str(&fast[1]).expect("JSON");
    assert_eq!(settings["fastMode"], true);
    assert_eq!(
        settings["permissions"]["deny"],
        serde_json::json!(["Bash(rm:*)", "Read(~/.nexus/**)", "Read(//opt/sealed/**)"])
    );
    // Again: nothing doubles.
    with_claude_denies(&mut fast, &plan, home, &[]);
    let again: serde_json::Value = serde_json::from_str(&fast[1]).expect("JSON");
    assert_eq!(again, settings);
}

/// Claude Code's own sandbox gets the same folders: closed ones (and files) in `denyRead`, open ones in `allowRead`.
#[test]
fn claude_code_s_own_sandbox_gets_the_closed_folders() {
    let home = Path::new("/home/a");
    let plan = Plan {
        closed: vec![home.join(".nexus"), PathBuf::from("/opt/sealed")],
        open: vec![home.join(".nexus").join("pages")],
        read_only: vec![home.join(".nexus/bin"), home.join(".nexus/lib")],
        files: vec![PathBuf::from("/run/user/1/bus")],
        ..Plan::default()
    };
    let mut args = vec![
        "--settings".to_string(),
        r#"{"sandbox":{"filesystem":{"denyRead":["~/.aws"],"denyWrite":["~/other"]}}}"#.to_string(),
    ];
    with_claude_denies(&mut args, &plan, home, &[]);
    let settings: serde_json::Value = serde_json::from_str(&args[1]).expect("JSON");
    assert_eq!(
        settings["sandbox"]["filesystem"]["denyRead"],
        serde_json::json!(["~/.aws", "~/.nexus", "/opt/sealed", "/run/user/1/bus"])
    );
    assert_eq!(
        settings["sandbox"]["filesystem"]["allowRead"],
        serde_json::json!(["~/.nexus/pages", "~/.nexus/bin", "~/.nexus/lib"])
    );
    assert_eq!(
        settings["sandbox"]["filesystem"]["denyWrite"],
        serde_json::json!(["~/other", "~/.nexus/bin", "~/.nexus/lib", "/opt/sealed"])
    );
    assert_eq!(
        settings["permissions"]["deny"],
        serde_json::json!([
            "Read(~/.nexus/**)",
            "Read(//opt/sealed/**)",
            "Edit(~/.nexus/bin/**)",
            "Edit(~/.nexus/lib/**)",
            "Edit(//opt/sealed/**)"
        ])
    );
    assert!(settings["sandbox"].get("allowUnsandboxedCommands").is_none());
    assert!(settings["sandbox"].get("enabled").is_none(), "never turned on by Nexus");
}

#[test]
fn claude_closes_the_secrets_base_only_in_its_shell_sandbox() {
    let home = Path::new("/home/a");
    let session = secrets_base(home).join("launching");
    for os in [Os::Linux, Os::Windows] {
        let plan = plan(os, home, &env(&[]), None, false, Some(&session), Some(1000));
        let mut args = Vec::new();
        with_claude_denies(&mut args, &plan, home, &[]);
        let settings: serde_json::Value = serde_json::from_str(&args[1]).expect("JSON");
        let deny = settings["permissions"]["deny"].as_array().expect("deny rules");
        assert!(deny.contains(&serde_json::json!("Read(~/.nexus/**)")), "{os:?}");
        assert!(
            deny.iter()
                .all(|rule| !rule.as_str().unwrap_or("").contains(".nexus-secrets")),
            "{os:?}: a Read deny would also block the agent's own secret in Bash"
        );
        if os == Os::Windows {
            continue;
        }
        let deny_read = settings["sandbox"]["filesystem"]["denyRead"]
            .as_array()
            .expect("denyRead");
        assert!(deny_read.contains(&serde_json::json!("~/.nexus-secrets")), "{os:?}");
        let allow_read = settings["sandbox"]["filesystem"]["allowRead"]
            .as_array()
            .expect("allowRead");
        assert!(
            allow_read.contains(&serde_json::json!("~/.nexus-secrets/launching")),
            "{os:?}"
        );
    }
}

#[test]
fn windows_command_lines_split_back_into_the_same_arguments() {
    let args: Vec<String> = [
        r"C:\Program Files\nodejs\claude.cmd",
        "plain",
        "",
        "two words",
        r#"{"a":"b c"}"#,
        r"ends\",
        r"C:\dir with space\",
        r#"quote\"inside"#,
        "line\nbreak",
    ]
    .map(String::from)
    .to_vec();
    let line = windows_command_line(&args);
    assert_eq!(split_like_the_c_runtime(&line), args, "{line}");
    assert_eq!(windows_command_line(&["a".into(), "b".into()]), "a b");
}

/// The C runtime's rules for splitting a command line (arguments after the first; the first is split the same way
/// whenever it has no quote in it, which holds here).
fn split_like_the_c_runtime(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.peek().is_some_and(|ch| *ch == ' ' || *ch == '\t') {
            chars.next();
        }
        if chars.peek().is_none() {
            return args;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while let Some(&ch) = chars.peek() {
            if !quoted && (ch == ' ' || ch == '\t') {
                break;
            }
            chars.next();
            match ch {
                '\\' => {
                    let mut count = 1;
                    while chars.peek() == Some(&'\\') {
                        chars.next();
                        count += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        arg.extend(std::iter::repeat_n('\\', count / 2));
                        if count % 2 == 1 {
                            chars.next();
                            arg.push('"');
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', count));
                    }
                }
                '"' => {
                    if quoted && chars.peek() == Some(&'"') {
                        chars.next();
                        arg.push('"');
                    } else {
                        quoted = !quoted;
                    }
                }
                _ => arg.push(ch),
            }
        }
        args.push(arg);
    }
}
