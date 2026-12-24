//! Save a copy of a PDF with its notes in it, as standard annotations, by an incremental update (ISO 32000-2 §7.5.6):
//! the original's bytes stay as they are, and after them come the annotation objects, each touched page again (or its
//! `/Annots` array, when that is an object of its own) and a cross-reference section whose `/Prev` points at the
//! original's (a table, or a cross-reference stream when the original ends with one). Every card, highlight, underline
//! and ink stroke gets its own appearance stream, so other viewers draw them as the reader does.
//!
//! The original is never written. The copy is made from the bytes the reader opened, only if the file on disk still is
//! those bytes (size and hash), kept as an exact prefix of the copy, read back with hayro, and put in place by an atomic
//! rename (`save_copy`). A PDF that is encrypted, or whose cross-reference sections cannot be read by their syntax
//! (`pdf_export_syntax.rs`), is refused without writing anything. Writing again over a copy, or over a file that holds
//! notes already, replaces each note by its `/NM` and adds none twice.
//!
//! Hand-written objects, read back with hayro. Parsing and writing take a while on a big book: run `save_copy` off the
//! UI thread.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_interpret::kurbo::{Affine, Point};
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object};
use hayro::hayro_syntax::{LoadPdfError, Pdf};

use crate::pdf_export_fonts::{Fonts, card_text, needs_outlines};
use crate::pdf_export_syntax::{LayoutError, read_layout};
use crate::pdf_notes::{Annotation, PRIVATE_KEY, Private, Subtype, key_of};

/// Why a copy was not made. Nothing is written for any of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyError {
    /// There are no notes to write.
    Nothing,
    /// The PDF is encrypted: the notes would have to be encrypted too.
    Encrypted,
    /// hayro cannot read the PDF.
    Unreadable,
    /// The PDF is built in a way the writer does not handle yet.
    Unsupported(&'static str),
    /// The file on disk is not the version the reader opened.
    Changed,
    /// The new bytes did not pass the reader's own check, so they were not kept.
    Rejected(String),
    /// The disk refused.
    Disk(String),
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CopyError::Nothing => f.write_str("There are no notes to save."),
            CopyError::Encrypted => f.write_str("This PDF is encrypted, so a copy with notes cannot be made."),
            CopyError::Unreadable => f.write_str("This PDF could not be read, so no copy was made."),
            CopyError::Unsupported(why) => write!(f, "A copy with notes cannot be made of this PDF: {why}."),
            CopyError::Changed => {
                f.write_str("The PDF changed on disk since it was opened. Open it again, then save a copy.")
            }
            CopyError::Rejected(why) => write!(f, "The copy did not pass its check, so it was not saved: {why}."),
            CopyError::Disk(why) => write!(f, "The copy could not be written: {why}."),
        }
    }
}

impl std::error::Error for CopyError {}

/// The font resources of a card's Latin-1 words.
const HELVETICA: &str =
    "<< /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >>";

pub(crate) fn number(value: f64) -> String {
    // A degenerate page box can make NaN or an infinity, which no PDF number spells.
    let value = if value.abs() < 1e-6 || !value.is_finite() {
        0.
    } else {
        value
    };
    let text = format!("{:.4}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// A number of the original's, written again with all the digits it plausibly had.
fn exact(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() {
        "0".into()
    } else {
        text.into()
    }
}

/// A text string: UTF-16BE with its byte order mark, in hex.
fn text_string(text: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out
}

fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|b| *b as char).collect()
    }
}

/// A literal string for a content stream's `Tj`, in WinAnsi: what Helvetica cannot show becomes "?".
pub(crate) fn ansi_literal(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            c if (c as u32) >= 0xA0 && (c as u32) <= 0xFF => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            _ => out.push('?'),
        }
    }
    out.push(')');
    out
}

fn date(seconds: u64) -> String {
    chrono::DateTime::from_timestamp(seconds as i64, 0)
        .map(|at| at.format("D:%Y%m%d%H%M%SZ").to_string())
        .unwrap_or_default()
}

fn parse_date(text: &str) -> u64 {
    let digits: String = text.trim_start_matches("D:").chars().take(14).collect();
    chrono::NaiveDateTime::parse_from_str(&digits, "%Y%m%d%H%M%S")
        .map(|at| at.and_utc().timestamp().max(0) as u64)
        .unwrap_or(0)
}

/// A name, escaped as PDF names are.
fn name(bytes: &[u8]) -> String {
    let mut out = String::from("/");
    for &b in bytes {
        if b.is_ascii_graphic() && !b"()<>[]{}/%#".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "#{b:02X}");
        }
    }
    out
}

/// An object read by hayro, written again: references and nested containers as their raw bytes. None for a stream,
/// which a dictionary cannot hold directly.
pub(crate) fn value(object: &MaybeRef<Object<'_>>) -> Option<String> {
    Some(match object {
        MaybeRef::Ref(at) => format!("{} {} R", at.obj_number, at.gen_number),
        MaybeRef::NotRef(object) => match object {
            Object::Null(_) => "null".into(),
            Object::Boolean(b) => b.to_string(),
            Object::Number(n) => exact(n.as_f64()),
            Object::String(s) => {
                let mut out = String::from("<");
                for b in s.as_bytes() {
                    let _ = write!(out, "{b:02X}");
                }
                out + ">"
            }
            // The name's own bytes: `as_str` stands a placeholder in for a name that is not UTF-8.
            Object::Name(n) => name(n.as_ref()),
            Object::Dict(d) => dict_text(d)?,
            Object::Array(a) => format!(
                "[{}]",
                a.raw_iter()
                    .map(|item| value(&item))
                    .collect::<Option<Vec<_>>>()?
                    .join(" ")
            ),
            Object::Stream(_) => return None,
        },
    })
}

/// A dictionary read by hayro, written again entry by entry, except the keys in `skip`. None when an entry cannot be
/// read, rather than a dictionary with one missing.
pub(crate) fn dict_text_without(dict: &Dict<'_>, skip: &[&str]) -> Option<String> {
    let mut entries = Vec::new();
    let mut seen = 0;
    for (key, entry) in dict.entries() {
        seen += 1;
        let key: &[u8] = key.as_ref();
        if skip.iter().any(|skip| skip.as_bytes() == key) {
            continue;
        }
        entries.push(format!("{} {}", name(key), value(&entry)?));
    }
    (seen == dict.len()).then(|| format!("<< {} >>", entries.join(" ")))
}

fn dict_text(dict: &Dict<'_>) -> Option<String> {
    dict_text_without(dict, &[])
}

/// A page's transform from the reader's points (from the top left, as drawn) to its user space.
fn to_user(pdf: &Pdf, page: usize) -> Affine {
    pdf.pages()[page - 1].initial_transform(true).to_kurbo().inverse()
}

fn point(at: Affine, [x, y]: [f32; 2]) -> (f64, f64) {
    let p = at * Point::new(f64::from(x), f64::from(y));
    (p.x, p.y)
}

/// A box in the reader's points as a PDF rectangle `[llx lly urx ury]` in user space.
fn rect(at: Affine, [l, t, r, b]: [f32; 4]) -> [f64; 4] {
    let (x0, y0) = point(at, [l, t]);
    let (x1, y1) = point(at, [r, b]);
    [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
}

fn array(values: impl IntoIterator<Item = f64>) -> String {
    format!("[{}]", values.into_iter().map(number).collect::<Vec<_>>().join(" "))
}

/// The appearance of `annotation` in user space, over the box `bbox`: its content stream and resources.
fn appearance(annotation: &Annotation, at: Affine, fonts: &Fonts) -> Option<(String, String)> {
    let [r, g, b] = annotation.colour.unwrap_or([0.; 3]).map(f64::from);
    let mut content = String::new();
    let mut resources = String::new();
    match annotation.subtype {
        Subtype::FreeText => {
            let [x0, y0, x1, y1] = rect(at, annotation.rect);
            let _ = writeln!(
                content,
                "{} {} {} rg {} {} {} {} re f",
                number(r),
                number(g),
                number(b),
                number(x0),
                number(y0),
                number(x1 - x0),
                number(y1 - y0)
            );
            // Its words, wrapped at the card's width, in near-black Helvetica.
            let size = 10.;
            let words = annotation.contents.as_deref().unwrap_or_default();
            if needs_outlines(words) {
                // Beyond Latin-1: the Latin-1 words stay text, the rest is drawn as glyph outlines.
                let fit = ((y1 - y0 - 12.) / (size * 1.25)).max(1.) as usize;
                let (text, helv) = card_text(words, (x0 + 8., y1 - 8. - size), x1 - x0 - 16., fit, size, fonts);
                content.push_str(&text);
                if helv {
                    resources = HELVETICA.into();
                }
                return Some((content, resources));
            }
            let room = ((x1 - x0 - 16.) / (size * 0.5)).max(8.) as usize;
            let mut lines: Vec<String> = Vec::new();
            for paragraph in annotation.contents.as_deref().unwrap_or_default().split('\n') {
                let mut line = String::new();
                for word in paragraph.split(' ') {
                    if !line.is_empty() && line.len() + 1 + word.len() > room {
                        lines.push(std::mem::take(&mut line));
                    }
                    if !line.is_empty() {
                        line.push(' ');
                    }
                    line.push_str(word);
                }
                lines.push(line);
            }
            let _ = writeln!(
                content,
                "BT /Helv {size} Tf 0.067 0.067 0.075 rg {} TL {} {} Td",
                number(size * 1.25),
                number(x0 + 8.),
                number(y1 - 8. - size)
            );
            for line in lines.iter().take(((y1 - y0 - 12.) / (size * 1.25)).max(1.) as usize) {
                let _ = writeln!(content, "{} Tj T*", ansi_literal(line));
            }
            content.push_str("ET\n");
            resources = HELVETICA.into();
        }
        Subtype::Highlight => {
            resources = "<< /ExtGState << /M << /BM /Multiply /ca 1 /CA 1 >> >> >>".into();
            let _ = writeln!(content, "/M gs {} {} {} rg", number(r), number(g), number(b));
            for quad in &annotation.quads {
                let [x0, y0, x1, y1] = rect(at, *quad);
                let _ = writeln!(
                    content,
                    "{} {} {} {} re f",
                    number(x0),
                    number(y0),
                    number(x1 - x0),
                    number(y1 - y0)
                );
            }
        }
        Subtype::Underline => {
            let _ = writeln!(content, "{} {} {} RG 1 w", number(r), number(g), number(b));
            for quad in &annotation.quads {
                let (x0, y0) = point(at, [quad[0], quad[3]]);
                let (x1, y1) = point(at, [quad[2], quad[3]]);
                let _ = writeln!(
                    content,
                    "{} {} m {} {} l S",
                    number(x0),
                    number(y0),
                    number(x1),
                    number(y1)
                );
            }
        }
        Subtype::Ink => {
            let _ = writeln!(
                content,
                "{} {} {} RG {} w 1 J 1 j",
                number(r),
                number(g),
                number(b),
                number(f64::from(annotation.width.unwrap_or(1.)))
            );
            for stroke in &annotation.ink {
                for (n, p) in stroke.iter().enumerate() {
                    let (x, y) = point(at, *p);
                    let _ = write!(
                        content,
                        "{} {} {} ",
                        number(x),
                        number(y),
                        if n == 0 { "m" } else { "l" }
                    );
                }
                if stroke.len() == 1 {
                    let (x, y) = point(at, stroke[0]);
                    let _ = write!(content, "{} {} l ", number(x), number(y));
                }
                content.push_str("S\n");
            }
        }
        Subtype::Text => return None,
    }
    Some((content, resources))
}

/// One object to write: its number and generation, its dictionary (or array) as text, and a stream's data.
struct NewObject {
    number: u32,
    generation: u16,
    dict: String,
    stream: Option<Vec<u8>>,
}

/// The `/NM` of a dictionary of the original's.
fn name_of(dict: &Dict<'_>) -> Option<String> {
    dict.get::<hayro::hayro_syntax::object::String<'_>>(b"NM")
        .map(|s| decode_text(s.as_bytes()))
}

/// A page's annotations as the original has them: its `/Annots` array when that is an object of its own, the items
/// to keep (as text), and the annotations already there that a new one replaces by `/NM`, with their objects.
struct Existing {
    array: Option<(u32, u16)>,
    kept: Vec<String>,
    replaced: HashMap<String, (u32, u16)>,
}

fn existing_on(pdf: &Pdf, page: &Dict<'_>, incoming: &HashSet<&str>) -> Result<Existing, CopyError> {
    const ODD: CopyError = CopyError::Unsupported("a page's /Annots is not an array");
    let mut found = Existing {
        array: None,
        kept: Vec::new(),
        replaced: HashMap::new(),
    };
    if !page.contains_key(b"Annots") {
        return Ok(found);
    }
    let list: Array<'_> = match page.get_raw::<Array<'_>>(b"Annots").ok_or(ODD)? {
        MaybeRef::NotRef(list) => list,
        MaybeRef::Ref(at) => {
            found.array = Some((at.obj_number, u16::try_from(at.gen_number).map_err(|_| ODD)?));
            pdf.xref().get::<Array<'_>>(at.into()).ok_or(ODD)?
        }
    };
    for item in list.raw_iter() {
        let (name, indirect) = match &item {
            MaybeRef::Ref(at) => (
                pdf.xref().get::<Dict<'_>>((*at).into()).and_then(|dict| name_of(&dict)),
                Some(*at),
            ),
            MaybeRef::NotRef(Object::Dict(dict)) => (name_of(dict), None),
            MaybeRef::NotRef(_) => (None, None),
        };
        match (name.filter(|name| incoming.contains(name.as_str())), indirect) {
            // Written over, at the same object.
            (Some(name), Some(at)) => {
                let generation = u16::try_from(at.gen_number).map_err(|_| ODD)?;
                found.replaced.insert(name, (at.obj_number, generation));
            }
            // A direct dictionary cannot be written over: the new one takes its place at the end.
            (Some(_), None) => continue,
            (None, _) => {}
        }
        found.kept.push(value(&item).ok_or(ODD)?);
    }
    Ok(found)
}

/// A copy of `original` with `annotations` added, by an incremental update, checked before it is returned: the
/// original's bytes are an exact prefix, hayro reads the result, and every annotation is in it.
pub fn write_copy(original: &[u8], annotations: &[Annotation]) -> Result<Vec<u8>, CopyError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let written = update(original, annotations)?;
        check(original, &written, annotations)?;
        Ok(written)
    }))
    .unwrap_or(Err(CopyError::Unreadable))
}

fn update(original: &[u8], annotations: &[Annotation]) -> Result<Vec<u8>, CopyError> {
    if annotations.is_empty() {
        return Err(CopyError::Nothing);
    }
    // Offsets count from the header: a file with something before it would need them shifted.
    if !original.starts_with(b"%PDF-") {
        return Err(CopyError::Unsupported("it does not begin with a PDF header"));
    }
    let layout = read_layout(original).map_err(|error| match error {
        LayoutError::Encrypted => CopyError::Encrypted,
        LayoutError::Unsupported(why) => CopyError::Unsupported(why),
    })?;
    let pdf = Pdf::new(Arc::new(original.to_vec())).map_err(|error| match error {
        LoadPdfError::Decryption(_) => CopyError::Encrypted,
        LoadPdfError::Invalid => CopyError::Unreadable,
    })?;
    let pages = pdf.pages();
    let incoming: HashSet<&str> = annotations.iter().map(|annotation| annotation.name.as_str()).collect();
    if incoming.len() != annotations.len() {
        return Err(CopyError::Unsupported("two notes have the same id"));
    }
    if annotations
        .iter()
        .any(|annotation| annotation.page == 0 || annotation.page > pages.len())
    {
        return Err(CopyError::Unsupported("a note is on a page the PDF does not have"));
    }

    // What each touched page holds already.
    let mut on_page: BTreeMap<usize, Existing> = BTreeMap::new();
    for annotation in annotations {
        if let std::collections::btree_map::Entry::Vacant(slot) = on_page.entry(annotation.page) {
            slot.insert(existing_on(&pdf, pages[annotation.page - 1].raw(), &incoming)?);
        }
    }

    let fonts = Fonts::system();
    let mut next = layout.size;
    let mut ids: HashMap<&str, (u32, u16)> = HashMap::new();
    for annotation in annotations {
        let id = on_page[&annotation.page]
            .replaced
            .get(annotation.name.as_str())
            .copied()
            .unwrap_or_else(|| {
                next += 1;
                (next - 1, 0)
            });
        ids.insert(annotation.name.as_str(), id);
    }

    let mut objects: Vec<NewObject> = Vec::new();
    let mut added: HashMap<usize, Vec<(u8, u32, u16)>> = HashMap::new();
    for annotation in annotations {
        let (id, generation) = ids[annotation.name.as_str()];
        let page = &pages[annotation.page - 1];
        let page_ref = page
            .raw()
            .obj_id()
            .ok_or(CopyError::Unsupported("a page is not an indirect object"))?;
        let at = to_user(&pdf, annotation.page);
        let [x0, y0, x1, y1] = rect(at, annotation.rect);
        let mut dict = format!(
            "<< /Type /Annot /Subtype /{} /Rect {} /P {} {} R /NM {} /C {} /M ({}) /CreationDate ({}) /F {}",
            annotation.subtype.name(),
            array([x0, y0, x1, y1]),
            page_ref.obj_number,
            page_ref.gen_number,
            text_string(&annotation.name),
            array(annotation.colour.unwrap_or([0.; 3]).map(f64::from)),
            date(annotation.modified),
            date(annotation.created),
            if annotation.hidden { 2 } else { 4 },
        );
        if let Some(contents) = &annotation.contents {
            let _ = write!(dict, " /Contents {}", text_string(contents));
        }
        if !annotation.quads.is_empty() {
            let quads = annotation.quads.iter().flat_map(|[l, t, r, b]| {
                [[*l, *t], [*r, *t], [*l, *b], [*r, *b]].into_iter().flat_map(|corner| {
                    let (x, y) = point(at, corner);
                    [x, y]
                })
            });
            let _ = write!(dict, " /QuadPoints {}", array(quads));
        }
        if !annotation.ink.is_empty() {
            let strokes: Vec<String> = annotation
                .ink
                .iter()
                .map(|stroke| {
                    array(stroke.iter().flat_map(|p| {
                        let (x, y) = point(at, *p);
                        [x, y]
                    }))
                })
                .collect();
            let _ = write!(dict, " /InkList [{}]", strokes.join(" "));
        }
        if let Some(width) = annotation.width {
            let _ = write!(dict, " /BS << /W {} >>", number(f64::from(width)));
        }
        if let Some((parent, parent_generation)) = annotation
            .in_reply_to
            .as_deref()
            .and_then(|name| ids.get(name))
            .copied()
        {
            let _ = write!(dict, " /IRT {parent} {parent_generation} R /RT /Group");
        }
        match annotation.subtype {
            Subtype::FreeText => dict.push_str(" /DA (/Helv 10 Tf 0.067 0.067 0.075 rg) /IT /FreeText"),
            Subtype::Text => dict.push_str(" /Name /Note /Open false"),
            _ => {}
        }
        if let Some(private) = &annotation.private {
            let json = serde_json::to_string(private).map_err(|error| CopyError::Rejected(error.to_string()))?;
            let _ = write!(dict, " /{PRIVATE_KEY} {}", text_string(&json));
        }
        if let Some((content, resources)) = appearance(annotation, at, &fonts) {
            let form = next;
            next += 1;
            let bytes = content.into_bytes();
            objects.push(NewObject {
                number: form,
                generation: 0,
                dict: format!(
                    "<< /Type /XObject /Subtype /Form /BBox {} /Resources {} /Length {} >>",
                    array([x0, y0, x1, y1]),
                    if resources.is_empty() {
                        "<< >>".into()
                    } else {
                        resources
                    },
                    bytes.len()
                ),
                stream: Some(bytes),
            });
            let _ = write!(dict, " /AP << /N {form} 0 R >>");
        }
        dict.push_str(" >>");
        objects.push(NewObject {
            number: id,
            generation,
            dict,
            stream: None,
        });
        // Later in /Annots draws on top: highlights and underlines, then ink on the page, then cards and their ink.
        let rank = match (annotation.subtype, annotation.in_reply_to.is_some()) {
            (Subtype::Highlight | Subtype::Underline, _) => 0,
            (Subtype::Ink, false) => 1,
            _ => 2,
        };
        // One written over is in the page's array already.
        if !on_page[&annotation.page]
            .replaced
            .contains_key(annotation.name.as_str())
        {
            added.entry(annotation.page).or_default().push((rank, id, generation));
        }
    }

    // Each touched page's annotations after the ones it had: in its array when that is an object, else in the page.
    let mut arrays: HashSet<u32> = HashSet::new();
    for (page_number, existing) in &on_page {
        let mut ranked = added.remove(page_number).unwrap_or_default();
        ranked.sort_by_key(|(rank, ..)| *rank);
        let mut items = existing.kept.clone();
        items.extend(ranked.iter().map(|(_, id, generation)| format!("{id} {generation} R")));
        let list = format!("[{}]", items.join(" "));
        if let Some((number, generation)) = existing.array {
            if !arrays.insert(number) {
                return Err(CopyError::Unsupported("two pages share one annotation array"));
            }
            objects.push(NewObject {
                number,
                generation,
                dict: list,
                stream: None,
            });
            continue;
        }
        let raw: &Dict<'_> = pages[page_number - 1].raw();
        let id = raw
            .obj_id()
            .ok_or(CopyError::Unsupported("a page is not an indirect object"))?;
        let body = dict_text_without(raw, &["Annots"]).ok_or(CopyError::Unsupported("a page dictionary is odd"))?;
        let body = body.trim_end_matches(">>").trim_end();
        objects.push(NewObject {
            number: id.obj_number,
            generation: u16::try_from(id.gen_number).map_err(|_| CopyError::Unsupported("a page generation is odd"))?,
            dict: format!("{body} /Annots {list} >>"),
            stream: None,
        });
    }

    let mut out = original.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let mut offsets: Vec<(u32, u16, usize)> = Vec::new();
    for object in &objects {
        offsets.push((object.number, object.generation, out.len()));
        out.extend_from_slice(format!("{} {} obj\n{}\n", object.number, object.generation, object.dict).as_bytes());
        if let Some(stream) = &object.stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    }
    let mut tail = String::new();
    let _ = write!(tail, " /Root ");
    layout.root.write(&mut tail);
    if let Some(info) = &layout.info {
        tail.push_str(" /Info ");
        info.write(&mut tail);
    }
    if let Some(id) = &layout.id {
        tail.push_str(" /ID ");
        id.write(&mut tail);
    }
    let prev = layout.last;
    if layout.stream {
        let xref_id = next;
        next += 1;
        let at = out.len();
        offsets.push((xref_id, 0, at));
        offsets.sort_unstable();
        let mut data = Vec::new();
        for (_, generation, offset) in &offsets {
            let offset = u32::try_from(*offset).map_err(|_| CopyError::Unsupported("it is over 4 GB"))?;
            data.push(1u8);
            data.extend_from_slice(&offset.to_be_bytes());
            data.extend_from_slice(&generation.to_be_bytes());
        }
        let index: Vec<String> = runs(&offsets)
            .iter()
            .map(|run| format!("{} {}", run[0].0, run.len()))
            .collect();
        out.extend_from_slice(
            format!(
                "{xref_id} 0 obj\n<< /Type /XRef /Size {next} /Index [{}] /W [1 4 2] /Prev {prev}{tail} /Length {} >>\nstream\n",
                index.join(" "),
                data.len()
            )
            .as_bytes(),
        );
        out.extend_from_slice(&data);
        out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    } else {
        offsets.sort_unstable();
        let at = out.len();
        let mut table = String::from("xref\n");
        for run in runs(&offsets) {
            let _ = writeln!(table, "{} {}", run[0].0, run.len());
            for (_, generation, offset) in run {
                let _ = writeln!(table, "{offset:010} {generation:05} n ");
            }
        }
        let _ = write!(
            table,
            "trailer\n<< /Size {next} /Prev {prev}{tail} >>\nstartxref\n{at}\n%%EOF\n"
        );
        out.extend_from_slice(table.as_bytes());
    }
    Ok(out)
}

/// `offsets` (sorted by object number) in runs of consecutive numbers: a subsection each.
fn runs(offsets: &[(u32, u16, usize)]) -> Vec<&[(u32, u16, usize)]> {
    let mut out = Vec::new();
    let mut start = 0;
    for n in 1..=offsets.len() {
        if n == offsets.len() || offsets[n].0 != offsets[n - 1].0 + 1 {
            out.push(&offsets[start..n]);
            start = n;
        }
    }
    out
}

/// The check of a copy before it is kept: the original's bytes lead it unchanged, hayro opens it with as many pages,
/// and every annotation written reads back on its page, of its kind.
fn check(original: &[u8], written: &[u8], annotations: &[Annotation]) -> Result<(), CopyError> {
    let reject = |why: &str| CopyError::Rejected(why.to_owned());
    if !written.starts_with(original) {
        return Err(reject("the original's bytes were not kept as they were"));
    }
    let before = Pdf::new(Arc::new(original.to_vec())).map_err(|_| CopyError::Unreadable)?;
    let after = Pdf::new(Arc::new(written.to_vec())).map_err(|_| reject("the copy does not open"))?;
    if before.pages().len() != after.pages().len() {
        return Err(reject("the copy has other pages"));
    }
    let read = read_annotations(written).map_err(|_| reject("the copy's notes do not read"))?;
    let kept: HashMap<&str, (usize, Subtype)> = read
        .iter()
        .map(|annotation| (annotation.name.as_str(), (annotation.page, annotation.subtype)))
        .collect();
    for annotation in annotations {
        if kept.get(annotation.name.as_str()) != Some(&(annotation.page, annotation.subtype)) {
            return Err(reject("a note is missing from the copy"));
        }
    }
    Ok(())
}

/// What a saved copy holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    /// How many annotations it carries from the notes (a note may be several).
    pub annotations: usize,
    /// How many bytes it is bigger than the original.
    pub added: usize,
}

fn same_file(a: &Path, b: &Path) -> bool {
    let canonical = |path: &Path| {
        path.canonicalize().ok().or_else(|| {
            // A file not made yet: its folder, and its name.
            Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?))
        })
    };
    match (canonical(a), canonical(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// Write a copy of the PDF at `source`, whose bytes the reader opened as `opened`, with `annotations`, to `copy`. The
/// original is never written: nothing is made if `copy` is the same file, or if `source` on disk is no longer the
/// bytes opened (size and hash). The new bytes are written beside `copy` and renamed over it only once they pass
/// `write_copy`'s check, so a copy is always whole.
pub fn save_copy(opened: &[u8], source: &Path, copy: &Path, annotations: &[Annotation]) -> Result<Saved, CopyError> {
    if same_file(source, copy) {
        return Err(CopyError::Unsupported("the copy would be written over the original"));
    }
    let disk = std::fs::read(source).map_err(|error| CopyError::Disk(error.to_string()))?;
    if key_of(&disk) != key_of(opened) {
        return Err(CopyError::Changed);
    }
    drop(disk);
    let written = write_copy(opened, annotations)?;
    let folder = copy
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let disk = |error: std::io::Error| CopyError::Disk(error.to_string());
    let mut staged = tempfile::Builder::new()
        .prefix(".copy-with-notes-")
        .suffix(".tmp")
        .tempfile_in(folder)
        .map_err(disk)?;
    std::io::Write::write_all(&mut staged, &written).map_err(disk)?;
    // The staged file is private to its maker: the copy takes the original's access instead.
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(source) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(
            staged.path(),
            std::fs::Permissions::from_mode(meta.permissions().mode() & 0o777 | 0o600),
        );
    }
    staged.as_file().sync_all().map_err(disk)?;
    staged.persist(copy).map_err(|error| disk(error.error))?;
    Ok(Saved {
        path: copy.to_path_buf(),
        annotations: annotations.len(),
        added: written.len() - opened.len(),
    })
}

/// Every annotation of `bytes` in the reader's terms, read back with hayro, the replied-to by their `/NM`.
pub fn read_annotations(bytes: &[u8]) -> Result<Vec<Annotation>, String> {
    read_marks(bytes).map(|(annotations, _)| annotations)
}

/// As `read_annotations`, and how many annotations of a kind notes never use (a square, a stamp, a line, a squiggle…)
/// it passed over. Links, pop-ups and form fields are not marks and are not counted.
pub fn read_marks(bytes: &[u8]) -> Result<(Vec<Annotation>, usize), String> {
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).map_err(|_| "unreadable".to_string())?;
    let mut found: Vec<(Option<u32>, Option<u32>, Annotation)> = Vec::new();
    let mut other = 0;
    for (n, page) in pdf.pages().iter().enumerate() {
        let back = page.initial_transform(true).to_kurbo();
        let Some(annots) = page.raw().get::<Array<'_>>(b"Annots") else {
            continue;
        };
        for dict in annots.iter::<Dict<'_>>() {
            let subtype = match dict
                .get::<Name<'_>>(b"Subtype")
                .map(|n| n.as_str().to_owned())
                .as_deref()
            {
                Some("Text") => Subtype::Text,
                Some("FreeText") => Subtype::FreeText,
                Some("Ink") => Subtype::Ink,
                Some("Highlight") => Subtype::Highlight,
                Some("Underline") => Subtype::Underline,
                Some("Link" | "Popup" | "Widget") | None => continue,
                Some(_) => {
                    other += 1;
                    continue;
                }
            };
            let to_reader = |x: f32, y: f32| {
                let p = back * Point::new(f64::from(x), f64::from(y));
                [p.x as f32, p.y as f32]
            };
            let corners = |l: f32, b: f32, r: f32, t: f32| {
                let [x0, y0] = to_reader(l, t);
                let [x1, y1] = to_reader(r, b);
                [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
            };
            let [l, b, r, t] = dict.get::<[f32; 4]>(b"Rect").unwrap_or_default();
            let string = |key: &[u8]| {
                dict.get::<hayro::hayro_syntax::object::String<'_>>(key)
                    .map(|s| decode_text(s.as_bytes()))
            };
            let quads: Vec<f32> = dict.get::<Vec<f32>>(b"QuadPoints").unwrap_or_default();
            let quads = quads
                .chunks(8)
                .filter(|q| q.len() == 8)
                .map(|q| {
                    let pts: Vec<[f32; 2]> = q.chunks(2).map(|p| to_reader(p[0], p[1])).collect();
                    let xs = pts.iter().map(|p| p[0]);
                    let ys = pts.iter().map(|p| p[1]);
                    [
                        xs.clone().fold(f32::MAX, f32::min),
                        ys.clone().fold(f32::MAX, f32::min),
                        xs.fold(f32::MIN, f32::max),
                        ys.fold(f32::MIN, f32::max),
                    ]
                })
                .collect();
            let ink = dict
                .get::<Array<'_>>(b"InkList")
                .map(|list| {
                    list.iter::<Vec<f32>>()
                        .map(|stroke| {
                            stroke
                                .chunks(2)
                                .filter(|p| p.len() == 2)
                                .map(|p| to_reader(p[0], p[1]))
                                .collect()
                        })
                        .collect()
                })
                .unwrap_or_default();
            let private = string(PRIVATE_KEY.as_bytes()).and_then(|json| serde_json::from_str::<Private>(&json).ok());
            let annotation = Annotation {
                page: n + 1,
                subtype,
                rect: corners(l, b, r, t),
                name: string(b"NM").unwrap_or_default(),
                contents: string(b"Contents"),
                colour: dict.get::<[f32; 3]>(b"C"),
                quads,
                ink,
                width: dict.get::<Dict<'_>>(b"BS").and_then(|bs| bs.get::<f32>(b"W")),
                in_reply_to: None,
                created: string(b"CreationDate").map_or(0, |d| parse_date(&d)),
                modified: string(b"M").map_or(0, |d| parse_date(&d)),
                hidden: dict.get::<u32>(b"F").is_some_and(|f| f & 2 != 0),
                private,
            };
            let own = dict.obj_id().map(|id| id.obj_number);
            let parent = dict.get_ref(b"IRT").map(|at| at.obj_number);
            found.push((own, parent, annotation));
        }
    }
    let names: HashMap<u32, String> = found
        .iter()
        .filter_map(|(own, _, annotation)| Some(((*own)?, annotation.name.clone())))
        .collect();
    let annotations = found
        .into_iter()
        .map(|(_, parent, mut annotation)| {
            annotation.in_reply_to = parent.and_then(|id| names.get(&id).cloned());
            annotation
        })
        .collect();
    Ok((annotations, other))
}

#[cfg(test)]
#[path = "pdf_export_tests.rs"]
pub(crate) mod tests;
