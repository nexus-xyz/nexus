//! Prototype, not for merging: write notes into a copy of a PDF as standard annotations, by an incremental update
//! (ISO 32000-2 §7.5.6): the original bytes stay as they are, and after them come the annotation objects, each touched
//! page again with its `/Annots`, and a cross-reference section whose `/Prev` points at the original's (a table, or a
//! cross-reference stream when the original ends with one). Hand-written objects, read back with hayro. Every card,
//! highlight, underline and ink stroke gets its own appearance stream, so viewers draw them as the reader does.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_interpret::kurbo::{Affine, Point};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object};

use crate::pdf_notes::{Annotation, PRIVATE_KEY, Private, Subtype};

fn number(value: f64) -> String {
    let value = if value.abs() < 1e-6 { 0. } else { value };
    let text = format!("{:.4}", value);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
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
fn ansi_literal(text: &str) -> String {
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

/// An object read by hayro, written again: references and nested containers as their raw bytes.
fn value(object: &MaybeRef<Object<'_>>) -> String {
    match object {
        MaybeRef::Ref(at) => format!("{} {} R", at.obj_number, at.gen_number),
        MaybeRef::NotRef(object) => match object {
            Object::Null(_) => "null".into(),
            Object::Boolean(b) => b.to_string(),
            Object::Number(n) => number(n.as_f64()),
            Object::String(s) => {
                let mut out = String::from("<");
                for b in s.as_bytes() {
                    let _ = write!(out, "{b:02X}");
                }
                out + ">"
            }
            Object::Name(n) => name(n.as_str().as_bytes()),
            Object::Dict(d) => dict_text(d),
            Object::Array(a) => format!(
                "[{}]",
                a.raw_iter().map(|item| value(&item)).collect::<Vec<_>>().join(" ")
            ),
            Object::Stream(_) => "null".into(),
        },
    }
}

/// A dictionary read by hayro, written again entry by entry.
fn dict_text(dict: &Dict<'_>) -> String {
    let entries: Vec<String> = dict
        .entries()
        .map(|(key, entry)| format!("{} {}", name(key.as_str().as_bytes()), value(&entry)))
        .collect();
    format!("<< {} >>", entries.join(" "))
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
fn appearance(annotation: &Annotation, at: Affine) -> Option<(String, String)> {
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
            resources = "<< /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >>".into();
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

/// A copy of `original` with `annotations` added, by an incremental update.
pub fn write_copy(original: &[u8], annotations: &[Annotation]) -> Result<Vec<u8>, String> {
    let pdf = Pdf::new(Arc::new(original.to_vec())).map_err(|_| "unreadable".to_string())?;
    let tail = &original[original.len().saturating_sub(4096)..];
    let tail_text = String::from_utf8_lossy(tail);
    let prev: usize = tail_text
        .rfind("startxref")
        .and_then(|at| tail_text[at + 9..].split_whitespace().next()?.parse().ok())
        .ok_or("no startxref")?;
    let whole = String::from_utf8_lossy(original);
    let last_number = |key: &str| -> Option<String> {
        let at = whole.rfind(key)?;
        Some(
            whole[at + key.len()..]
                .split(|c: char| c == '/' || c == '>')
                .next()?
                .trim()
                .to_owned(),
        )
    };
    // A linearized file has two trailers: new objects take numbers past the larger /Size.
    let size: u32 = whole
        .match_indices("/Size")
        .filter_map(|(at, key)| {
            let rest = &whole[at + key.len()..];
            rest.split(|c: char| c == '/' || c == '>')
                .next()?
                .trim()
                .parse::<u32>()
                .ok()
        })
        .max()
        .ok_or("no /Size")?;
    let root = last_number("/Root").ok_or("no /Root")?;
    // The original ends with a cross-reference stream: the update writes one too.
    let stream_xref = !original[prev..].starts_with(b"xref");

    let mut next = size;
    let mut objects: Vec<(u32, String, Option<Vec<u8>>)> = Vec::new();
    let mut ids: HashMap<&str, u32> = HashMap::new();
    for annotation in annotations {
        ids.insert(annotation.name.as_str(), next);
        next += 1;
    }
    let mut per_page: HashMap<usize, Vec<(u8, u32)>> = HashMap::new();
    for annotation in annotations {
        let id = ids[annotation.name.as_str()];
        let page = &pdf.pages()[annotation.page - 1];
        let page_ref = page.raw().obj_id().ok_or("a page is not an indirect object")?;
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
        if let Some(parent) = annotation.in_reply_to.as_deref().and_then(|name| ids.get(name)) {
            let _ = write!(dict, " /IRT {parent} 0 R /RT /Group");
        }
        match annotation.subtype {
            Subtype::FreeText => dict.push_str(" /DA (/Helv 10 Tf 0.067 0.067 0.075 rg) /IT /FreeText"),
            Subtype::Text => dict.push_str(" /Name /Note /Open false"),
            _ => {}
        }
        if let Some(private) = &annotation.private {
            let json = serde_json::to_string(private).map_err(|error| error.to_string())?;
            let _ = write!(dict, " /{PRIVATE_KEY} {}", text_string(&json));
        }
        if let Some((content, resources)) = appearance(annotation, at) {
            let form = next;
            next += 1;
            let bytes = content.into_bytes();
            objects.push((
                form,
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox {} /Resources {} /Length {} >>",
                    array([x0, y0, x1, y1]),
                    if resources.is_empty() {
                        "<< >>".into()
                    } else {
                        resources
                    },
                    bytes.len()
                ),
                Some(bytes),
            ));
            let _ = write!(dict, " /AP << /N {form} 0 R >>");
        }
        dict.push_str(" >>");
        objects.push((id, dict, None));
        // Later in /Annots draws on top: highlights and underlines, then ink on the page, then cards and their ink.
        let rank = match (annotation.subtype, annotation.in_reply_to.is_some()) {
            (Subtype::Highlight | Subtype::Underline, _) => 0,
            (Subtype::Ink, false) => 1,
            _ => 2,
        };
        per_page.entry(annotation.page).or_default().push((rank, id));
    }
    // Each touched page again, its annotations after the ones it had.
    let mut pages: Vec<usize> = per_page.keys().copied().collect();
    pages.sort_unstable();
    for number_of in pages {
        let page = &pdf.pages()[number_of - 1];
        let raw: &Dict<'_> = page.raw();
        let id = raw.obj_id().ok_or("a page is not an indirect object")?;
        let mut dict = String::from("<<");
        for (key, entry) in raw.entries() {
            if key.as_str() == "Annots" {
                continue;
            }
            let _ = write!(dict, " {} {}", name(key.as_str().as_bytes()), value(&entry));
        }
        let had = raw
            .get::<Array<'_>>(b"Annots")
            .map(|kept| kept.raw_iter().map(|item| value(&item)).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let mut ranked = per_page[&number_of].clone();
        ranked.sort_by_key(|(rank, _)| *rank);
        let added: Vec<String> = ranked.iter().map(|(_, id)| format!("{id} 0 R")).collect();
        let _ = write!(dict, " /Annots [{had} {}] >>", added.join(" "));
        if id.gen_number != 0 {
            return Err("a page with a generation number".into());
        }
        objects.push((id.obj_number, dict, None));
    }

    let mut out = original.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    for (id, dict, stream) in &objects {
        offsets.push((*id, out.len()));
        out.extend_from_slice(format!("{id} 0 obj\n{dict}\n").as_bytes());
        if let Some(stream) = stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    }
    offsets.sort_unstable();
    if stream_xref {
        let xref_id = next;
        next += 1;
        let at = out.len();
        offsets.push((xref_id, at));
        let mut data = Vec::new();
        for (_, offset) in &offsets {
            data.push(1u8);
            data.extend_from_slice(&(*offset as u32).to_be_bytes());
            data.extend_from_slice(&[0, 0]);
        }
        let index: Vec<String> = offsets.iter().map(|(id, _)| format!("{id} 1")).collect();
        out.extend_from_slice(
            format!(
                "{xref_id} 0 obj\n<< /Type /XRef /Size {next} /Index [{}] /W [1 4 2] /Prev {prev} /Root {root} /Length {} >>\nstream\n",
                index.join(" "),
                data.len()
            )
            .as_bytes(),
        );
        out.extend_from_slice(&data);
        out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    } else {
        let at = out.len();
        let mut table = String::from("xref\n");
        for (id, offset) in &offsets {
            let _ = write!(table, "{id} 1\n{offset:010} 00000 n \n");
        }
        let _ = write!(
            table,
            "trailer\n<< /Size {next} /Prev {prev} /Root {root} >>\nstartxref\n{at}\n%%EOF\n"
        );
        out.extend_from_slice(table.as_bytes());
    }
    Ok(out)
}

/// Every annotation of `bytes` in the reader's terms, read back with hayro, the replied-to by their `/NM`.
pub fn read_annotations(bytes: &[u8]) -> Result<Vec<Annotation>, String> {
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).map_err(|_| "unreadable".to_string())?;
    let mut found: Vec<(Option<u32>, Option<u32>, Annotation)> = Vec::new();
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
                _ => continue,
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
                        .map(|stroke| stroke.chunks(2).map(|p| to_reader(p[0], p[1])).collect())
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
    Ok(found
        .into_iter()
        .map(|(_, parent, mut annotation)| {
            annotation.in_reply_to = parent.and_then(|id| names.get(&id).cloned());
            annotation
        })
        .collect())
}

#[cfg(test)]
#[path = "pdf_export_tests.rs"]
mod tests;
