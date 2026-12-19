use serde_json::json;

use super::*;

/// `path` from `/` as an absolute path on this system: Windows needs a drive.
fn abs(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{path}")
    } else {
        path.into()
    }
}

#[test]
fn a_file_tool_names_its_absolute_path() {
    let (file, notebook, folder) = (abs("/w/b/src/a.rs"), abs("/w/b/n.ipynb"), abs("/w/b"));
    assert_eq!(touched_paths(&json!({"file_path": file})), [file.as_str()]);
    assert_eq!(touched_paths(&json!({"notebook_path": notebook})), [notebook.as_str()]);
    assert_eq!(
        touched_paths(&json!({"pattern": "x", "path": folder})),
        [folder.as_str()]
    );
    // A relative path has no folder to read it from.
    assert!(touched_paths(&json!({"file_path": "src/a.rs"})).is_empty());
    assert!(touched_paths(&json!({"file_path": 3})).is_empty());
}

#[test]
fn a_command_names_each_absolute_path_in_it() {
    let (folder, file, other) = (abs("/w/b"), abs("/w/b/src/a.rs"), abs("/w/b/e.rs"));
    let input = json!({"command": format!("cd {folder} && sed -n '1,80p' '{file}' | rg x \"src\" {other}:12,")});
    assert_eq!(touched_paths(&input), [folder, file, other]);
    for command in ["ls src", "cat /w/../etc/passwd", "echo /"] {
        assert!(touched_paths(&json!({ "command": command })).is_empty(), "{command}");
    }
    // `//host/share` is a full path on Windows, a network share; on Unix it is not one path.
    assert_eq!(
        touched_paths(&json!({"command": "rg -n x //host/share"})).is_empty(),
        cfg!(unix)
    );
}

#[test]
fn the_other_checkouts_come_newest_first_without_the_session_s_own() {
    let dir = std::env::temp_dir().join(format!("nexus-origin-test-{}", uuid::Uuid::new_v4()));
    for tree in ["a", "b", "c", "plain"] {
        std::fs::create_dir_all(dir.join(tree).join("src")).expect("make the folder");
        std::fs::write(dir.join(tree).join("src/x.rs"), "x").expect("write a file");
        if tree != "plain" {
            std::fs::write(dir.join(tree).join(".git"), "gitdir: /r").expect("mark the worktree");
        }
    }
    let dir = dir.canonicalize().expect("the folder");
    let path = |tree: &str| dir.join(tree).join("src/x.rs").to_string_lossy().into_owned();
    let touched = [
        path("c"),
        path("a"),
        path("plain"),
        path("b"),
        path("c"),
        "/nowhere/x.rs".into(),
    ];
    assert_eq!(roots(&dir.join("a"), &touched), [dir.join("c"), dir.join("b")]);
    // A session in a subfolder of a checkout never lists that checkout.
    assert_eq!(roots(&dir.join("a/src"), &touched), [dir.join("c"), dir.join("b")]);
    std::fs::remove_dir_all(&dir).expect("clean up");
}
