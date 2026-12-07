//! Where a new thread is anchored, and what the page draws for the threads: a doc's passage (`quote`, with the text
//! just before and after it) or a design's or deck's pin. A doc's selection and a canvas's pin come from the page
//! (`page_canvas.rs`), so each is checked here with Gateway's limits before it goes into a comment. What goes back
//! into the page is places only, never a comment's text: the page is untrusted, and its scripts read what it is sent.

use serde_json::{Map, Value, json};

use super::page_comment_rules::{self as rules, Thread};

/// The longest passage a comment quotes, and the context kept on each side of it, in characters.
pub const MAX_QUOTE: usize = 2000;
pub const MAX_CONTEXT: usize = 200;

/// What a new thread is about.
#[derive(Debug, Clone, PartialEq)]
pub enum Anchor {
    /// A doc's passage, with the text just before and after it, so the same words elsewhere do not match.
    Quote {
        quote: String,
        prefix: String,
        suffix: String,
    },
    /// A point on a design's board or a deck's slide (Gateway's `PagePin`), and the board's name.
    Pin { pin: Value, name: String },
}

impl Anchor {
    /// The fields a new thread sends for it.
    pub fn fields(&self) -> Value {
        match self {
            Anchor::Quote { quote, prefix, suffix } => {
                let mut fields = json!({ "quote": quote });
                if !prefix.is_empty() {
                    fields["prefix"] = json!(prefix);
                }
                if !suffix.is_empty() {
                    fields["suffix"] = json!(suffix);
                }
                fields
            }
            Anchor::Pin { pin, .. } => json!({ "pin": pin }),
        }
    }

    /// What the field says the new thread is on.
    pub fn label(&self) -> String {
        match self {
            Anchor::Quote { quote, .. } => format!("On “{}”", clip(quote.trim(), 60)),
            Anchor::Pin { name, .. } => format!("Pinned on {name}"),
        }
    }
}

/// `text` cut to `most` characters, with an ellipsis when cut.
fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let cut: String = text.chars().take(most).collect();
    format!("{}…", cut.trim_end())
}

fn plain(text: &str, most: usize) -> bool {
    text.chars().count() <= most && !text.contains('\0')
}

/// A doc's selection as the page reported it, or `None`: the passage is not blank and within Gateway's limits. Context
/// that is too long is dropped, not the passage.
pub fn quote_of(message: &Value) -> Option<Anchor> {
    let quote = message["quote"].as_str()?;
    if quote.trim().is_empty() || !plain(quote, MAX_QUOTE) {
        return None;
    }
    let context = |key: &str| {
        message[key]
            .as_str()
            .filter(|text| plain(text, MAX_CONTEXT))
            .unwrap_or_default()
            .to_string()
    };
    Some(Anchor::Quote {
        quote: quote.to_string(),
        prefix: context("prefix"),
        suffix: context("suffix"),
    })
}

/// A pin as the canvas reported it, or `None`: the shape and limits of Gateway's `PagePin` (`pin_of` in nexus-state,
/// `pinOf` in Nexus UI), which Gateway checks again when the comment is posted. Any other key refuses it whole.
pub fn pin_of(data: &Value) -> Option<Value> {
    let raw = data.as_object()?;
    const KNOWN: [&str; 9] = ["board", "x", "y", "at", "tag", "layer", "path", "px", "py"];
    if raw.keys().any(|key| !KNOWN.contains(&key.as_str())) {
        return None;
    }
    let number = |key: &str, most: f64| {
        raw.get(key)
            .filter(|value| value.as_f64().is_some_and(|value| (0.0..=most).contains(&value)))
            .cloned()
    };
    let name = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.trim().is_empty() && text.chars().count() <= 200)
            .map(str::to_string)
    };
    let mut pin = Map::new();
    pin.insert("board".into(), json!(name(raw.get("board")?)?));
    pin.insert("x".into(), number("x", 100_000.)?);
    pin.insert("y".into(), number("y", 100_000.)?);
    if let Some(at) = raw.get("at") {
        pin.insert("at".into(), json!(at.as_u64().filter(|at| *at <= i32::MAX as u64)?));
    }
    if let Some(tag) = raw.get("tag") {
        pin.insert("tag".into(), json!(tag.as_str().filter(|tag| element_tag(tag))?));
    }
    if let Some(layer) = raw.get("layer") {
        pin.insert("layer".into(), json!(name(layer)?));
    }
    if let Some(path) = raw.get("path") {
        pin.insert("path".into(), json!(path.as_str().filter(|path| child_path(path))?));
    }
    if raw.contains_key("px") || raw.contains_key("py") {
        pin.insert("px".into(), number("px", 1.)?);
        pin.insert("py".into(), number("py", 1.)?);
    }
    Some(Value::Object(pin))
}

/// An element's tag name: a lowercase letter, then up to 40 of `a-z`, `0-9`, `:` and `-`.
fn element_tag(tag: &str) -> bool {
    let mut bytes = tag.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && tag.len() <= 41
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b":-".contains(&byte))
}

/// A child path under a board: up to 64 numbers of up to 5 digits, joined by dots.
fn child_path(path: &str) -> bool {
    let steps: Vec<&str> = path.split('.').collect();
    steps.len() <= 64
        && steps
            .iter()
            .all(|step| (1..=5).contains(&step.len()) && step.bytes().all(|byte| byte.is_ascii_digit()))
}

/// A thread's id as the page may name it back (`pin-open`, `quote-open`).
pub fn thread_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

/// Each pinned thread's number: its place among the page's pinned threads, oldest first, so it never changes.
pub fn pin_number(threads: &[Thread], id: &str) -> Option<usize> {
    threads
        .iter()
        .filter(|thread| thread.root.pin.is_some())
        .position(|thread| thread.root.id == id)
        .map(|place| place + 1)
}

/// What a pinned thread's reference says: its board and, when it has one, its layer.
pub fn pin_place(pin: &Value) -> String {
    match (pin["board"].as_str(), pin["layer"].as_str()) {
        (Some(board), Some(layer)) => format!("{board} · {layer}"),
        (Some(board), None) => board.to_string(),
        _ => "A board".into(),
    }
}

/// What a thread's pin shows in a doc: the initials of who wrote in it, first comment first, each once, at most three;
/// Nexus's replies as `N*`, which the page draws in Nexus's colours. Initials only, never a comment's text.
pub fn avatars(thread: &Thread) -> Vec<String> {
    let mut faces: Vec<String> = Vec::new();
    for comment in std::iter::once(&thread.root).chain(&thread.replies) {
        let face = if rules::by_nexus(comment) {
            "N*".to_string()
        } else {
            rules::initials(&rules::author(comment))
        };
        if !face.is_empty() && !faces.contains(&face) {
            faces.push(face);
        }
    }
    faces.truncate(3);
    faces
}

/// The canvas's `pins` message (`canvas-pins.ts` in pages-host): each open pinned thread, numbered, made on the
/// version shown or not, with its avatars (a doc draws them), and the pin the field is writing (`new`); and the
/// thread shown.
pub fn pins_message(threads: &[Thread], shown: Option<u32>, draft: Option<&Value>, active: Option<&str>) -> Value {
    let mut pins: Vec<Value> = Vec::new();
    for thread in threads.iter().filter(|thread| thread.open()) {
        let (Some(pin), Some(n)) = (&thread.root.pin, pin_number(threads, &thread.root.id)) else {
            continue;
        };
        let mut placed = pin.clone();
        placed["id"] = json!(thread.root.id);
        placed["n"] = json!(n);
        placed["exact"] = json!(shown.is_some_and(|shown| i64::from(shown) == thread.root.version));
        placed["avatars"] = json!(avatars(thread));
        pins.push(placed);
    }
    if let Some(draft) = draft {
        let mut placed = draft.clone();
        placed["id"] = json!("new");
        placed["n"] = json!(0);
        placed["exact"] = json!(true);
        pins.push(placed);
    }
    json!({ "nexusDesign": 1, "type": "pins", "pins": pins, "active": active })
}

/// The passages a doc marks: each open thread's quote, with its context and its pin's avatars.
pub fn quote_marks(threads: &[Thread]) -> Value {
    let marks: Vec<Value> = threads
        .iter()
        .filter(|thread| thread.open())
        .filter_map(|thread| {
            let quote = thread.root.quote.as_ref()?;
            Some(json!({
                "id": thread.root.id,
                "quote": quote,
                "prefix": thread.root.prefix.clone().unwrap_or_default(),
                "suffix": thread.root.suffix.clone().unwrap_or_default(),
                "avatars": avatars(thread),
            }))
        })
        .collect();
    json!(marks)
}

#[cfg(test)]
#[path = "page_comment_anchors_tests.rs"]
mod tests;
