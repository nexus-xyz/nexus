//! Fallback fonts for the scripts and symbols the bundled fonts lack: Cyrillic, Greek, Arabic, Hebrew, Thai,
//! Devanagari, Bengali, Tamil, arrows, ✓ and the like. A page that never shows one of these characters downloads none of them.
//!
//! `fonts/fonts.txt` names each font file and the code points it covers; `scripts/subset-fonts.sh` writes both, and
//! `scripts/build.sh` copies the files to the bundle's `assets/fonts/`. The first time GPUI reports a character that
//! no loaded font has, the app fetches the file that covers it, adds it to GPUI's fonts and redraws.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many fallback fonts this page has added.
static LOADED: AtomicUsize = AtomicUsize::new(0);

/// How many fallback fonts this page has added. GPUI reshapes its text when a font arrives, but gpui-base's Markdown
/// view keeps a paragraph's shaped lines while its text is unchanged. Its element ids include this count, so a new
/// font gives it fresh state that shapes again (app.rs, `message_row`).
pub fn loaded() -> usize {
    LOADED.load(Ordering::Relaxed)
}

/// One fallback font file and the code points it covers, in order.
#[derive(Debug, PartialEq, Eq)]
pub struct Fallback {
    pub file: &'static str,
    covers: Vec<(u32, u32)>,
}

/// The fonts `fonts/fonts.txt` lists, in its order. A line that does not parse is left out.
pub static FALLBACKS: LazyLock<Vec<Fallback>> = LazyLock::new(|| parse(include_str!("../fonts/fonts.txt")));

/// Reads the manifest: `file range,range,...` per line, ranges in hex (`400-52F` or `2713`), `#` for comments.
fn parse(manifest: &'static str) -> Vec<Fallback> {
    let hex = |text: &str| u32::from_str_radix(text, 16).ok();
    manifest
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let (file, ranges) = line.split_once(' ')?;
            let covers = ranges
                .trim()
                .split(',')
                .map(|range| match range.split_once('-') {
                    Some((start, end)) => Some((hex(start)?, hex(end)?)),
                    None => hex(range).map(|point| (point, point)),
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Fallback { file, covers })
        })
        .collect()
}

/// The first font that covers the grapheme's first character (its base; marks that follow ride on it).
pub fn pick<'a>(fonts: &'a [Fallback], grapheme: &str) -> Option<&'a Fallback> {
    let point = u32::from(grapheme.chars().next()?);
    fonts
        .iter()
        .find(|font| font.covers.iter().any(|&(start, end)| (start..=end).contains(&point)))
}

/// From now on, fetches the fallback font for each character GPUI cannot draw, once per file and page load. A fetch
/// that fails may run again.
#[cfg(target_family = "wasm")]
pub fn watch(cx: &mut gpui_kit::App) {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;

    let Some(base) = crate::browser::fonts_base() else {
        log::warn!("fonts: the page set no __nexusFonts; scripts beyond Latin draw as boxes");
        return;
    };
    let asked = Rc::new(RefCell::new(HashSet::new()));
    cx.on_missing_glyphs(move |missing, cx| {
        for glyph in missing {
            let Some(font) = pick(&FALLBACKS, glyph.grapheme()) else {
                continue;
            };
            if !asked.borrow_mut().insert(font.file) {
                continue;
            }
            let url = format!("{base}{}", font.file);
            let asked = Rc::clone(&asked);
            cx.spawn(async move |cx| match crate::browser::fetch_bytes(&url).await {
                Ok(bytes) => cx.update(|cx| {
                    match cx.text_system().add_fonts(vec![bytes.into()]) {
                        Ok(()) => _ = LOADED.fetch_add(1, Ordering::Relaxed),
                        Err(error) => log::error!("fonts: {url}: {error}"),
                    }
                    cx.refresh_windows();
                }),
                Err(error) => {
                    // GPUI reports a character once, so the next new character of this script tries the file again.
                    asked.borrow_mut().remove(font.file);
                    log::warn!("fonts: {url}: {error}");
                }
            })
            .detach();
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_script_picks_the_font_that_has_it() {
        let file = |text: &str| pick(&FALLBACKS, text).and_then(|font| font.file.split('.').next());
        assert_eq!(file("Ж"), Some("cyrillic"));
        assert_eq!(file("λ"), Some("greek"));
        assert_eq!(file("ب"), Some("arabic"));
        assert_eq!(file("ก"), Some("thai"));
        assert_eq!(file("ש"), Some("hebrew"));
        assert_eq!(file("न"), Some("devanagari"));
        assert_eq!(file("ব"), Some("bengali"));
        assert_eq!(file("த"), Some("tamil"));
        assert_eq!(file("✓"), Some("symbols"));
        assert_eq!(file("→"), Some("math"));
        assert_eq!(file("ő"), Some("latin"));
        // CJK and emoji draw through the browser's own fonts (lib.rs), so no file covers them.
        assert_eq!(file("中"), None);
    }

    /// `hhea`'s ascent and descent, in ems.
    fn line(font: &[u8]) -> (f32, f32) {
        let word = |at: usize| i16::from_be_bytes([font[at], font[at + 1]]);
        let table = |tag: &[u8; 4]| {
            let entry = (12..)
                .step_by(16)
                .find(|&at| &font[at..at + 4] == tag)
                .expect("the table");
            u32::from_be_bytes(font[entry + 8..entry + 12].try_into().expect("four bytes")) as usize
        };
        let em = f32::from(word(table(b"head") + 18));
        let hhea = table(b"hhea");
        (f32::from(word(hhea + 4)) / em, f32::from(word(hhea + 6)) / em)
    }

    /// GPUI places a line by its fonts' ascent and descent: a nested list's circle sat 2 px high while the symbols'
    /// font was deeper than DM Sans.
    #[test]
    fn a_symbol_keeps_the_line_of_the_text_around_it() {
        let symbols = pick(&FALLBACKS, "◦").expect("a font for the circle");
        let path = format!("{}/fonts/{}", env!("CARGO_MANIFEST_DIR"), symbols.file);
        let (ascent, descent) = line(&std::fs::read(path).expect("the font file"));
        let (text_ascent, text_descent) = line(crate::FONTS[0]);
        assert!((ascent - text_ascent).abs() < 0.002, "{ascent} beside {text_ascent}");
        assert!(
            (descent - text_descent).abs() < 0.002,
            "{descent} beside {text_descent}"
        );
    }

    /// The file names carry their content hash, so a host may cache them for a year (web/vercel.json).
    #[test]
    fn every_listed_file_exists_under_its_content_hash() {
        use sha2::{Digest, Sha256};
        assert_eq!(FALLBACKS.len(), 11, "a manifest line did not parse");
        for font in FALLBACKS.iter() {
            let path = format!("{}/fonts/{}", env!("CARGO_MANIFEST_DIR"), font.file);
            let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
            let hash = hex::encode(Sha256::digest(&bytes));
            assert!(
                font.file.contains(&hash[..16]),
                "{} does not match its hash {}",
                font.file,
                &hash[..16]
            );
        }
    }
}
