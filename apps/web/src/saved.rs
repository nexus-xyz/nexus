//! The interface's choices in the browser (`ui/saved.rs`): one JSON object in the page's storage, with the keys
//! Desktop's `settings.json` uses (`zoom`, `reduceMotion`, `chatWidth`, ...). [`crate::platform`] hands it to the ui.
//!
//! The theme has an entry of its own, the one nexus.inc's React pages read and write, so both follow one choice.

use nexus_desktop_ui::palette::ThemeChoice;
use nexus_desktop_ui::saved::Saved;
use nexus_desktop_values::chat_width::ChatWidth;
use nexus_session_types::reply_reveal::{ReplyStreaming, SETTING_KEY};
use serde_json::{Map, Value};

/// Where the object's text is kept: the page's `localStorage` in the browser, memory in a test.
pub trait Shelf: Send + Sync {
    fn read(&self) -> Option<String>;
    /// Keep `text`; a full or blocked storage answers why, for the person.
    fn write(&self, text: &str) -> Result<(), String>;
    /// The theme's entry: `light`, `dark`, or none for the system's.
    fn read_theme(&self) -> Option<String>;
    fn write_theme(&self, theme: Option<&str>) -> Result<(), String>;
}

/// The choices, kept on a [`Shelf`].
pub struct Stored<S>(pub S);

impl<S: Shelf> Stored<S> {
    /// The object as kept. Text that is not an object (a hand edit, another app's key) reads as no choices.
    fn object(&self) -> Map<String, Value> {
        match self.0.read().and_then(|text| serde_json::from_str(&text).ok()) {
            Some(Value::Object(object)) => object,
            _ => Map::new(),
        }
    }

    fn get(&self, key: &str) -> Option<Value> {
        self.object().remove(key)
    }

    fn edit(&self, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
        let mut object = self.object();
        change(&mut object);
        self.0.write(&Value::Object(object).to_string())
    }

    /// "Show replies", as Desktop keeps it.
    pub fn replies(&self) -> ReplyStreaming {
        self.get(SETTING_KEY)
            .and_then(|mode| serde_json::from_value(mode).ok())
            .unwrap_or_default()
    }

    pub fn save_replies(&self, mode: ReplyStreaming) -> Result<(), String> {
        let mode = serde_json::to_value(mode).map_err(|error| error.to_string())?;
        self.edit(|object| {
            object.insert(SETTING_KEY.into(), mode);
        })
    }

    pub fn save_theme(&self, choice: ThemeChoice) -> Result<(), String> {
        self.0.write_theme(match choice {
            ThemeChoice::System => None,
            ThemeChoice::Light => Some("light"),
            ThemeChoice::Dark => Some("dark"),
        })
    }

    /// For a save the ui cannot report: the console says why it was lost.
    fn edit_or_log(&self, change: impl FnOnce(&mut Map<String, Value>)) {
        if let Err(error) = self.edit(change) {
            log::warn!("saved choice lost: {error}");
        }
    }
}

impl<S: Shelf> Saved for Stored<S> {
    fn last_appearance_dark(&self) -> Option<bool> {
        match self.get("lastAppearance")?.as_str()? {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }
    fn save_last_appearance_dark(&self, dark: bool) {
        let appearance = if dark { "dark" } else { "light" };
        self.edit_or_log(|object| {
            object.insert("lastAppearance".into(), appearance.into());
        });
    }
    fn zoom(&self) -> f32 {
        self.get("zoom")
            .and_then(|zoom| zoom.as_f64())
            .map_or(1., |zoom| zoom as f32)
    }
    fn save_zoom(&self, zoom: f32) {
        self.edit_or_log(|object| {
            object.insert("zoom".into(), ((zoom as f64 * 100.).round() / 100.).into());
        });
    }
    fn reduce_motion(&self) -> bool {
        self.get("reduceMotion").and_then(|on| on.as_bool()).unwrap_or(false)
    }
    fn save_reduce_motion(&self, on: bool) -> Result<(), String> {
        self.edit(|object| {
            object.insert("reduceMotion".into(), on.into());
        })
    }
    fn theme(&self) -> Option<String> {
        self.0.read_theme()
    }
    fn chat_width(&self) -> Option<ChatWidth> {
        serde_json::from_value(self.get("chatWidth")?).ok()
    }
    fn save_chat_width(&self, width: ChatWidth) -> Result<(), String> {
        let width = serde_json::to_value(width).map_err(|error| error.to_string())?;
        self.edit(|object| {
            object.insert("chatWidth".into(), width);
        })
    }
    fn transparency(&self) -> Option<String> {
        self.get("transparency")?.as_str().map(String::from)
    }
    fn transparency_values(&self) -> (Option<u64>, Option<u64>) {
        let object = self.object();
        let read = |key: &str| object.get(key).and_then(|value| value.as_u64());
        (read("transparencySeeThrough"), read("transparencyBlur"))
    }
    fn save_transparency(&self, level: &str, see_through: u8, blur: u8) -> Result<(), String> {
        self.edit(|object| {
            object.insert("transparency".into(), level.into());
            object.insert("transparencySeeThrough".into(), see_through.into());
            object.insert("transparencyBlur".into(), blur.into());
        })
    }
    fn language(&self) -> Option<String> {
        self.get("language")?.as_str().map(String::from)
    }
    fn save_language(&self, code: Option<String>) -> Result<(), String> {
        self.edit(|object| match code {
            Some(code) => {
                object.insert("language".into(), code.into());
            }
            None => {
                object.remove("language");
            }
        })
    }
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;
