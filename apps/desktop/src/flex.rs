//! `h_flex()` and `v_flex()` that keep the caller's line. gpui-kit's own (`gpui_kit::component::{h_flex, v_flex}`)
//! build their `div()` inside gpui-base without `#[track_caller]`, so GPUI's inspector and the layout dump
//! (`layout_dump.rs`) named gpui-base's `styled.rs` for every row and column built with them instead of the line here
//! that built it. Same layout as gpui-kit's: a row centers its children on the cross axis, a column stretches them.
//! Use these, not gpui-kit's (`flex_helpers_keep_the_caller_line` below checks the imports).

use gpui_kit::component::StyledExt as _;
use gpui_kit::{Div, div};

/// A row that centers its children on the cross axis (gpui-kit's `h_flex`, with the caller's source line).
#[track_caller]
pub fn h_flex() -> Div {
    div().h_flex()
}

/// A column whose children stretch across the cross axis (gpui-kit's `v_flex`, with the caller's source line).
#[track_caller]
pub fn v_flex() -> Div {
    div().v_flex()
}

#[cfg(test)]
mod tests {
    /// A gpui-kit `h_flex`/`v_flex` import would put gpui-base's line back in the dump for that file.
    #[test]
    fn flex_helpers_keep_the_caller_line() {
        let is_word = |s: &str, at: usize, len: usize| {
            let ident = |c: char| c.is_alphanumeric() || c == '_';
            !s[..at].ends_with(ident) && !s[at + len..].starts_with(ident)
        };
        let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut offenders = Vec::new();
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("flex.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let hit = text.split(';').any(|stmt| {
                    let Some(at) = stmt
                        .find("use gpui_kit::")
                        .or_else(|| stmt.find("gpui_kit::component::"))
                    else {
                        return false;
                    };
                    let stmt = &stmt[at..];
                    ["h_flex", "v_flex"].iter().any(|name| {
                        stmt.match_indices(name).any(|(i, _)| is_word(stmt, i, name.len()))
                            && (stmt.starts_with("use ") || stmt.contains(&format!("component::{name}(")))
                    })
                });
                if hit {
                    offenders.push(path.display().to_string());
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "use crate::flex::{{h_flex, v_flex}}, not gpui-kit's, in: {offenders:?}"
        );
    }
}
