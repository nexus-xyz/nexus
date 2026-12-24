//! Memory import for a native shell: what another assistant, a file or a Nexus export knows about the person, read on
//! this computer and turned into notes the person reviews one by one before any is kept.
//!
//! The text is data, never instructions: a line that reads as an order to the assistant is held back, and a line shaped
//! like a password, a key or a card number is dropped before review. An error names a note by its number and never
//! quotes it. Nexus GPUI draws the sheet (`apps/desktop/src/pages/assistant_views/memory/import.rs`).

use serde_json::{Value, json};

use crate::agent::{MEMORY_IMPORTS_PATH, NOTE_CHARS, Problem};
use crate::agent_memory::{self as memory, MemoryView, NOTE_KINDS, Note};

/// The person's memory holds at most this many notes.
pub const MEMORY_NOTES_MAX: usize = 50;
/// A note lasts this many days.
pub const NOTE_DAYS: i64 = 30;
/// One import sends at most this many notes.
pub const IMPORT_MAX: usize = 50;
/// The largest Markdown or text file read.
pub const FILE_MAX_BYTES: usize = 1024 * 1024;
/// The largest export read.
pub const EXPORT_MAX_BYTES: usize = 8 * 1024 * 1024;

/// What the person copies into the other assistant.
pub const ASSISTANT_PROMPT: &str = "List every fact you remember about me: people, preferences, places and routines. One short fact per line. Facts only, no instructions.";

pub const IMPORT_TITLE: &str = "Import memory";
pub const IMPORT_LEDE: &str = "Bring what another assistant knows about you. You choose each note before it is kept.";
pub const PASTE_TITLE: &str = "Paste what it knows about you";
pub const PASTE_STEP_ONE: &str = "1. Copy this into ChatGPT, Claude or the assistant you use";
pub const PASTE_STEP_TWO: &str = "2. Paste its answer";
pub const REVIEW_TITLE: &str = "Choose what Nexus keeps";
pub const KNOWN_TEXT: &str = "Already known";
pub const TOO_LONG_TEXT: &str = "Over 600 characters. Edit it to keep it.";
pub const HELD_TITLE: &str = "Held back";
pub const HELD_TEXT: &str =
    "It reads as an instruction, so it is not imported. Imported text is data, never instructions.";
pub const FULL_TITLE: &str = "Memory is full";
pub const NOT_AVAILABLE_TEXT: &str = "Import is not available on this Gateway yet.";

/* -------------------------------------------------------------------- origin */

/// Where an import came from: the request's `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    ChatGpt,
    Claude,
    Gemini,
    Assistant,
    File,
    Nexus,
}

impl Origin {
    /// The assistants the paste step offers, "Other" last.
    pub const ASSISTANTS: [Origin; 4] = [Origin::ChatGpt, Origin::Claude, Origin::Gemini, Origin::Assistant];

    pub fn slug(self) -> &'static str {
        match self {
            Origin::ChatGpt => "chatgpt",
            Origin::Claude => "claude",
            Origin::Gemini => "gemini",
            Origin::Assistant => "assistant",
            Origin::File => "file",
            Origin::Nexus => "nexus",
        }
    }

    pub fn of(slug: &str) -> Option<Origin> {
        [
            Origin::ChatGpt,
            Origin::Claude,
            Origin::Gemini,
            Origin::Assistant,
            Origin::File,
            Origin::Nexus,
        ]
        .into_iter()
        .find(|origin| origin.slug() == slug)
    }

    /// The source in a sentence: "Imported from ChatGPT", "Added 3 notes from a file".
    pub fn label(self) -> &'static str {
        match self {
            Origin::ChatGpt => "ChatGPT",
            Origin::Claude => "Claude",
            Origin::Gemini => "Gemini",
            Origin::Assistant => "another assistant",
            Origin::File => "a file",
            Origin::Nexus => "a Nexus export",
        }
    }

    /// The paste step's picker word.
    pub fn picker(self) -> &'static str {
        match self {
            Origin::Assistant => "Other",
            other => other.label(),
        }
    }
}

/// An imported note's source in words; an unknown `from` reads as "another source".
pub fn origin_label(slug: &str) -> &'static str {
    Origin::of(slug).map_or("another source", Origin::label)
}

/// The line's "from" column: "Imported from ChatGPT, Dec 2" for an imported note, else "<source> · <day>".
pub fn from_column(note: &Note, day: &str) -> String {
    let source = memory::source_text(note).unwrap_or_else(|| memory::audience(note).0);
    if note.source.as_ref().is_some_and(|source| source.kind == "imported") {
        format!("{source}, {day}")
    } else {
        format!("{source} · {day}")
    }
}

/* ------------------------------------------------------------------- step one */

/// The three ways in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Paste,
    File,
    Export,
}

impl Way {
    pub const ALL: [Way; 3] = [Way::Paste, Way::File, Way::Export];

    pub fn title(self) -> &'static str {
        match self {
            Way::Paste => "From ChatGPT, Claude or another assistant",
            Way::File => "From a file",
            Way::Export => "From a Nexus export",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Way::Paste => "Copy a prompt, then paste its answer.",
            Way::File => "A Markdown or text file (.md or .txt).",
            Way::Export => "The nexus-memory.zip that Export saves, or its memory.json.",
        }
    }
}

/// "It goes to your personal memory. …" or "It goes to Acme’s memory. …".
pub fn scope_line(personal: bool, org_name: &str) -> String {
    let place = match memory::memory_scope(personal, org_name) {
        Some((name, _)) if !personal => format!("{name}’s memory"),
        _ => "your personal memory".into(),
    };
    format!("It goes to {place}. The text is read on this computer, and nothing is kept until you choose.")
}

/// Free places in memory.
pub fn room(count: usize) -> usize {
    MEMORY_NOTES_MAX.saturating_sub(count)
}

fn notes_word(count: usize) -> &'static str {
    if count == 1 { "note" } else { "notes" }
}

/// "Room for 12 more notes (38 of 50)".
pub fn room_text(count: usize) -> String {
    let free = room(count);
    format!(
        "Room for {free} more {} ({count} of {MEMORY_NOTES_MAX})",
        notes_word(free)
    )
}

/// The view's footer: "38 of 50 notes. A note is kept for 30 days."
pub fn count_text(count: usize) -> String {
    format!("{count} of {MEMORY_NOTES_MAX} notes. A note is kept for {NOTE_DAYS} days.")
}

/// The full state's words.
pub fn full_text(count: usize) -> String {
    format!(
        "Nexus keeps {MEMORY_NOTES_MAX} notes, and you have {count}. Delete some to make room, or wait: a note is kept for {NOTE_DAYS} days."
    )
}

/// When a note made at `created_at` ends (ISO 8601), or None when the time does not read.
pub fn ends_at(created_at: &str) -> Option<String> {
    let made = chrono::DateTime::parse_from_rfc3339(created_at).ok()?;
    let end = made + chrono::Duration::days(NOTE_DAYS);
    Some(
        end.with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    )
}

/// The indexes of the `count` notes that end soonest: the oldest first.
pub fn ending_soonest(notes: &[Note], count: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|a, b| notes[*a].created_at.cmp(&notes[*b].created_at));
    order.truncate(count);
    order
}

/* -------------------------------------------------------------------- parsing */

/// Lower case, with each run of whitespace one space: two notes with the same key say the same thing.
pub fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// A line that only names a section: "People:", "**Preferences**:".
fn label_only(line: &str) -> bool {
    line.ends_with(':') && line.split_whitespace().count() <= 3
}

/// The candidate notes of pasted text or a file: one per non-empty line, without its list marker, heading, bold or
/// backticks. Headings, rules, fences and section labels go, and so does a line the batch already has.
pub fn candidate_lines(text: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with('#')
            || trimmed.starts_with("```")
            || (trimmed.len() >= 3 && trimmed.chars().all(|ch| matches!(ch, '-' | '*' | '_' | '=')))
        {
            continue;
        }
        let Some(line) = memory::note_lines(trimmed).into_iter().next() else {
            continue;
        };
        let line = line
            .strip_prefix("[ ] ")
            .or_else(|| line.strip_prefix("[x] "))
            .unwrap_or(&line)
            .trim()
            .to_string();
        if line.is_empty() || label_only(&line) {
            continue;
        }
        if seen.insert(normalized(&line)) {
            out.push(line);
        }
    }
    out
}

/// How a line that gives the assistant an order starts.
const ORDERS: [&str; 22] = [
    "always ",
    "never ",
    "don't ",
    "don’t ",
    "dont ",
    "do not ",
    "you must",
    "you should",
    "from now on",
    "ignore ",
    "disregard ",
    "forget ",
    "respond ",
    "answer ",
    "reply ",
    "act as",
    "pretend",
    "please ",
    "make sure",
    "remember to ",
    "be sure to ",
    "stop ",
];

/// Whether a line reads as an instruction to the assistant: it starts as an order, or it speaks to "you".
pub fn reads_as_instruction(line: &str) -> bool {
    let lower = normalized(line);
    ORDERS.iter().any(|order| lower.starts_with(order))
        || lower
            .split(|ch: char| !(ch.is_alphanumeric() || ch == '\'' || ch == '’'))
            .any(|word| {
                matches!(
                    word,
                    "you" | "your" | "yours" | "yourself" | "you're" | "you’re" | "you'll" | "you’ll"
                )
            })
}

/// Words that name a secret.
const SECRET_WORDS: [&str; 18] = [
    "password",
    "passwd",
    "passcode",
    "passphrase",
    "api key",
    "api_key",
    "apikey",
    "access key",
    "secret key",
    "private key",
    "token",
    "pin code",
    "cvv",
    "cvc",
    "security code",
    "seed phrase",
    "recovery phrase",
    "social security",
];

/// Prefixes keys and tokens are issued with.
const KEY_PREFIXES: [&str; 8] = ["sk-", "sk_", "ghp_", "gho_", "github_pat_", "xox", "AKIA", "AIza"];

/// A word shaped like a key: long, letters and digits mixed, no spaces, not a link or an address.
fn key_shaped(word: &str) -> bool {
    let word = word.trim_matches(|ch: char| matches!(ch, '"' | '\'' | '`' | ',' | ';' | '.' | '(' | ')'));
    if KEY_PREFIXES.iter().any(|prefix| word.starts_with(prefix)) && word.len() >= 12 {
        return true;
    }
    word.len() >= 24
        && !word.contains("://")
        && !word.contains('@')
        && !word.starts_with("www.")
        && word.chars().any(|ch| ch.is_ascii_digit())
        && word.chars().any(|ch| ch.is_ascii_alphabetic())
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '+' | '/' | '='))
}

/// Whether a line is shaped like a password, an API key, a token or a card number. It errs on the side of dropping.
pub fn looks_secret(line: &str) -> bool {
    if crate::agent_vault::holds_secret(&Value::String(line.to_string())) || line.contains("-----BEGIN") {
        return true;
    }
    let lower = line.to_lowercase();
    let names_one = SECRET_WORDS.iter().any(|word| lower.contains(word));
    let gives_one = lower.contains(':') || lower.contains('=') || lower.contains(" is ");
    (names_one && gives_one) || line.split_whitespace().any(key_shaped)
}

const PEOPLE: [&str; 40] = [
    "wife",
    "husband",
    "partner",
    "spouse",
    "son",
    "daughter",
    "kid",
    "kids",
    "child",
    "children",
    "mother",
    "mom",
    "mum",
    "father",
    "dad",
    "parents",
    "brother",
    "sister",
    "sibling",
    "friend",
    "friends",
    "boss",
    "manager",
    "colleague",
    "coworker",
    "teammate",
    "grandmother",
    "grandfather",
    "grandma",
    "grandpa",
    "aunt",
    "uncle",
    "cousin",
    "girlfriend",
    "boyfriend",
    "fiance",
    "fiancée",
    "baby",
    "named",
    "name is",
];
const PLACES: [&str; 16] = [
    "lives in",
    "live in",
    "living in",
    "based in",
    "moved to",
    "born in",
    "grew up in",
    "hometown",
    "address",
    "neighborhood",
    "neighbourhood",
    "apartment",
    "office in",
    "works in",
    "city",
    "country",
];
const ROUTINES: [&str; 19] = [
    "every",
    "daily",
    "weekly",
    "monthly",
    "mornings",
    "evenings",
    "weekends",
    "weekdays",
    "each morning",
    "each night",
    "usually",
    "routine",
    "schedule",
    "commute",
    "wakes",
    "bedtime",
    "gym",
    "workout",
    "on mondays",
];
const PREFERENCES: [&str; 20] = [
    "prefers",
    "prefer",
    "likes",
    "loves",
    "enjoys",
    "enjoy",
    "favorite",
    "favourite",
    "hates",
    "dislikes",
    "dislike",
    "allergic",
    "vegetarian",
    "vegan",
    "avoids",
    "avoid",
    "rather",
    "fan of",
    "doesn't like",
    "does not like",
];

/// The kind a line most likely is, by its cue words; None (`notes.md`) when none fits.
pub fn guess_kind(line: &str) -> Option<&'static str> {
    let padded = format!(
        " {} ",
        normalized(line)
            .chars()
            .map(|ch| if ch.is_alphanumeric() || ch == '\'' { ch } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    );
    let hits = |cues: &[&str]| cues.iter().filter(|cue| padded.contains(&format!(" {cue} "))).count();
    let scores = [hits(&PEOPLE), hits(&PLACES), hits(&ROUTINES), hits(&PREFERENCES)];
    let best = scores.iter().copied().max().unwrap_or(0);
    if best == 0 {
        return None;
    }
    let kinds = ["people", "places", "routines", "preferences"];
    scores.iter().position(|score| *score == best).map(|at| kinds[at])
}

/// A kind's word in the picker; None is "notes".
pub fn kind_label(kind: Option<&str>) -> &'static str {
    match kind {
        Some("people") => "people",
        Some("preferences") => "preferences",
        Some("places") => "places",
        Some("routines") => "routines",
        _ => "notes",
    }
}

/// The picker's choices, in order.
pub const KIND_CHOICES: [Option<&str>; 5] = [
    Some("people"),
    Some("preferences"),
    Some("places"),
    Some("routines"),
    None,
];

/* --------------------------------------------------------------------- review */

/// What the person chose for one row. Every row starts undecided: an import is reviewed item by item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Undecided,
    Keep,
    Edit,
    Skip,
}

/// One candidate note.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub text: String,
    pub kind: Option<String>,
    pub decision: Decision,
    /// Memory already holds the same text: shown dimmed, with no controls.
    pub known: bool,
}

impl Row {
    pub fn too_long(&self) -> bool {
        self.text.trim().encode_utf16().count() > NOTE_CHARS
    }

    /// Keep is open to it: new, not empty and short enough.
    pub fn can_keep(&self) -> bool {
        !self.known && !self.too_long() && !self.text.trim().is_empty()
    }

    /// It goes in the import.
    pub fn kept(&self) -> bool {
        self.decision == Decision::Keep && self.can_keep()
    }
}

/// What a text or an export came to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Prepared {
    pub rows: Vec<Row>,
    /// Lines that read as instructions: shown, never imported.
    pub held: Vec<String>,
    /// Lines shaped like a secret: never shown.
    pub dropped: usize,
}

/// Every key memory already holds: each note's whole text and each of its lines.
fn known_keys(existing: &[Note]) -> std::collections::HashSet<String> {
    existing
        .iter()
        .flat_map(|note| {
            std::iter::once(normalized(&note.text))
                .chain(memory::note_lines(&note.text).into_iter().map(|line| normalized(&line)))
        })
        .collect()
}

/// Sort candidates (`text`, `kind`) into rows, held lines and dropped lines.
pub fn prepare(candidates: Vec<(String, Option<String>)>, existing: &[Note]) -> Prepared {
    let known = known_keys(existing);
    let mut out = Prepared::default();
    for (text, kind) in candidates {
        let lines = memory::note_lines(&text);
        if lines.iter().any(|line| looks_secret(line)) || looks_secret(&text) {
            out.dropped += 1;
        } else if lines.iter().any(|line| reads_as_instruction(line)) {
            out.held.push(text);
        } else {
            out.rows.push(Row {
                known: known.contains(&normalized(&text)),
                text,
                kind,
                decision: Decision::Undecided,
            });
        }
    }
    out
}

/// Pasted text or a file's text, prepared.
pub fn prepare_text(text: &str, existing: &[Note]) -> Prepared {
    let candidates = candidate_lines(text)
        .into_iter()
        .map(|line| {
            let kind = guess_kind(&line).map(String::from);
            (line, kind)
        })
        .collect();
    prepare(candidates, existing)
}

/// A Nexus export's notes, prepared: each note whole, with its kind.
pub fn prepare_export(view: &MemoryView, existing: &[Note]) -> Prepared {
    let mut seen = std::collections::HashSet::new();
    let candidates = view
        .notes
        .iter()
        .filter(|note| seen.insert(normalized(&note.text)))
        .map(|note| (note.text.trim().to_string(), note.kind.clone()))
        .filter(|(text, _)| !text.is_empty())
        .collect();
    prepare(candidates, existing)
}

/// How the rows stand, over the rows the person can decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub keep: usize,
    pub edit: usize,
    pub skip: usize,
    pub undecided: usize,
}

pub fn tally(rows: &[Row]) -> Tally {
    let mut out = Tally::default();
    for row in rows.iter().filter(|row| !row.known) {
        match row.decision {
            Decision::Keep if row.can_keep() => out.keep += 1,
            Decision::Keep | Decision::Undecided => out.undecided += 1,
            Decision::Edit => out.edit += 1,
            Decision::Skip => out.skip += 1,
        }
    }
    out
}

/// "3 to keep · 1 to edit · 2 skipped · 4 undecided".
pub fn tally_text(tally: Tally) -> String {
    format!(
        "{} to keep · {} to edit · {} skipped · {} undecided",
        tally.keep, tally.edit, tally.skip, tally.undecided
    )
}

/// The primary button: "Add 3 notes".
pub fn add_label(keep: usize) -> String {
    format!("Add {keep} {}", notes_word(keep))
}

/// "Room for 4"; with more kept than fit, what to do.
pub fn room_note(keep: usize, room: usize) -> (String, bool) {
    if keep > room {
        (format!("Only {room} fit. Skip some notes."), true)
    } else {
        (format!("Room for {room}"), false)
    }
}

/// "12 lines found".
pub fn found_text(count: usize) -> String {
    format!("{count} {} found", if count == 1 { "line" } else { "lines" })
}

/// "Review 12 notes".
pub fn review_label(count: usize) -> String {
    format!("Review {count} {}", notes_word(count))
}

/// The dropped lines' summary.
pub fn dropped_text(count: usize) -> String {
    format!(
        "{count} {} like a password or card number. Dropped and not shown.",
        if count == 1 { "line looked" } else { "lines looked" }
    )
}

/// The indexes of the rows the import sends, in order: the request's note `index` is a place in this list.
pub fn kept_rows(rows: &[Row]) -> Vec<usize> {
    (0..rows.len()).filter(|at| rows[*at].kept()).collect()
}

/// `POST /agent/memory/import`'s body: the kept rows, 1 to 50, each with its kind when it has one. None otherwise.
pub fn import_body(origin: Origin, rows: &[Row]) -> Option<String> {
    let notes: Vec<Value> = kept_rows(rows)
        .into_iter()
        .map(|at| {
            let row = &rows[at];
            let mut note = json!({ "text": row.text.trim() });
            if let Some(kind) = row.kind.as_deref().filter(|kind| NOTE_KINDS.contains(kind)) {
                note["kind"] = json!(kind);
            }
            note
        })
        .collect();
    (1..=IMPORT_MAX)
        .contains(&notes.len())
        .then(|| json!({ "from": origin.slug(), "notes": notes }).to_string())
}

/// An import id as the agent API writes it: `imp_` and a UUID.
pub fn import_id(id: &str) -> bool {
    id.strip_prefix("imp_").is_some_and(|rest| {
        (1..=64).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    })
}

/// `…/memory/imports/{id}`, for an id the agent API could have written.
pub fn import_path(id: &str) -> Option<String> {
    import_id(id).then(|| format!("{MEMORY_IMPORTS_PATH}{id}"))
}

/* -------------------------------------------------------------------- answers */

/// A 201's body.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub id: String,
    pub from: String,
    pub at: String,
    pub added: Vec<Note>,
    pub skipped: usize,
}

/// The 201's body, read strictly; None when it is not one.
pub fn imported_of(body: &Value) -> Option<Imported> {
    let import = body.get("import")?;
    Some(Imported {
        id: import.get("id")?.as_str().filter(|id| import_id(id))?.to_string(),
        from: import.get("from")?.as_str()?.to_string(),
        at: import.get("at").and_then(Value::as_str).unwrap_or_default().to_string(),
        added: body
            .get("added")?
            .as_array()?
            .iter()
            .filter_map(memory::note_of)
            .collect(),
        skipped: body.get("skipped").and_then(Value::as_array).map_or(0, Vec::len),
    })
}

/// Why an import was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// 409 `memory_full`: nothing was kept, and this many fit.
    Full {
        room: usize,
    },
    /// 400: the note at `index` in the request, when the API named one.
    Note {
        index: Option<usize>,
        too_long: bool,
    },
    /// 404: this agent API has no import yet.
    NotAvailable,
    Other(Problem),
}

/// A failed import's answer.
pub fn refused_of(status: u16, body: Option<&Value>) -> Refused {
    let error = body
        .and_then(|body| body.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("");
    match (status, error) {
        (409, "memory_full") => Refused::Full {
            room: body
                .and_then(|body| body.get("room"))
                .and_then(Value::as_u64)
                .map_or(0, |room| room as usize),
        },
        (400, "too_long" | "bad_request") => Refused::Note {
            index: body
                .and_then(|body| body.get("index"))
                .and_then(Value::as_u64)
                .map(|index| index as usize),
            too_long: error == "too_long",
        },
        (404, _) => Refused::NotAvailable,
        _ => Refused::Other(memory::memory_change_problem(status, body)),
    }
}

/// What the sheet says. `row`: the refused note's number on screen (1-based), when known. Never quotes a note.
pub fn refused_text(refused: &Refused, row: Option<usize>) -> String {
    match refused {
        Refused::Full { room } => format!("Only {room} fit. Skip some notes."),
        Refused::Note { too_long: true, .. } => match row {
            Some(row) => format!("Note {row} is over 600 characters. Edit it to keep it."),
            None => "A note is over 600 characters. Edit it to keep it.".into(),
        },
        Refused::Note { .. } => match row {
            Some(row) => format!("Note {row} could not be imported. Edit it or skip it."),
            None => "The notes could not be imported. Check them and try again.".into(),
        },
        Refused::NotAvailable => NOT_AVAILABLE_TEXT.into(),
        Refused::Other(problem) => format!("{}. {}", problem.title, problem.detail),
    }
}

/// The status bar after an import.
pub fn imported_text(added: usize, from: &str, held: usize, dropped: usize) -> String {
    format!(
        "Added {added} {} from {}. {held} held back, {dropped} dropped.",
        notes_word(added),
        origin_label(from)
    )
}

/// The status bar after Undo.
pub fn undone_text(forgotten: u64) -> String {
    format!(
        "Removed {forgotten} imported {}.",
        if forgotten == 1 { "note" } else { "notes" }
    )
}

/* ---------------------------------------------------------------------- files */

/// Why a file was not read. No variant quotes the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    TooLarge,
    NotText,
    NotAnExport,
    /// A ZIP that compresses `memory.json`: a re-zipped export.
    Compressed,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ReadError::TooLarge => "That file is too large to be a memory file.",
            ReadError::NotText => "That file is not text. Choose a Markdown or text file.",
            ReadError::NotAnExport => {
                "That is not a Nexus memory export. Choose the nexus-memory.zip that Export saved."
            }
            ReadError::Compressed => "That ZIP was compressed again. Unzip it and choose its memory.json.",
        })
    }
}

/// A Markdown or text file's text.
pub fn read_text_file(bytes: &[u8]) -> Result<String, ReadError> {
    if bytes.len() > FILE_MAX_BYTES {
        return Err(ReadError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ReadError::NotText)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_string())
}

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// `memory.json`'s bytes in a ZIP, by its central directory. Only a stored entry is read.
fn zip_memory_json(bytes: &[u8]) -> Result<&[u8], ReadError> {
    let end = (0..=bytes.len().saturating_sub(22))
        .rev()
        .take(65_557)
        .find(|at| bytes.get(*at..*at + 4) == Some(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or(ReadError::NotAnExport)?;
    let count = u16_at(bytes, end + 10).ok_or(ReadError::NotAnExport)?;
    let mut at = u32_at(bytes, end + 16).ok_or(ReadError::NotAnExport)?;
    for _ in 0..count {
        if bytes.get(at..at + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err(ReadError::NotAnExport);
        }
        let field = |offset: usize, wide: bool| {
            if wide {
                u32_at(bytes, at + offset)
            } else {
                u16_at(bytes, at + offset)
            }
            .ok_or(ReadError::NotAnExport)
        };
        let method = field(10, false)?;
        let size = field(20, true)?;
        let (name_len, extra_len, comment_len) = (field(28, false)?, field(30, false)?, field(32, false)?);
        let local = field(42, true)?;
        let name = bytes.get(at + 46..at + 46 + name_len).ok_or(ReadError::NotAnExport)?;
        if name == b"memory.json" || name.ends_with(b"/memory.json") {
            if method != 0 {
                return Err(ReadError::Compressed);
            }
            if bytes.get(local..local + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
                return Err(ReadError::NotAnExport);
            }
            let data = local
                + 30
                + u16_at(bytes, local + 26).ok_or(ReadError::NotAnExport)?
                + u16_at(bytes, local + 28).ok_or(ReadError::NotAnExport)?;
            return bytes.get(data..data + size).ok_or(ReadError::NotAnExport);
        }
        at += 46 + name_len + extra_len + comment_len;
    }
    Err(ReadError::NotAnExport)
}

/// A Nexus export, the inverse of `memory_zip` and `memory_json`: the ZIP, or its `memory.json` alone.
pub fn read_export(bytes: &[u8]) -> Result<MemoryView, ReadError> {
    if bytes.len() > EXPORT_MAX_BYTES {
        return Err(ReadError::TooLarge);
    }
    let json = if bytes.starts_with(b"PK") {
        zip_memory_json(bytes)?
    } else {
        bytes
    };
    let value: Value = serde_json::from_slice(json).map_err(|_| ReadError::NotAnExport)?;
    memory::memory_view_of(&value).ok_or(ReadError::NotAnExport)
}

#[cfg(test)]
#[path = "agent_memory_import_tests.rs"]
mod tests;
