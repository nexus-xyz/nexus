//! The corpus runner's checks of the document's parts: labels, outline, links, save, import, tiles, zoom and theme.

use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_interpret::kurbo::Point;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, MaybeRef};

use super::checks_text::{edge_band, plain_line, prose, trials, words};
use super::truth::{self, PageTruth, Word};
use super::{Ctx, Outcome, fail, pass, pixels, skip};
use crate::pdf_engine::{Key, TILE, TileKey, capped_bucket, page_pixels};
use crate::pdf_export::{CopyError, dict_text_without, read_annotations, save_copy, value};
use crate::pdf_export_syntax::read_layout;
use crate::pdf_find::fold;
use crate::pdf_import::{bring_in, scan};
use crate::pdf_notes::Kind;
use crate::pdf_theme::Theme;

pub(super) fn labels(ctx: &Ctx) -> Outcome {
    if !ctx.qpdf {
        return skip("qpdf is not installed");
    }
    let Some(json) = truth::qpdf_json(&ctx.path, &["pagelabels"]) else {
        return skip("qpdf could not read the file");
    };
    let n = ctx.pages();
    let Some(expected) = truth::expected_labels(&json, n) else {
        let shown = (1..=n)
            .filter(|page| ctx.opened.labels.printed(*page).is_some())
            .count();
        return if shown == 0 {
            printed_numbers(ctx)
        } else {
            fail(format!(
                "the PDF has no usable /PageLabels but the reader shows {shown} labels"
            ))
        };
    };
    let mut wrong: Vec<String> = Vec::new();
    let mut count = 0;
    for (page, want) in (1..=n).zip(&expected) {
        let got = ctx.opened.labels.printed(page).unwrap_or_default();
        if got != want.as_str() {
            count += 1;
            if wrong.len() < 3 {
                wrong.push(format!("p.{page} shows {got:?}, the PDF says {want:?}"));
            }
        }
    }
    // Typing a label goes to the first page that has it.
    let mut typed = 0;
    for page in (1..=n).step_by((n / 12).max(1)) {
        let label = &expected[page - 1];
        if label.is_empty() {
            continue;
        }
        let first = expected
            .iter()
            .position(|other| other == label)
            .map_or(page, |at| at + 1);
        if ctx.opened.labels.resolve(label) != Some(first) {
            count += 1;
            wrong.push(format!("typing {label:?} does not go to page {first}"));
        }
        typed += 1;
    }
    let distinct = expected.iter().collect::<std::collections::HashSet<_>>().len();
    if count == 0 {
        pass(format!(
            "all {n} labels match the PDF's own ({distinct} distinct); {typed} typed labels resolve"
        ))
    } else {
        fail(format!("{count} wrong: {}", wrong.join(" | ")))
    }
}

/// The page number a page prints in its top or bottom tenth, by poppler: a line there that starts or ends with a word of
/// one to four digits.
fn printed_number(truth: &PageTruth) -> Option<usize> {
    for line in truth.lines() {
        let middle = (line.rect[1] + line.rect[3]) / 2.;
        let edge = edge_band(truth.size.1);
        if middle > edge && middle < truth.size.1 - edge {
            continue;
        }
        for word in [line.words.first(), line.words.last()].into_iter().flatten() {
            if (1..=4).contains(&word.text.len()) && word.text.chars().all(|c| c.is_ascii_digit()) {
                return word.text.parse().ok();
            }
        }
    }
    None
}

/// A PDF with no `/PageLabels`: if the pages print their own numbers at a steady offset from the PDF's (page 300
/// prints 292), the reader should show them; one that shows none leaves "go to page 292" with nothing to find.
fn printed_numbers(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("the PDF has no /PageLabels, and pdftotext is not installed to read its printed numbers");
    }
    let found: Vec<(usize, usize)> = ctx
        .sample()
        .iter()
        .filter_map(|&page| {
            let truth = ctx.truth(page)?;
            Some((page, printed_number(&truth)?))
        })
        .collect();
    let mut offsets: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for &(page, number) in &found {
        *offsets.entry(page as i64 - number as i64).or_default() += 1;
    }
    let Some((&offset, &agree)) = offsets.iter().max_by_key(|(_, count)| **count) else {
        return skip("the PDF has no /PageLabels and prints no page numbers that poppler finds");
    };
    if found.len() < 4 || agree * 10 < found.len() * 6 {
        return skip(format!(
            "the PDF has no /PageLabels; {} sampled pages print a number but not at one steady offset",
            found.len()
        ));
    }
    let wrong: Vec<String> = found
        .iter()
        .filter(|&&(page, number)| page as i64 - number as i64 == offset)
        .filter(|&&(page, number)| ctx.opened.labels.printed(page) != Some(number.to_string().as_str()))
        .take(3)
        .map(|&(page, number)| {
            format!(
                "p.{page} prints {number}, the reader shows {:?}",
                ctx.opened.labels.printed(page)
            )
        })
        .collect();
    let detail = format!(
        "no /PageLabels; {agree} of {} sampled pages print their number at an offset of {offset} (p.{} prints {})",
        found.len(),
        found[0].0,
        found[0].1
    );
    if wrong.is_empty() {
        pass(format!("{detail}; the reader shows them"))
    } else {
        fail(format!(
            "{detail}, but the reader does not show them: {}",
            wrong.join(" | ")
        ))
    }
}

pub(super) fn outline(ctx: &Ctx) -> Outcome {
    if !ctx.qpdf {
        return skip("qpdf is not installed");
    }
    let Some(json) = truth::qpdf_json(&ctx.path, &["outlines"]) else {
        return skip("qpdf could not read the file");
    };
    let expected = truth::expected_outline(&json);
    let ours = ctx.opened.outline.entries();
    if expected.is_empty() {
        return if ours.is_empty() {
            skip("the PDF has no outline, and the sidebar shows none")
        } else {
            fail(format!(
                "the PDF has no outline but the sidebar lists {} entries",
                ours.len()
            ))
        };
    }
    let (mut at, mut lost, mut wrong, mut examples) = (0, 0, 0, Vec::new());
    for entry in ours {
        let title = plain_line(&entry.title);
        match expected[at..].iter().position(|item| plain_line(&item.title) == title) {
            None => {
                lost += 1;
                if examples.len() < 3 {
                    examples.push(format!("{:?} is not in the PDF's outline", entry.title));
                }
            }
            Some(found) => {
                let item = &expected[at + found];
                at += found + 1;
                if let (Some(page), Some(to)) = (item.page, entry.to) {
                    if page != to.page {
                        wrong += 1;
                        if examples.len() < 3 {
                            examples.push(format!(
                                "{:?} goes to p.{}, the PDF says p.{page}",
                                entry.title, to.page
                            ));
                        }
                    }
                }
            }
        }
    }
    let with_page = expected.iter().filter(|item| item.page.is_some()).count();
    let detail = format!(
        "{} entries in the sidebar, {} in the PDF ({with_page} with a page)",
        ours.len(),
        expected.len()
    );
    if lost == 0 && wrong == 0 && ours.len() * 100 >= with_page * 98 {
        pass(format!("{detail}; titles and pages match"))
    } else {
        fail(format!(
            "{detail}; {lost} not in the PDF, {wrong} on the wrong page: {}",
            examples.join(" | ")
        ))
    }
}

/// What a link's words call it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Label {
    Figure,
    Table,
    Heading(&'static str),
    Statement(&'static str),
    Equation,
}

fn label_of(word: &str) -> Option<Label> {
    let plain = fold(word);
    Some(match plain.trim_end_matches('.') {
        "figure" | "fig" => Label::Figure,
        "table" => Label::Table,
        "section" | "sec" => Label::Heading("section"),
        "chapter" => Label::Heading("chapter"),
        "appendix" => Label::Heading("appendix"),
        "theorem" => Label::Statement("theorem"),
        "lemma" => Label::Statement("lemma"),
        "proposition" => Label::Statement("proposition"),
        "corollary" => Label::Statement("corollary"),
        "definition" => Label::Statement("definition"),
        "algorithm" => Label::Statement("algorithm"),
        "equation" | "eq" | "eqn" => Label::Equation,
        _ => return None,
    })
}

/// A reference's number as printed ("3.2", "A.1", "(5)"): digits and dots, maybe a letter first or last.
fn number_of(text: &str) -> Option<String> {
    let number = text.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ';' | ':' | '.' | '[' | ']'));
    let ok = !number.is_empty()
        && number.chars().count() <= 8
        && number.chars().any(|c| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        && number.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase());
    ok.then(|| number.to_owned())
}

/// Whether a line opens a figure's or table's caption: "Figure 3." or "Table 2:" (a number that ends in a colon or a
/// full stop), as a body line that starts with "Figure 3 shows" does not.
fn is_caption(line: &super::truth::Line) -> bool {
    let first = line
        .words
        .first()
        .map(|word| fold(&word.text).trim_end_matches('.').to_owned());
    let second = line.words.get(1).map(|word| fold(&word.text));
    matches!(first.as_deref(), Some("figure" | "fig" | "table"))
        && second.is_some_and(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.ends_with([':', '.']))
}

fn on_line(truth: &PageTruth, rect: [f32; 4]) -> (Vec<&Word>, Option<&Word>) {
    let mut inside = Vec::new();
    let mut before: Option<&Word> = None;
    for word in truth.blocks.iter().flat_map(|block| block.words()) {
        let middle = ((word.rect[0] + word.rect[2]) / 2., (word.rect[1] + word.rect[3]) / 2.);
        if middle.0 >= rect[0] - 1. && middle.0 <= rect[2] + 1. && middle.1 >= rect[1] - 1. && middle.1 <= rect[3] + 1.
        {
            inside.push(word);
        } else {
            let across = word.rect[3].min(rect[3]) - word.rect[1].max(rect[1]);
            if word.rect[2] <= rect[0] + 3. && word.rect[0] > rect[0] - 90. && across >= 0.5 * (rect[3] - rect[1]) {
                before = match before {
                    Some(old) if old.rect[2] >= word.rect[2] => Some(old),
                    _ => Some(word),
                };
            }
        }
    }
    (inside, before)
}

// A section link can land above a later figure. Ignore prose in the other column.
fn prose_between(target: &PageTruth, lands: f32, caption: &truth::Line) -> bool {
    let [left, top, right, _] = caption.rect;
    target
        .lines()
        .filter(|line| {
            let [l, y, r, _] = line.rect;
            y > lands + 2.
                && y < top
                && line.words.len() >= 6
                && right.min(r) - left.max(l) >= 0.5 * (right - left).min(r - l)
        })
        .nth(1)
        .is_some()
}

pub(super) fn links(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let (mut internal, mut testable, mut landed, mut bands, mut covered) = (0, 0, 0, 0, 0);
    let mut bad: Vec<String> = Vec::new();
    let mut seen: Vec<(usize, String)> = Vec::new();
    let (mut band_seen, mut band_tests): (Vec<(usize, i32)>, usize) = (Vec::new(), 0);
    for &page in ctx.sample() {
        let Some(truth) = ctx.truth(page) else { continue };
        let text = ctx.text(page - 1);
        for link in &text.links {
            let crate::pdf::LinkTarget::Page(to) = link.target else {
                continue;
            };
            internal += 1;
            if to < 1 || to > ctx.pages() {
                bad.push(format!("p.{page}: a link goes to page {to}, which the PDF lacks"));
                continue;
            }
            // Where the link lands: the caption of a figure or table at the landing, whatever the link says. A figure's
            // anchor sits above its drawing (the caption up to 450 points below it), a table's at its caption.
            if band_tests < 80
                && let (Some(target), Some(lands)) = (ctx.truth(to), link.lands)
            {
                let caption = target
                    .lines()
                    .filter(|line| is_caption(line) && line.rect[1] >= lands - 30. && line.rect[1] <= lands + 450.)
                    .min_by(|a, b| (a.rect[1] - lands).abs().total_cmp(&(b.rect[1] - lands).abs()));
                if let Some(caption) = caption
                    && !band_seen.contains(&(to, caption.rect[1] as i32))
                    && !prose_between(&target, lands, caption)
                {
                    band_seen.push((to, caption.rect[1] as i32));
                    band_tests += 1;
                    bands += 1;
                    let shown = ctx.text(to - 1);
                    let band =
                        crate::pdf_preview::band(ctx.opened.sizes[to - 1], link.lands, &shown.glyphs, &shown.ink);
                    if band[1] <= caption.rect[1] + 2. && band[3] >= caption.rect[3] - 2. {
                        covered += 1;
                    } else if bad.len() < 4 {
                        bad.push(format!(
                            "p.{to}: the preview band {band:.0?} misses the caption at y {:.0} (the link lands at {lands:.0})",
                            caption.rect[1]
                        ));
                    }
                }
            }
            let (inside, before) = on_line(&truth, link.rect);
            let (Some(before), Some(number)) = (
                before,
                number_of(
                    &inside
                        .iter()
                        .map(|word| word.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
            ) else {
                continue;
            };
            let Some(label) = label_of(&before.text) else { continue };
            if seen.contains(&(to, number.clone())) || testable >= 60 {
                continue;
            }
            seen.push((to, number.clone()));
            let Some(target) = ctx.truth(to) else { continue };
            testable += 1;
            let plain = plain_line(&target.plain);
            let found = match label {
                Label::Figure => ["figure", "fig.", "fig"]
                    .iter()
                    .any(|name| plain.contains(&format!("{name} {number}"))),
                Label::Table => plain.contains(&format!("table {number}")),
                Label::Heading(name) => {
                    plain.contains(&format!("{name} {number}"))
                        || target.lines().any(|line| {
                            line.words
                                .first()
                                .is_some_and(|word| word.text.trim_end_matches('.') == number)
                        })
                }
                Label::Statement(name) => plain.contains(&format!("{name} {number}")),
                Label::Equation => plain.contains(&format!("({number})")),
            };
            if found {
                landed += 1;
            } else if bad.len() < 4 {
                bad.push(format!(
                    "p.{page}: {:?} {number} goes to p.{to}, which does not say it",
                    before.text
                ));
            }
        }
    }
    if internal == 0 {
        return skip("no internal links on the sampled pages");
    }
    if testable == 0 && bands == 0 {
        return skip(format!(
            "{internal} internal links, none named by a Figure, Table, Section or similar word and none landing at a caption to check"
        ));
    }
    let detail = format!(
        "{internal} internal links, {landed} of {testable} named ones land on a page that says so; {covered} of {bands} caption bands (found by where the links land) cover their caption"
    );
    if landed * 10 >= testable * 9 && covered * 10 >= bands * 9 && !bad.iter().any(|why| why.contains("lacks")) {
        pass(detail)
    } else {
        fail(format!("{detail}; {}", bad.join(" | ")))
    }
}

fn qpdf_check(path: &std::path::Path) -> Option<i32> {
    Command::new("qpdf")
        .arg("--check")
        .arg(path)
        .output()
        .ok()?
        .status
        .code()
}

pub(super) fn save(ctx: &Ctx) -> Outcome {
    if !ctx.qpdf {
        return skip("qpdf is not installed");
    }
    let Ok(folder) = tempfile::tempdir() else {
        return fail("no temporary folder");
    };
    let (source, copy) = (folder.path().join("source.pdf"), folder.path().join("copy.pdf"));
    if std::fs::write(&source, &*ctx.bytes).is_err() {
        return fail("could not write the temporary source");
    }
    let page = ctx.sample().first().copied().unwrap_or(1);
    let words = "A note from the corpus runner.";
    let marks = crate::pdf_export::tests::a_card(page, words);
    let saved = match save_copy(&ctx.bytes, &source, &copy, &marks) {
        Ok(saved) => saved,
        Err(CopyError::Encrypted) => return skip("the PDF is encrypted, which a copy with notes refuses"),
        Err(error) => return fail(format!("the copy was refused: {error}")),
    };
    let mut why = Vec::new();
    let (before, after) = (qpdf_check(&source), qpdf_check(&copy));
    match (before, after) {
        (_, Some(0)) => {}
        (Some(3), Some(3)) => {}
        (before, after) => why.push(format!(
            "qpdf --check says {after:?} of the copy (of the original: {before:?})"
        )),
    }
    let written = std::fs::read(&copy).unwrap_or_default();
    match hayro::hayro_syntax::Pdf::new(Arc::new(written.clone())) {
        Ok(pdf) if pdf.pages().len() == ctx.pages() => {}
        Ok(pdf) => why.push(format!(
            "the copy has {} pages, the original {}",
            pdf.pages().len(),
            ctx.pages()
        )),
        Err(_) => why.push("the copy does not open".into()),
    }
    match read_annotations(&written) {
        Ok(back)
            if back
                .iter()
                .any(|mark| mark.page == page && mark.contents.as_deref() == Some(words)) => {}
        Ok(back) => why.push(format!("the note is not in the copy ({} annotations)", back.len())),
        Err(error) => why.push(format!("the copy's annotations do not read: {error}")),
    }
    if std::fs::read(&source).ok().as_deref() != Some(ctx.bytes.as_slice()) {
        why.push("the original changed".into());
    }
    if why.is_empty() {
        pass(format!(
            "a copy with a note on p.{page} passes qpdf --check, reopens with the note, +{} bytes",
            saved.added
        ))
    } else {
        fail(why.join("; "))
    }
}

/// `bytes` (a PDF with a plain cross-reference table) with `annotations` (dictionaries) added to page `page` by an
/// incremental update written by hand, as another app would: new objects, the page again with the old and new
/// references (the old ones whether its `/Annots` was a direct array or an object of its own), a cross-reference
/// table with `/Prev`.
fn foreign_update(bytes: &[u8], page: usize, annotations: &[String]) -> Result<Vec<u8>, String> {
    use std::fmt::Write as _;
    let layout = read_layout(bytes).map_err(|_| "no readable layout".to_string())?;
    if layout.stream {
        return Err("a cross-reference stream".into());
    }
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).map_err(|_| "unreadable".to_string())?;
    let raw = pdf.pages().get(page - 1).ok_or("no such page")?.raw();
    let id = raw.obj_id().ok_or("a page that is not an object")?;
    let mut items: Vec<String> = match raw.get_raw::<Array<'_>>(b"Annots") {
        Some(MaybeRef::NotRef(list)) => list.raw_iter().filter_map(|item| value(&item)).collect(),
        Some(MaybeRef::Ref(_)) => raw
            .get::<Array<'_>>(b"Annots")
            .map(|list| list.raw_iter().filter_map(|item| value(&item)).collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let first = layout.size;
    items.extend((0..annotations.len() as u32).map(|n| format!("{} 0 R", first + n)));
    let body = dict_text_without(raw, &["Annots"]).ok_or("an unreadable page dictionary")?;
    let body = body.trim_end_matches(">>").trim_end();
    let mut out = bytes.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let at = |out: &mut Vec<u8>, number: u32, dict: String| {
        let offset = out.len();
        out.extend_from_slice(format!("{number} 0 obj\n{dict}\nendobj\n").as_bytes());
        offset
    };
    let page_at = at(
        &mut out,
        id.obj_number,
        format!("{body} /Annots [{}] >>", items.join(" ")),
    );
    let new_at: Vec<usize> = annotations
        .iter()
        .enumerate()
        .map(|(n, dict)| at(&mut out, first + n as u32, dict.clone()))
        .collect();
    let table_at = out.len();
    let mut table = format!(
        "xref\n{} 1\n{page_at:010} 00000 n \n{first} {}\n",
        id.obj_number,
        new_at.len()
    );
    for offset in new_at {
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let mut root = String::new();
    layout.root.write(&mut root);
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Prev {} /Root {root} >>\nstartxref\n{table_at}\n%%EOF\n",
        first + annotations.len() as u32,
        layout.last
    );
    out.extend_from_slice(table.as_bytes());
    Ok(out)
}

/// A highlight over `rect` (`[left, top, right, bottom]` in points from the page's top left) as another app writes it,
/// in the page's own user space, whatever its size, crop box and rotation.
fn highlight(ctx: &Ctx, page: usize, rect: [f32; 4]) -> String {
    let back = ctx.pdf.pages()[page - 1].initial_transform(true).to_kurbo().inverse();
    let a = back * Point::new(f64::from(rect[0]), f64::from(rect[1]));
    let b = back * Point::new(f64::from(rect[2]), f64::from(rect[3]));
    let (l, r, bottom, top) = (a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
    format!(
        "<< /Type /Annot /Subtype /Highlight /Rect [{l} {bottom} {r} {top}] /QuadPoints [{l} {top} {r} {top} {l} {bottom} {r} {bottom}] /C [1 1 0] /F 4 >>"
    )
}

pub(super) fn import(ctx: &Ctx) -> Outcome {
    if !ctx.qpdf || !ctx.poppler {
        return skip("qpdf and pdftotext are needed");
    }
    let Ok(folder) = tempfile::tempdir() else {
        return fail("no temporary folder");
    };
    let (source, plain) = (folder.path().join("source.pdf"), folder.path().join("plain.pdf"));
    if std::fs::write(&source, &*ctx.bytes).is_err() {
        return fail("could not write the temporary source");
    }
    // Another app's update is a plain cross-reference table: rewrite the file that way first.
    let table = Command::new("qpdf")
        .args(["--object-streams=disable"])
        .arg(&source)
        .arg(&plain)
        .output()
        .ok()
        .and_then(|out| matches!(out.status.code(), Some(0 | 3)).then_some(()))
        .and_then(|()| std::fs::read(&plain).ok());
    let Some(table) = table else {
        return skip("qpdf could not rewrite the file with a plain cross-reference table");
    };
    let mut tried = Vec::new();
    for trial in trials(ctx, 6) {
        let Some(word) = trial.block.lines.get(trial.block.lines.len() / 2).and_then(|line| {
            line.words
                .iter()
                .find(|word| word.text.chars().count() >= 6 && word.text.chars().all(char::is_alphabetic))
        }) else {
            continue;
        };
        let line = highlight(ctx, trial.page, word.rect);
        let page = trial.page;
        if tried
            .iter()
            .any(|tried: &String| tried.starts_with(&format!("p.{page} ")))
        {
            continue;
        }
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            foreign_update(&table, page, std::slice::from_ref(&line))
        }));
        let marked = match made {
            Ok(Ok(marked)) => marked,
            Ok(Err(why)) => {
                tried.push(format!("p.{page} cannot take the update ({why})"));
                if tried.len() >= 3 {
                    break;
                }
                continue;
            }
            Err(_) => {
                tried.push(format!("p.{page} panicked while writing the update"));
                if tried.len() >= 3 {
                    break;
                }
                continue;
            }
        };
        let found = match scan(&marked) {
            Ok(found) => found,
            Err(error) => return fail(format!("the offer cannot scan the file: {error}")),
        };
        let Some(mark) = found.marks.iter().find(|mark| {
            mark.page == page && (mark.rect[0] - word.rect[0]).abs() < 3. && (mark.rect[1] - word.rect[1]).abs() < 3.
        }) else {
            return fail(format!(
                "p.{page}: the highlight over {:?} is not offered ({} marks found)",
                word.text,
                found.marks.len()
            ));
        };
        let brought = match bring_in(&Arc::new(marked.clone()), std::slice::from_ref(mark)) {
            Ok(brought) => brought,
            Err(error) => return fail(format!("bringing it in: {error}")),
        };
        let [note] = brought.notes.as_slice() else {
            return fail(format!(
                "p.{page}: {} notes made, {} left out",
                brought.notes.len(),
                brought.left_out
            ));
        };
        let Kind::Passage(passage) = &note.kind else {
            return fail(format!("p.{page}: the highlight did not become a passage note"));
        };
        let (got, want) = (words(&passage.text), words(&word.text));
        return if got == want && passage.at.page == page {
            pass(format!(
                "p.{page}: a foreign highlight over {:?} is offered and lands on those words",
                word.text
            ))
        } else {
            fail(format!(
                "p.{page}: a highlight over {:?} lands on {:?} (page {})",
                word.text, passage.text, passage.at.page
            ))
        };
    }
    skip(format!(
        "no page of the sample could take a foreign highlight: {}",
        if tried.is_empty() {
            "no paragraph with a long word".to_owned()
        } else {
            tried.join(", ")
        }
    ))
}

fn differing(
    tile: &[u8],
    tile_wide: usize,
    whole: &[u8],
    whole_wide: usize,
    (x0, y0): (usize, usize),
) -> (usize, usize) {
    let high = tile.len() / 4 / tile_wide.max(1);
    let mut differ = 0;
    for y in 0..high {
        let from = ((y0 + y) * whole_wide + x0) * 4;
        let Some(row) = whole.get(from..from + tile_wide * 4) else {
            break;
        };
        let mine = &tile[y * tile_wide * 4..(y + 1) * tile_wide * 4];
        differ += mine
            .as_chunks::<4>()
            .0
            .iter()
            .zip(row.as_chunks::<4>().0)
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 8))
            .count();
    }
    (differ, tile_wide * high)
}

pub(super) fn tiles(ctx: &Ctx) -> Outcome {
    let sample = ctx.render_pages(12);
    if sample.is_empty() {
        return skip("the PDF has no pages to draw");
    }
    let busiest = sample
        .iter()
        .copied()
        .max_by_key(|page| ctx.text(page - 1).ink.len())
        .unwrap_or(sample[0]);
    let mut pages = vec![sample[0]];
    if busiest != sample[0] {
        pages.push(busiest);
    }
    let (mut compared, mut differ, mut worst) = (0usize, 0usize, (0f64, 0usize));
    for page in pages {
        let size = ctx.opened.sizes[page - 1];
        let bucket = capped_bucket(size, 4.);
        let grid = page_pixels(size, bucket);
        let (cols, rows) = (grid.0.div_ceil(TILE) as u16, grid.1.div_ceil(TILE) as u16);
        let mut at = vec![(0, 0), (cols / 2, rows / 2), (cols - 1, rows - 1)];
        at.dedup();
        let whole = Key {
            page: page - 1,
            bucket,
            theme: Theme::Light,
        };
        let keys: Vec<TileKey> = at
            .iter()
            .map(|&(col, row)| TileKey {
                page: page - 1,
                bucket,
                theme: Theme::Light,
                col,
                row,
            })
            .collect();
        let (drawn, cut) = match ctx.draw(&[whole], &keys, Duration::from_secs(120)) {
            Ok(done) => done,
            Err(why) => return fail(format!("p.{page}: {why}")),
        };
        let (whole_wide, _, whole_bytes) = pixels(&drawn[&whole]);
        for key in &keys {
            let (wide, _, bytes) = pixels(&cut[key]);
            let (bad, all) = differing(
                bytes,
                wide,
                whole_bytes,
                whole_wide,
                (
                    usize::from(key.col) * TILE as usize,
                    usize::from(key.row) * TILE as usize,
                ),
            );
            compared += all;
            differ += bad;
            let share = bad as f64 / all.max(1) as f64;
            if share > worst.0 {
                worst = (share, page);
            }
        }
    }
    let share = differ as f64 / compared.max(1) as f64;
    let detail = format!(
        "tiles equal the whole-page render but for {:.4}% of {compared} pixels (worst on p.{}, {:.4}%)",
        share * 100.,
        worst.1,
        worst.0 * 100.
    );
    if worst.0 <= 0.001 { pass(detail) } else { fail(detail) }
}

fn area(rect: [f32; 4]) -> f32 {
    (rect[2] - rect[0]).max(0.) * (rect[3] - rect[1]).max(0.)
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> f32 {
    area([a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])])
}

pub(super) fn zoom(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let trials = trials(ctx, 8);
    if trials.is_empty() {
        return skip("no paragraph of three lines on the sampled pages");
    }
    let mut bad: Vec<String> = Vec::new();
    for trial in &trials {
        let Some(truth) = ctx.truth(trial.page) else { continue };
        let glyphs = ctx.text(trial.page - 1);
        let middle = &trial.block.lines[trial.block.lines.len() / 2];
        // The longest word of the middle line: a double tap on a lone formula symbol has no paragraph to find.
        let Some(word) = middle
            .words
            .iter()
            .filter(|word| word.text.chars().count() >= 4 && word.text.chars().all(char::is_alphabetic))
            .max_by_key(|word| word.text.chars().count())
        else {
            continue;
        };
        let (x, y) = ((word.rect[0] + word.rect[2]) / 2., (word.rect[1] + word.rect[3]) / 2.);
        let size = ctx.opened.sizes[trial.page - 1];
        let name = format!("p.{} at ({x:.0},{y:.0})", trial.page);
        let Some(block) = super::super::pdf_smart_zoom::text_block(&glyphs.glyphs, x, y) else {
            bad.push(format!("{name}: no block"));
            continue;
        };
        if !block.iter().all(|side| side.is_finite()) || block[2] - block[0] < 10. || block[3] - block[1] < 5. {
            bad.push(format!("{name}: an empty or broken block {block:.0?}"));
            continue;
        }
        if block[0] < -1. || block[1] < -1. || block[2] > size.0 + 1. || block[3] > size.1 + 1. {
            bad.push(format!(
                "{name}: the block {block:.0?} is outside the {:.0} x {:.0} page",
                size.0, size.1
            ));
            continue;
        }
        if overlap(block, trial.block.rect) < 0.5 * area(trial.block.rect).min(area(block)) {
            bad.push(format!(
                "{name}: the block {block:.0?} is not on the paragraph {:.0?}",
                trial.block.rect
            ));
            continue;
        }
        // Another column beside the paragraph is not part of its block.
        for other in &truth.blocks {
            let apart = other.rect[0] >= trial.block.rect[2] - 2. || other.rect[2] <= trial.block.rect[0] + 2.;
            let across = other.rect[3].min(trial.block.rect[3]) - other.rect[1].max(trial.block.rect[1]);
            if apart
                && across > 0.3 * (other.rect[3] - other.rect[1])
                // Entry numbers and dot leaders that poppler splits from their titles are not a column of text.
                && prose(&other.text()).len() >= 3
                && overlap(block, other.rect) > 0.4 * area(other.rect)
            {
                bad.push(format!(
                    "{name}: the block spans the column or note beside it ({:.0?})",
                    other.rect
                ));
                break;
            }
        }
    }
    if bad.is_empty() {
        pass(format!(
            "{} smart-zoom blocks are non-empty, on the page, on their paragraph and not merged across columns",
            trials.len()
        ))
    } else {
        fail(format!(
            "{} of {}: {}",
            bad.len(),
            trials.len(),
            bad.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")
        ))
    }
}

/// OKLab (Ottosson's matrices) of an sRGB pixel, for lightness, chroma and hue.
fn oklab([r, g, b]: [u8; 3]) -> [f32; 3] {
    let lin = |c: u8| {
        let c = f32::from(c) / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Whether `text` carries an accent: a letter beyond ASCII with a mark, or a combining mark.
fn accented(text: &str) -> bool {
    text.chars().any(|c| {
        (('\u{c0}'..='\u{24f}').contains(&c) && c != '\u{d7}' && c != '\u{f7}') || ('\u{300}'..='\u{36f}').contains(&c)
    })
}

pub(super) fn theme(ctx: &Ctx) -> Outcome {
    let pages: Vec<usize> = ctx.render_pages(6);
    if pages.is_empty() {
        return skip("the PDF has no pages to draw");
    }
    // Pale fills: draw the pages in Light and Dark and compare each pale coloured pixel's hue; and the paper itself
    // (a scan's page is all picture) must turn dark.
    let (mut pale, mut kept) = (0usize, 0usize);
    let mut worst_turn = 0f32;
    let mut paper: Vec<String> = Vec::new();
    for &page in &pages {
        let size = ctx.opened.sizes[page - 1];
        let bucket = capped_bucket(size, 1.5);
        let key = |theme| Key {
            page: page - 1,
            bucket,
            theme,
        };
        let (drawn, _) = match ctx.draw(&[key(Theme::Light), key(Theme::Dark)], &[], Duration::from_secs(60)) {
            Ok(done) => done,
            Err(why) => return fail(format!("p.{page}: {why}")),
        };
        let (_, _, light) = pixels(&drawn[&key(Theme::Light)]);
        let (_, _, dark) = pixels(&drawn[&key(Theme::Dark)]);
        let mean = |bytes: &[u8]| {
            let pixels = bytes.as_chunks::<4>().0;
            pixels
                .iter()
                .map(|p| (0.2126 * f32::from(p[2]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[0])) / 255.)
                .sum::<f32>()
                / pixels.len().max(1) as f32
        };
        let (light_mean, dark_mean) = (mean(light), mean(dark));
        if light_mean > 0.6 && dark_mean > 0.5 {
            paper.push(format!("p.{page} is {light_mean:.2} light and {dark_mean:.2} on Dark"));
        }
        for (a, b) in light.as_chunks::<4>().0.iter().zip(dark.as_chunks::<4>().0) {
            // BGRA: a pale colour has lightness over 0.85 and a clear chroma.
            let from = oklab([a[2], a[1], a[0]]);
            if from[0] < 0.85 || from[1].hypot(from[2]) < 0.035 {
                continue;
            }
            let to = oklab([b[2], b[1], b[0]]);
            pale += 1;
            let turn = ((to[2].atan2(to[1]) - from[2].atan2(from[1])).to_degrees() + 540.) % 360. - 180.;
            worst_turn = worst_turn.max(turn.abs());
            if turn.abs() <= 12. {
                kept += 1;
            }
        }
    }
    // Accents: no upright glyph's tint box is taller than the band the reader cuts it to (0.74 em up, 0.22 em down).
    let (mut accents, mut tall) = (0, Vec::new());
    for &page in &pages {
        for glyph in &ctx.text(page - 1).glyphs {
            if accented(&glyph.text) && glyph.em >= 4. && glyph.rect[2] - glyph.rect[0] <= 2. * glyph.em {
                accents += 1;
                let high = glyph.rect[3] - glyph.rect[1];
                if high > 0.96 * glyph.em + 0.8 && tall.len() < 3 {
                    tall.push(format!(
                        "p.{page} {:?} {:.1} pt for a {:.1} pt em",
                        glyph.text, high, glyph.em
                    ));
                }
            }
        }
    }
    let hue_ok = pale < 200 || kept * 10 >= pale * 9;
    let accent_ok = tall.is_empty();
    let hue = if pale < 200 {
        "no pale fills to check".to_owned()
    } else {
        format!("{kept} of {pale} pale pixels keep their hue on Dark (worst turn {worst_turn:.0} degrees)")
    };
    let accent = if accents == 0 {
        "no accented glyphs to check".to_owned()
    } else {
        format!("{accents} accented glyphs, {} too tall", tall.len())
    };
    if hue_ok && accent_ok && paper.is_empty() {
        pass(format!("paper turns dark on {} pages; {hue}; {accent}", pages.len()))
    } else {
        fail(format!(
            "{hue}; {accent}{}{}",
            if paper.is_empty() {
                String::new()
            } else {
                format!("; the paper stays light: {}", paper.join(" | "))
            },
            if tall.is_empty() {
                String::new()
            } else {
                format!(": {}", tall.join(" | "))
            }
        ))
    }
}
