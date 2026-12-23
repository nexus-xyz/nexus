use std::sync::Mutex;

use nexus_desktop_ui::palette::ThemeChoice;
use nexus_desktop_ui::saved::Saved;
use nexus_desktop_values::chat_width::{ChatWidth, Preset};
use nexus_session_types::reply_reveal::ReplyStreaming;

use super::{Shelf, Stored};

/// The object, and the theme beside it.
struct Memory(Mutex<Option<String>>, Mutex<Option<String>>);

impl Shelf for Memory {
    fn read(&self) -> Option<String> {
        self.0.lock().expect("shelf").clone()
    }
    fn write(&self, text: &str) -> Result<(), String> {
        *self.0.lock().expect("shelf") = Some(text.into());
        Ok(())
    }
    fn read_theme(&self) -> Option<String> {
        self.1.lock().expect("shelf").clone()
    }
    fn write_theme(&self, theme: Option<&str>) -> Result<(), String> {
        *self.1.lock().expect("shelf") = theme.map(String::from);
        Ok(())
    }
}

fn kept(text: Option<&str>) -> Stored<Memory> {
    Stored(Memory(Mutex::new(text.map(String::from)), Mutex::default()))
}

/// Each choice reads back what was saved, and a later save keeps the others.
#[test]
fn each_choice_reads_back_what_was_saved() {
    let saved = kept(None);
    let width = ChatWidth {
        preset: Preset::Custom,
        share: Some(0.7),
        max_ch: Some(120.),
    };
    saved.save_last_appearance_dark(true);
    saved.save_zoom(1.25);
    saved.save_reduce_motion(true).expect("saved");
    saved.save_chat_width(width).expect("saved");
    saved.save_transparency("custom", 40, 12).expect("saved");
    saved.save_language(Some("pt-BR".into())).expect("saved");
    saved.save_replies(ReplyStreaming::Whole).expect("saved");

    assert_eq!(saved.replies(), ReplyStreaming::Whole);
    assert_eq!(
        kept(Some(r#"{"replyStreaming":"later"}"#)).replies(),
        ReplyStreaming::Paragraph
    );
    assert_eq!(saved.last_appearance_dark(), Some(true));
    assert_eq!(saved.zoom(), 1.25);
    assert!(saved.reduce_motion());
    assert_eq!(saved.chat_width(), Some(width));
    assert_eq!(saved.transparency().as_deref(), Some("custom"));
    assert_eq!(saved.transparency_values(), (Some(40), Some(12)));
    assert_eq!(saved.language().as_deref(), Some("pt-BR"));

    saved.save_language(None).expect("saved");
    assert_eq!(saved.language(), None, "no language follows the computer");
    assert_eq!(saved.zoom(), 1.25);
}

/// nexus.inc's React pages read the theme too: the system's is no entry at all.
#[test]
fn the_theme_is_kept_as_nexus_incs_pages_keep_it() {
    let saved = kept(Some(r#"{"zoom":1.25}"#));
    saved.save_theme(ThemeChoice::Dark).expect("saved");
    assert_eq!(saved.theme().as_deref(), Some("dark"));
    saved.save_theme(ThemeChoice::System).expect("saved");
    assert_eq!(saved.theme(), None);
    assert_eq!(saved.zoom(), 1.25, "the other choices are not touched");
}

/// Text that is not the object reads as no choices, and the next save replaces it.
#[test]
fn unreadable_text_reads_as_no_choices() {
    let saved = kept(Some("[1, 2"));
    assert_eq!(saved.zoom(), 1.);
    assert!(!saved.reduce_motion());
    assert_eq!(saved.chat_width(), None);
    saved.save_zoom(0.9);
    assert_eq!(saved.zoom(), 0.9);
}
