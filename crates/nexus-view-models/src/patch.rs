//! One file's changes as the text of a git patch, which every diff view and `git apply` read.

use std::fmt::Write as _;

use nexus_protocol::workspace::{ChangeStatus, ChangedFile, Hunk};

/// The patch of `file` with `hunks`. With none, it is the file's header alone: a binary file, a rename that changed no
/// line, an empty file, or a diff that is not read.
pub fn text(file: &ChangedFile, hunks: &[Hunk]) -> String {
    let was = file.from.as_deref().unwrap_or(&file.path);
    let (old, new) = (quoted("a/", was), quoted("b/", &file.path));
    let mut out = format!("diff --git {old} {new}\n");
    match file.status {
        ChangeStatus::Added => out.push_str("new file mode 100644\n"),
        ChangeStatus::Deleted => out.push_str("deleted file mode 100644\n"),
        ChangeStatus::Renamed => {
            let _ = writeln!(out, "rename from {}", quoted("", was));
            let _ = writeln!(out, "rename to {}", quoted("", &file.path));
        }
        _ => {}
    }
    let old = if file.status == ChangeStatus::Added {
        "/dev/null"
    } else {
        old.as_str()
    };
    let new = if file.status == ChangeStatus::Deleted {
        "/dev/null"
    } else {
        new.as_str()
    };
    if file.binary {
        let _ = writeln!(out, "Binary files {old} and {new} differ");
        return out;
    }
    if !hunks.is_empty() {
        let _ = write!(out, "--- {old}\n+++ {new}\n");
    }
    for hunk in hunks {
        let _ = writeln!(
            out,
            "@@ -{},{} +{},{} @@",
            hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
        );
        for line in &hunk.lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The path as git writes one it must quote. Always quoted, so a space in it does not split the header's two paths.
fn quoted(prefix: &str, path: &str) -> String {
    let mut out = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\{:03o}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, status: ChangeStatus) -> ChangedFile {
        ChangedFile {
            path: path.into(),
            from: None,
            status,
            added: 1,
            removed: 1,
            binary: false,
        }
    }

    fn hunk() -> Hunk {
        Hunk {
            old_start: 1,
            old_lines: 2,
            new_start: 1,
            new_lines: 2,
            heading: None,
            lines: vec![" one".into(), "-two".into(), "+three".into()],
        }
    }

    #[test]
    fn a_changed_file_reads_as_git_writes_it() {
        assert_eq!(
            text(&file("src/a b.rs", ChangeStatus::Modified), &[hunk()]),
            "diff --git \"a/src/a b.rs\" \"b/src/a b.rs\"\n\
             --- \"a/src/a b.rs\"\n+++ \"b/src/a b.rs\"\n\
             @@ -1,2 +1,2 @@\n one\n-two\n+three\n"
        );
    }

    #[test]
    fn a_new_and_a_deleted_file_have_one_side() {
        let new = text(&file("a", ChangeStatus::Added), &[hunk()]);
        assert!(
            new.contains("new file mode") && new.contains("--- /dev/null\n+++ \"b/a\"\n"),
            "{new}"
        );
        let gone = text(&file("a", ChangeStatus::Deleted), &[hunk()]);
        assert!(
            gone.contains("deleted file mode") && gone.contains("--- \"a/a\"\n+++ /dev/null\n"),
            "{gone}"
        );
    }

    #[test]
    fn a_file_with_no_lines_to_show_keeps_its_header() {
        let mut moved = file("new.rs", ChangeStatus::Renamed);
        moved.from = Some("old.rs".into());
        assert_eq!(
            text(&moved, &[]),
            "diff --git \"a/old.rs\" \"b/new.rs\"\nrename from \"old.rs\"\nrename to \"new.rs\"\n"
        );
        let mut picture = file("a.png", ChangeStatus::Added);
        picture.binary = true;
        let said = text(&picture, &[]);
        assert!(
            said.ends_with("Binary files /dev/null and \"b/a.png\" differ\n"),
            "{said}"
        );
    }

    #[test]
    fn a_path_cannot_write_a_line_of_its_own() {
        let said = text(&file("a\"\n--- b\u{1}", ChangeStatus::Modified), &[]);
        assert_eq!(said, "diff --git \"a/a\\\"\\n--- b\\001\" \"b/a\\\"\\n--- b\\001\"\n");
    }
}
