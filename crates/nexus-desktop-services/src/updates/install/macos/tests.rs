// Moved from the app, which allows `std::process::Command::new`. `nexus_workbench::process::command` would hide a
// console window on Windows: a change of its own, not part of the move.
#![allow(clippy::disallowed_methods)]
use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn app(root: &Path, name: &str, version: &str, marker: &str) -> PathBuf {
    let app = root.join(name);
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::create_dir_all(contents.join("Resources")).unwrap();
    fs::copy("/usr/bin/true", contents.join("MacOS").join(BIN)).unwrap();
    fs::write(contents.join("Resources/marker"), marker).unwrap();
    // CEF's framework uses symlinks: ditto must keep them, not copy their targets into ordinary files.
    symlink("marker", contents.join("Resources/current")).unwrap();
    fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>xyz.nexus.desktop-gpui</string>
<key>CFBundleExecutable</key><string>{BIN}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>"#
        ),
    )
    .unwrap();
    run(
        Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&app),
        "sign the fixture",
    )
    .unwrap();
    app
}

fn image(root: &Path, source: &Path) -> Vec<u8> {
    let image = root.join("release.dmg");
    run(
        Command::new("/usr/bin/hdiutil")
            .args(["create", "-quiet", "-fs", "HFS+", "-format", "UDZO", "-srcfolder"])
            .arg(source)
            .arg(&image),
        "create the fixture disk image",
    )
    .unwrap();
    fs::read(image).unwrap()
}

fn marker(app: &Path) -> String {
    fs::read_to_string(app.join("Contents/Resources/marker")).unwrap()
}

#[test]
fn a_disk_image_replaces_a_renamed_bundle_and_relaunches_from_its_installed_path() {
    let root = tempfile::tempdir().unwrap();
    let current = app(root.path(), "My Nexus GPUI.app", "0.1.2", "old");
    let source = root.path().join("source");
    let new = app(&source, APPS[0], "9.9.9", "new");
    let exe = current.join("Contents/MacOS").join(BIN);
    assert!(super::super::packaged(&exe));
    let bytes = image(root.path(), &source);
    let relaunch = install(&exe, &bytes, "9.9.9", false).unwrap();
    assert_eq!(
        relaunch,
        Relaunch {
            program: exe,
            args: Vec::new(),
            restarted: true
        }
    );
    assert_eq!(marker(&current), "new");
    assert_eq!(
        fs::read_link(current.join("Contents/Resources/current")).unwrap(),
        Path::new("marker")
    );
    assert_eq!(
        fs::metadata(&current).unwrap().permissions().mode() & 0o777,
        fs::metadata(new).unwrap().permissions().mode() & 0o777
    );
    validate(&current, "9.9.9").unwrap();
    relaunch.start().unwrap();
}

#[test]
fn an_update_names_its_bundle_nexus_and_older_images_name_it_nexus_gpui() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(app_in(root.path()), None);
    let legacy = root.path().join("Nexus GPUI.app");
    fs::create_dir(&legacy).unwrap();
    assert_eq!(app_in(root.path()), Some(legacy));
    let current = root.path().join("Nexus.app");
    fs::create_dir(&current).unwrap();
    assert_eq!(app_in(root.path()), Some(current.clone()));
    // A link is never the bundle, so an image cannot point the update elsewhere.
    fs::remove_dir(&current).unwrap();
    symlink("/Applications", &current).unwrap();
    assert_eq!(app_in(root.path()), Some(root.path().join("Nexus GPUI.app")));
}

#[test]
fn invalid_images_and_wrong_versions_leave_the_current_app_unchanged() {
    let root = tempfile::tempdir().unwrap();
    let current = app(root.path(), APPS[0], "0.1.2", "old");
    let exe = current.join("Contents/MacOS").join(BIN);
    assert!(install(&exe, b"broken disk image", "9.9.9", false).is_err());
    assert_eq!(marker(&current), "old");
    let source = root.path().join("source");
    app(&source, APPS[0], "9.9.8", "new");
    let bytes = image(root.path(), &source);
    assert!(
        install(&exe, &bytes, "9.9.9", false)
            .unwrap_err()
            .contains("CFBundleShortVersionString")
    );
    assert_eq!(marker(&current), "old");
    validate(&current, "0.1.2").unwrap();
}

/// Changes a key of the app's Info.plist, and signs the app again.
fn change(app: &Path, command: &str) {
    run(
        Command::new("/usr/libexec/PlistBuddy")
            .args(["-c", command])
            .arg(app.join("Contents/Info.plist")),
        "change the fixture",
    )
    .unwrap();
    run(
        Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(app),
        "sign the fixture again",
    )
    .unwrap();
}

/// The app itself says which macOS it needs, whatever the feed said. One that this Mac cannot open, or that does not
/// say, leaves the current app as it is.
#[test]
fn an_app_that_this_mac_cannot_open_leaves_the_current_app_unchanged() {
    for (command, reason) in [
        (
            "Set :LSMinimumSystemVersion 99.0",
            "The update needs macOS 99.0, and this Mac has ",
        ),
        (
            "Set :LSMinimumSystemVersion soon",
            "The update needs macOS soon, and this Mac has ",
        ),
        (
            "Delete :LSMinimumSystemVersion",
            "Couldn't read which macOS the updated app needs",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let current = app(root.path(), APPS[0], "0.1.2", "old");
        let source = root.path().join("source");
        change(&app(&source, APPS[0], "9.9.9", "new"), command);
        let exe = current.join("Contents/MacOS").join(BIN);
        let error = install(&exe, &image(root.path(), &source), "9.9.9", false).unwrap_err();
        assert!(error.starts_with(reason), "{error}");
        assert_eq!(marker(&current), "old");
        validate(&current, "0.1.2").unwrap();
    }
    let root = tempfile::tempdir().unwrap();
    let new = app(root.path(), APPS[0], "9.9.9", "new");
    opens_on(&new, Some("11.0")).unwrap();
    assert!(opens_on(&new, Some("10.15.7")).is_err());
    assert!(opens_on(&new, None).is_err());
}

#[test]
fn invalid_signatures_and_other_apps_are_refused_before_replacement() {
    let root = tempfile::tempdir().unwrap();
    let new = app(root.path(), APPS[0], "9.9.9", "new");
    validate(&new, "9.9.9").unwrap();
    fs::write(new.join("Contents/Resources/marker"), "tampered").unwrap();
    assert!(validate(&new, "9.9.9").unwrap_err().contains("verify the updated app"));
    run(
        Command::new("/usr/libexec/PlistBuddy")
            .args(["-c", "Set :CFBundleIdentifier xyz.other.app"])
            .arg(new.join("Contents/Info.plist")),
        "change the identity",
    )
    .unwrap();
    assert!(validate(&new, "9.9.9").unwrap_err().contains("CFBundleIdentifier"));
}

/// An app as packaging/package.sh lays it out for CEF: its framework (whose resource holds `cef`), the framework's list
/// in `Contents/Resources`, the framework signed, then the app. Without `framework`, the framework is removed after
/// signing: a thin update's app.
fn app_with_cef(root: &Path, version: &str, cef: &str, framework: bool) -> PathBuf {
    let app = root.join(APPS[0]);
    let contents = app.join("Contents");
    let fw = app.join(FRAMEWORK);
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::create_dir_all(contents.join("Resources")).unwrap();
    fs::create_dir_all(fw.join("Resources")).unwrap();
    fs::copy("/usr/bin/true", contents.join("MacOS").join(BIN)).unwrap();
    fs::copy("/usr/bin/true", fw.join("Chromium Embedded Framework")).unwrap();
    fs::write(fw.join("Resources/cef.pak"), cef).unwrap();
    fs::write(
        fw.join("Resources/Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.cef.framework</string>
<key>CFBundleExecutable</key><string>Chromium Embedded Framework</string>
<key>CFBundlePackageType</key><string>FMWK</string>
</dict></plist>"#,
    )
    .unwrap();
    let paths = [
        "Chromium Embedded Framework",
        "Resources/Info.plist",
        "Resources/cef.pak",
    ];
    let list = nexus_desktop_updates::cef::list(&fw, "156.0.15", &paths).unwrap();
    fs::write(app.join(CEF_LIST).join(nexus_desktop_updates::cef::FILE), list).unwrap();
    fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>xyz.nexus.desktop-gpui</string>
<key>CFBundleExecutable</key><string>{BIN}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>"#
        ),
    )
    .unwrap();
    for path in [&fw, &app] {
        run(
            Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(path),
            "sign the fixture",
        )
        .unwrap();
    }
    if !framework {
        fs::remove_dir_all(&fw).unwrap();
    }
    app
}

#[test]
fn a_thin_image_gets_this_apps_framework_and_passes_the_signature_check() {
    let root = tempfile::tempdir().unwrap();
    let current = app_with_cef(root.path(), "0.1.2", "cef", true);
    let exe = current.join("Contents/MacOS").join(BIN);
    assert!(super::super::installed_cef(&exe).is_some_and(|id| id.starts_with("156.0.15+")));
    let source = root.path().join("source");
    app_with_cef(&source, "9.9.9", "cef", false);
    install(&exe, &image(root.path(), &source), "9.9.9", true).unwrap();
    assert_eq!(
        fs::read_to_string(current.join(FRAMEWORK).join("Resources/cef.pak")).unwrap(),
        "cef"
    );
    validate(&current, "9.9.9").unwrap();
}

/// A thin image for another CEF, or over a framework changed on disk, fails before the swap: this app stays.
#[test]
fn a_thin_image_that_does_not_fit_leaves_the_current_app_unchanged() {
    let root = tempfile::tempdir().unwrap();
    let current = app_with_cef(root.path(), "0.1.2", "cef", true);
    let exe = current.join("Contents/MacOS").join(BIN);
    let other = root.path().join("other");
    app_with_cef(&other, "9.9.9", "another cef", false);
    let error = install(&exe, &image(root.path(), &other), "9.9.9", true).unwrap_err();
    assert!(error.starts_with("The update needs CEF "), "{error}");
    validate(&current, "0.1.2").unwrap();
    // The list still names the same CEF, but a framework file changed after signing: codesign refuses the graft.
    fs::write(current.join(FRAMEWORK).join("Resources/cef.pak"), "changed").unwrap();
    let source = root.path().join("source");
    app_with_cef(&source, "9.9.9", "cef", false);
    // `image` writes `release.dmg` in the folder it gets, so the second image needs another folder.
    let second = root.path().join("second");
    fs::create_dir_all(&second).unwrap();
    let error = install(&exe, &image(&second, &source), "9.9.9", true).unwrap_err();
    assert!(error.contains("verify the updated app"), "{error}");
    let version = run(
        Command::new("/usr/libexec/PlistBuddy")
            .args(["-c", "Print :CFBundleShortVersionString"])
            .arg(current.join("Contents/Info.plist")),
        "read the version",
    )
    .unwrap();
    assert_eq!(version, "0.1.2");
}

#[test]
fn a_failed_move_restores_the_previous_bundle() {
    let root = tempfile::tempdir().unwrap();
    let current = app(root.path(), APPS[0], "0.1.2", "old");
    let missing = root.path().join("missing.app");
    let backup = root.path().join("previous.app");
    assert!(move_bundle(&missing, &current, &backup).is_err());
    assert_eq!(marker(&current), "old");
    assert!(!backup.exists());
}

#[test]
fn privileged_moves_quote_paths_and_restore_the_old_app_on_failure() {
    let root = tempfile::Builder::new()
        .prefix("nexus ' $() `test` ")
        .tempdir()
        .unwrap();
    let current = app(root.path(), "Nexus ' \" GPUI.app", "0.1.2", "old");
    let backup = root.path().join("backup.app");
    let staged = root.path().join("missing.app");
    let command = privileged(&staged, &current, &backup);
    assert!(
        !Command::new("/bin/sh")
            .args(["-c", &command])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(marker(&current), "old");
    assert!(!backup.exists());
    app(root.path(), "missing.app", "9.9.9", "new");
    // Parse the actual AppleScript string literal without requesting administrator access in the test.
    let script = format!("do shell script {}", applescript(&command));
    run(
        Command::new("/usr/bin/osascript").args(["-e", &script]),
        "run the quoted install",
    )
    .unwrap();
    assert_eq!(marker(&current), "new");
    assert_eq!(marker(&backup), "old");
}

#[test]
fn a_relaunch_sets_the_restart_handoff_environment() {
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("launch");
    let report = root.path().join("report");
    fs::write(&script, "#!/bin/sh\nprintf '%s' \"$NEXUS_RESTARTED\" > \"$1\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    Relaunch {
        program: script,
        args: vec![report.to_str().unwrap().into()],
        restarted: true,
    }
    .start()
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !fs::read_to_string(&report).is_ok_and(|value| value == "1") {
        assert!(
            std::time::Instant::now() < deadline,
            "the relaunched copy did not get NEXUS_RESTARTED"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn development_binaries_and_helper_bundles_cannot_be_update_targets() {
    assert!(bundle(Path::new("/tmp/target/release/nexus-desktop-gpui")).is_none());
    assert!(
        bundle(Path::new(
            "/Applications/Nexus.app/Contents/Frameworks/helper.app/Contents/MacOS/helper"
        ))
        .is_none()
    );
    assert_eq!(
        bundle(Path::new("/Applications/Renamed.app/Contents/MacOS/nexus-desktop-gpui")),
        Some(Path::new("/Applications/Renamed.app"))
    );
}
