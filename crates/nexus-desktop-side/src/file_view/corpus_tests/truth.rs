//! What the corpus runner measures against, made without the reader's own code: poppler's `pdftotext` (words, lines
//! and blocks with their boxes, and the page's text in reading order) and qpdf's JSON (page labels, outline). A tool
//! that is not installed gives None, and the checks that need it skip.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// One word as poppler finds it: its text and box `[left, top, right, bottom]` in points from the page's top left.
#[derive(Clone, Debug)]
pub(crate) struct Word {
    pub text: String,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub rect: [f32; 4],
    pub words: Vec<Word>,
}

impl Line {
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

/// A block of lines poppler groups as one run of text: a paragraph, a margin note, a caption, a heading.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub rect: [f32; 4],
    pub lines: Vec<Line>,
}

impl Block {
    pub fn words(&self) -> impl Iterator<Item = &Word> {
        self.lines.iter().flat_map(|line| line.words.iter())
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(Line::text).collect::<Vec<_>>().join(" ")
    }
}

/// One page as poppler reads it.
#[derive(Debug, Default)]
pub(crate) struct PageTruth {
    pub size: (f32, f32),
    pub blocks: Vec<Block>,
    /// The page's text in poppler's reading order, hyphenated line breaks joined.
    pub plain: String,
}

impl PageTruth {
    pub fn word_count(&self) -> usize {
        self.plain.split_whitespace().count()
    }

    pub fn lines(&self) -> impl Iterator<Item = &Line> {
        self.blocks.iter().flat_map(|block| block.lines.iter())
    }
}

fn attr(tag: &str, name: &str) -> Option<f32> {
    let key = format!(" {name}=\"");
    let from = tag.find(&key)? + key.len();
    let to = from + tag[from..].find('"')?;
    tag[from..to].parse().ok()
}

fn rect_of(tag: &str) -> Option<[f32; 4]> {
    Some([
        attr(tag, "xMin")?,
        attr(tag, "yMin")?,
        attr(tag, "xMax")?,
        attr(tag, "yMax")?,
    ])
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn run(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// Whether the tool answers at all.
pub(crate) fn installed(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok() || Command::new(program).arg("-v").output().is_ok()
}

/// Page `page` (from 1) of the PDF at `path`, read by pdftotext.
pub(crate) fn read_page(path: &Path, page: usize) -> Option<PageTruth> {
    let number = page.to_string();
    let file = path.to_str()?;
    let html = run("pdftotext", &["-f", &number, "-l", &number, "-bbox-layout", file, "-"])?;
    let html = String::from_utf8_lossy(&html);
    let mut truth = PageTruth::default();
    for line in html.lines() {
        let line = line.trim();
        if line.starts_with("<page ") {
            truth.size = (attr(line, "width")?, attr(line, "height")?);
        } else if line.starts_with("<block ") {
            truth.blocks.push(Block {
                rect: rect_of(line)?,
                lines: Vec::new(),
            });
        } else if line.starts_with("<line ") {
            truth.blocks.last_mut()?.lines.push(Line {
                rect: rect_of(line)?,
                words: Vec::new(),
            });
        } else if line.starts_with("<word ") {
            let text_from = line.find('>')? + 1;
            let text_to = line.rfind("</word>")?;
            let word = Word {
                text: unescape(&line[text_from..text_to]),
                rect: rect_of(line)?,
            };
            truth.blocks.last_mut()?.lines.last_mut()?.words.push(word);
        }
    }
    let plain = run("pdftotext", &["-f", &number, "-l", &number, "-enc", "UTF-8", file, "-"])?;
    truth.plain = String::from_utf8_lossy(&plain).replace('\u{c}', "");
    Some(truth)
}

/// The text of pages `first` to `last` (from 1) in poppler's reading order, one string per page, from one call.
pub(crate) fn read_plain(path: &Path, first: usize, last: usize) -> Option<Vec<String>> {
    let (from, to) = (first.to_string(), last.to_string());
    let out = run(
        "pdftotext",
        &["-f", &from, "-l", &to, "-enc", "UTF-8", path.to_str()?, "-"],
    )?;
    let text = String::from_utf8_lossy(&out).into_owned();
    let mut pages: Vec<String> = text.split('\u{c}').map(str::to_owned).collect();
    pages.pop();
    Some(pages)
}

/// qpdf's JSON for the keys `keys` (`pagelabels`, `outlines`).
pub(crate) fn qpdf_json(path: &Path, keys: &[&str]) -> Option<Value> {
    let mut args = vec!["--json=2".to_owned()];
    args.extend(keys.iter().map(|key| format!("--json-key={key}")));
    args.push(path.to_str()?.to_owned());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = Command::new("qpdf").args(&args).output().ok()?;
    // Exit 3 is "warnings": the JSON is still whole.
    if !matches!(out.status.code(), Some(0 | 3)) {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// The printed page labels the PDF's own `/PageLabels` give, one per page, worked out from qpdf's reading of the
/// number tree. None when the PDF has no page labels.
pub(crate) fn expected_labels(json: &Value, pages: usize) -> Option<Vec<String>> {
    let ranges = json.get("pagelabels")?.as_array()?;
    let mut ranges: Vec<(usize, &Value)> = ranges
        .iter()
        .filter_map(|range| Some((range.get("index")?.as_u64()? as usize, range.get("label")?)))
        .collect();
    ranges.sort_by_key(|(index, _)| *index);
    if ranges.first()?.0 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(pages);
    for page in 0..pages {
        let at = ranges.partition_point(|(index, _)| *index <= page).saturating_sub(1);
        let (start, label) = ranges[at];
        let prefix = label
            .get("/P")
            .and_then(Value::as_str)
            .map(|p| p.strip_prefix("u:").or_else(|| p.strip_prefix("b:")).unwrap_or(p))
            .unwrap_or_default();
        let first = label.get("/St").and_then(Value::as_i64).unwrap_or(1);
        let number = first + (page - start) as i64;
        let style = label.get("/S").and_then(Value::as_str);
        out.push(format!("{prefix}{}", numbered(style, number)));
    }
    Some(out)
}

fn numbered(style: Option<&str>, number: i64) -> String {
    match style {
        Some("/D") => number.to_string(),
        Some("/r") => roman(number).to_lowercase(),
        Some("/R") => roman(number),
        Some("/a") => letters(number).to_lowercase(),
        Some("/A") => letters(number),
        _ => String::new(),
    }
}

fn roman(mut number: i64) -> String {
    let table = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, text) in table {
        while number >= value {
            out.push_str(text);
            number -= value;
        }
    }
    out
}

/// A, B … Z, AA, BB … ZZ, AAA: a letter repeated, as a PDF counts.
fn letters(number: i64) -> String {
    if number < 1 {
        return String::new();
    }
    let n = number - 1;
    let letter = (b'A' + (n % 26) as u8) as char;
    std::iter::repeat_n(letter, (n / 26 + 1) as usize).collect()
}

/// One outline item as qpdf reads it.
#[derive(Debug)]
pub(crate) struct Item {
    pub title: String,
    pub page: Option<usize>,
}

/// The outline in reading order (parents before their children), depth first.
pub(crate) fn expected_outline(json: &Value) -> Vec<Item> {
    fn walk(list: &Value, out: &mut Vec<Item>) {
        for item in list.as_array().into_iter().flatten() {
            out.push(Item {
                title: item.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
                page: item.get("destpageposfrom1").and_then(Value::as_u64).map(|p| p as usize),
            });
            if let Some(kids) = item.get("kids") {
                walk(kids, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(list) = json.get("outlines") {
        walk(list, &mut out);
    }
    out
}
