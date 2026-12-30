//! Checks that read Rust source. This crate's tests run `untranslated` on `crates/nexus-desktop-*/src` and
//! `text_in_page_fill` on `crates/`. The app's tests run both on `apps/desktop/src`.

use std::path::{Path, PathBuf};

use crate::i18n::{LANGUAGES, has_translation};

/// `tr` and its scan: they write `tr(` as text, and show no text.
const SKIPPED: [&str; 2] = ["nexus-desktop-ui/src/i18n.rs", "nexus-desktop-ui/src/source_checks.rs"];

/// How many literals the files under `dir`, without [`SKIPPED`], pass to `tr`, and each one that lacks a translation.
pub fn untranslated(dir: &Path) -> (usize, Vec<String>) {
    let texts = tr_texts(dir);
    let mut missing = Vec::new();
    for (path, text) in &texts {
        for (code, _, _) in &LANGUAGES[1..] {
            if !has_translation(code, text) {
                missing.push(format!("{code}: {text:?} ({path})"));
            }
        }
    }
    (texts.len(), missing)
}

/// How many Rust files are under `dir`, and each one that draws text in the page fill. `background` turns see-through
/// with the Transparency setting (`Palette::frosted`), so text in it fades out. Ink on a filled button is
/// `primary_foreground`, which never changes.
pub fn text_in_page_fill(dir: &Path) -> (usize, Vec<PathBuf>) {
    // Split, so this file does not match itself.
    let fill_as_ink = concat!(".text_color(palette.", "background)");
    let mut dirs = vec![dir.to_path_buf()];
    let (mut read, mut found) = (0, Vec::new());
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("a source folder reads") {
            let path = entry.expect("an entry reads").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                read += 1;
                let source = std::fs::read_to_string(&path).expect("a source file reads");
                if source.contains(fill_as_ink) {
                    found.push(path);
                }
            }
        }
    }
    (read, found)
}

/// The literals passed to `tr` in every `.rs` file under `dir` but [`SKIPPED`], with the file each is in.
fn tr_texts(dir: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("src/ reads") {
        let path = entry.expect("an entry reads").path();
        if path.is_dir() {
            found.extend(tr_texts(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") && !SKIPPED.iter().any(|file| path.ends_with(file)) {
            let source = std::fs::read_to_string(&path).expect("a source file reads");
            let name = path.display().to_string();
            found.extend(literals(&source).into_iter().map(|text| (name.clone(), text)));
        }
    }
    found
}

/// The string literals passed straight to `tr(`, unescaped as Rust reads them.
fn literals(source: &str) -> Vec<String> {
    let mut texts = Vec::new();
    for (start, _) in source.match_indices("tr(") {
        // `str(`, `attr(` and the like are other calls.
        if source[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        // rustfmt moves a long literal to the next line.
        let Some(literal) = source[start + 3..].trim_start().strip_prefix('"') else {
            continue;
        };
        let mut text = String::new();
        let mut chars = literal.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => text.push('\n'),
                    Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    Some(other) => text.push(other),
                    None => {}
                },
                c => text.push(c),
            }
        }
        texts.push(text);
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_reads_rust_string_escapes() {
        let source = "x.child(tr(\"a \\\"b\\\" \\\n             c\")); tr(other); str(\"x\"); tr(\n    \"d\")";
        assert_eq!(literals(source), ["a \"b\" c", "d"]);
    }
}
