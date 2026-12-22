//! Where each PDF was being read, to open it there again: the spot (`pdf_layout::Spot`), the zoom, the layout, the
//! contents sidebar (open or not, and its width) and the page theme. A
//! file view carries it as it moves between panes and windows; files on this computer also keep it beside the app's
//! settings (`pdf-reading.json`, keyed by the file's full path), so a PDF closed and opened again, even after a
//! restart, opens at the same passage. Only the most recently read files are kept. A damaged value opens at the top,
//! and a spot past the end of a PDF that has since grown shorter at its last page.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::file_view::ReadMode;
use crate::pdf_layout::{Spot, Zoom};
use crate::pdf_theme::Theme;

/// Files kept: the least recently read past this are forgotten.
const KEPT: usize = 500;

/// One PDF's reading state. A field missing from a saved one takes its default: the top of page 1, Fit width,
/// Continuous, the contents closed, Light pages.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub spot: Spot,
    pub zoom: Zoom,
    pub mode: ReadMode,
    pub contents: Sidebar,
    pub theme: Theme,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            spot: Spot::top(1),
            zoom: Zoom::FitWidth,
            mode: ReadMode::Continuous,
            contents: Sidebar::default(),
            theme: Theme::Light,
        }
    }
}

/// The contents sidebar: whether it is open, and its width in logical pixels. It opens with the PDF only once the
/// reader has opened it for that PDF.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sidebar {
    pub open: bool,
    pub width: f32,
}

impl Sidebar {
    pub const WIDTH: f32 = 260.;
    pub const NARROWEST: f32 = 180.;
    pub const WIDEST: f32 = 480.;

    /// A width within its bounds; a damaged one, the default.
    pub fn valid(self) -> Self {
        let width = if self.width.is_finite() {
            self.width.clamp(Self::NARROWEST, Self::WIDEST)
        } else {
            Self::WIDTH
        };
        Self { width, ..self }
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            open: false,
            width: Self::WIDTH,
        }
    }
}

impl Reading {
    /// This reading for a PDF of `pages` pages: a spot past its end goes to the last page's top, a damaged spot to the
    /// top of its page (or of page 1), a damaged zoom to Fit width.
    pub fn within(self, pages: usize) -> Self {
        let pages = pages.max(1);
        let Spot { page, down } = self.spot;
        let spot = if page == 0 {
            Spot::top(1)
        } else if page > pages {
            Spot::top(pages)
        } else if !(0. ..=1.).contains(&down) {
            Spot::top(page)
        } else {
            self.spot
        };
        Self {
            spot,
            zoom: self.zoom.valid(),
            contents: self.contents.valid(),
            ..self
        }
    }
}

/// Where the readings are kept, beside the app's settings.
fn file() -> Option<PathBuf> {
    crate::paths::app_settings_file().map(|file| file.with_file_name("pdf-reading.json"))
}

/// The reading saved for the file at `key` (its full path), if any.
pub fn load(key: &str) -> Option<Reading> {
    load_from(&file()?, key)
}

/// Keep `reading` for the file at `key`. Writes the file: call it off the UI thread.
pub fn save(key: &str, reading: Reading) {
    if let Some(file) = file() {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        save_to(&file, key, reading, at);
    }
}

fn read_all(file: &Path) -> Map<String, Value> {
    match std::fs::read_to_string(file).map(|text| serde_json::from_str(&text)) {
        Ok(Ok(Value::Object(all))) => all,
        _ => Map::new(),
    }
}

fn load_from(file: &Path, key: &str) -> Option<Reading> {
    let entry = read_all(file).remove(key)?;
    serde_json::from_value(entry.get("reading")?.clone()).ok()
}

/// Keep `reading` for `key`, read at `at` (milliseconds), forgetting the least recently read files past `KEPT`.
fn save_to(file: &Path, key: &str, reading: Reading, at: u64) {
    // Two views saving at once would each write over the other's file.
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = read_all(file);
    all.insert(key.to_owned(), json!({ "reading": reading, "at": at }));
    if all.len() > KEPT {
        let mut read: Vec<(String, u64)> = all
            .iter()
            .map(|(key, entry)| (key.clone(), entry["at"].as_u64().unwrap_or(0)))
            .collect();
        read.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        for (key, _) in read.split_off(KEPT) {
            all.remove(&key);
        }
    }
    let Some(folder) = file.parent() else {
        return;
    };
    let fresh = file.with_extension("json.new");
    let written = std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&fresh, Value::Object(all).to_string()))
        .and_then(|()| std::fs::rename(&fresh, file));
    if let Err(error) = written {
        log::warn!("the PDF reading positions could not be saved: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(page: usize, down: f32, zoom: Zoom, mode: ReadMode) -> Reading {
        Reading {
            spot: Spot { page, down },
            zoom,
            mode,
            ..Reading::default()
        }
    }

    #[test]
    fn the_page_theme_is_kept_per_file_and_a_reading_saved_before_themes_opens_light() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pdf-reading.json");
        let dark = Reading {
            theme: Theme::Dark,
            ..reading(12, 0.5, Zoom::FitWidth, ReadMode::Continuous)
        };
        let sepia = Reading {
            theme: Theme::Sepia,
            ..Reading::default()
        };
        save_to(&file, "/dark.pdf", dark, 1);
        save_to(&file, "/sepia.pdf", sepia, 2);
        assert_eq!(
            load_from(&file, "/dark.pdf").map(|reading| reading.theme),
            Some(Theme::Dark)
        );
        assert_eq!(
            load_from(&file, "/sepia.pdf").map(|reading| reading.theme),
            Some(Theme::Sepia)
        );
        assert_eq!(dark.within(40).theme, Theme::Dark, "kept within the pages");
        let old: Reading =
            serde_json::from_str(r#"{ "spot": { "page": 9, "down": 0.5 }, "zoom": "fit_page", "mode": "book" }"#)
                .unwrap();
        assert_eq!(old.theme, Theme::Light);
        assert_eq!(old.mode, ReadMode::Book);
        let unknown: Result<Reading, _> = serde_json::from_str(r#"{ "theme": "neon" }"#);
        assert!(unknown.is_err(), "a damaged entry reads as none, as any other");
    }

    #[test]
    fn the_contents_sidebar_is_kept_open_with_its_width_and_closed_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pdf-reading.json");
        let open = Reading {
            contents: Sidebar {
                open: true,
                width: 320.,
            },
            ..Reading::default()
        };
        save_to(&file, "/a.pdf", open, 1);
        assert_eq!(load_from(&file, "/a.pdf"), Some(open));
        let old: Reading = serde_json::from_str(r#"{ "spot": { "page": 9, "down": 0.5 } }"#).unwrap();
        assert_eq!(
            old.contents,
            Sidebar::default(),
            "a reading saved before the sidebar opens without it"
        );
        assert!(!old.contents.open);
        let wide = Sidebar {
            open: true,
            width: 9000.,
        };
        let damaged = Reading { contents: wide, ..open }.within(40);
        assert_eq!(damaged.contents.width, Sidebar::WIDEST);
        let broken = Reading {
            contents: Sidebar {
                open: true,
                width: f32::NAN,
            },
            ..open
        }
        .within(40);
        assert_eq!(
            broken.contents,
            Sidebar {
                open: true,
                width: Sidebar::WIDTH
            }
        );
    }

    #[test]
    fn two_pdfs_each_keep_their_own_reading_and_a_damaged_entry_reads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pdf-reading.json");
        assert_eq!(load_from(&file, "/a.pdf"), None, "no file yet");
        let a = reading(134, 0.25, Zoom::Scale(1.5), ReadMode::Book);
        let b = reading(3, 0.5, Zoom::FitPage, ReadMode::OnePage);
        save_to(&file, "/a.pdf", a, 1);
        save_to(&file, "/b.pdf", b, 2);
        assert_eq!(load_from(&file, "/a.pdf"), Some(a));
        assert_eq!(load_from(&file, "/b.pdf"), Some(b));
        let a_later = reading(140, 0., Zoom::FitWidth, ReadMode::Continuous);
        save_to(&file, "/a.pdf", a_later, 3);
        assert_eq!(load_from(&file, "/a.pdf"), Some(a_later));
        assert_eq!(load_from(&file, "/b.pdf"), Some(b), "the other file is untouched");
        let mut all = read_all(&file);
        all.insert("/c.pdf".into(), json!({ "reading": { "mode": "sideways" }, "at": 4 }));
        std::fs::write(&file, Value::Object(all).to_string()).unwrap();
        assert_eq!(load_from(&file, "/c.pdf"), None);
        assert_eq!(load_from(&file, "/b.pdf"), Some(b));
        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(load_from(&file, "/b.pdf"), None, "a damaged file opens at the top");
        save_to(&file, "/b.pdf", b, 5);
        assert_eq!(load_from(&file, "/b.pdf"), Some(b), "and is written afresh");
    }

    #[test]
    fn only_the_most_recently_read_files_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pdf-reading.json");
        for n in 0..KEPT + 3 {
            save_to(&file, &format!("/{n}.pdf"), Reading::default(), n as u64);
        }
        let all = read_all(&file);
        assert_eq!(all.len(), KEPT);
        assert!(!all.contains_key("/2.pdf") && all.contains_key("/3.pdf"));
    }

    #[test]
    fn a_saved_reading_round_trips_and_a_missing_field_takes_its_default() {
        let full = reading(120, 0.4, Zoom::Scale(1.5), ReadMode::Book);
        let text = serde_json::to_string(&full).unwrap();
        assert_eq!(serde_json::from_str::<Reading>(&text).unwrap(), full);
        let partial: Reading = serde_json::from_str(r#"{ "spot": { "page": 9, "down": 0.5 } }"#).unwrap();
        assert_eq!(partial, reading(9, 0.5, Zoom::FitWidth, ReadMode::Continuous));
        let fit: Reading = serde_json::from_str(r#"{ "zoom": "fit_page", "mode": "one_page" }"#).unwrap();
        assert_eq!(fit, reading(1, 0., Zoom::FitPage, ReadMode::OnePage));
    }

    #[test]
    fn a_spot_past_the_end_of_a_shortened_pdf_opens_its_last_page_and_a_damaged_one_the_top() {
        let zoomed = |page, down| reading(page, down, Zoom::Scale(1.5), ReadMode::Book);
        assert_eq!(zoomed(120, 0.4).within(541).spot, Spot { page: 120, down: 0.4 });
        assert_eq!(zoomed(120, 0.4).within(40), zoomed(40, 0.));
        assert_eq!(zoomed(0, 0.4).within(40).spot, Spot::top(1));
        assert_eq!(zoomed(7, -3.).within(40).spot, Spot::top(7));
        assert_eq!(zoomed(7, f32::NAN).within(40).spot, Spot::top(7));
        assert_eq!(zoomed(7, 0.5).within(0).spot, Spot::top(1));
        let damaged = reading(7, 0.5, Zoom::Scale(0.), ReadMode::Book).within(40);
        assert_eq!(damaged.zoom, Zoom::FitWidth);
    }
}
