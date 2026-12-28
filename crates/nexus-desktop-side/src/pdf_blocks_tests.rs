use super::*;
use crate::pdf::tests::{pdf_pages, read_pages};
use hayro::{hayro_interpret::TransformExt, hayro_syntax::Pdf};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

fn files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).unwrap() {
            files(&entry.unwrap().path(), out);
        }
    } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) {
        out.push(path.to_owned());
    }
}

fn timings(times: &mut [f64]) -> String {
    times.sort_by(f64::total_cmp);
    let n = times.len();
    format!("{:.3}/{:.3}/{:.3}", times[n / 2], times[n * 95 / 100], times[n - 1])
}

fn block_text(blocks: &Blocks, i: usize, glyphs: &[PageGlyph]) -> String {
    let b = blocks.blocks()[i];
    let runs = blocks.runs(
        Some(blocks.order[b.start as usize] as usize),
        Some(blocks.order[b.end as usize - 1] as usize),
        glyphs.len(),
    );
    runs_text(glyphs, &runs, &[])
}

fn leaks(blocks: &Blocks) -> (usize, usize) {
    let all = blocks.blocks();
    let Some(body) = all
        .iter()
        .filter(|b| !b.kind.aside() && all.iter().any(|m| m.kind.aside() && vertical(m.rect, b.rect) > 0.))
        .max_by_key(|b| b.end - b.start)
    else {
        return (0, 0);
    };
    let a = blocks.order[body.start as usize] as usize;
    let b = blocks.order[body.end as usize - 1] as usize;
    let aside = |i| all[blocks.block_of(i).unwrap()].kind.aside();
    let old = (a..=b).any(aside);
    let new = blocks
        .runs(Some(a), Some(b), blocks.rank.len())
        .iter()
        .any(|&(x, y)| (x..=y).any(aside));
    (old as usize, new as usize)
}

fn measure(path: &Path, layout: &str, every: usize, detail: Option<usize>, speed: bool) {
    let pdf = Pdf::new(Arc::new(std::fs::read(path).unwrap())).unwrap();
    let mut text_times = Vec::new();
    let mut times = Vec::new();
    let mut counts = [0usize; 7];
    let mut samples = 0;
    for (page, sheet) in pdf.pages().iter().enumerate().step_by(every) {
        let start = Instant::now();
        let (_, glyphs, _) = crate::pdf::content_of(sheet, sheet.initial_transform(true).to_kurbo());
        text_times.push(start.elapsed().as_secs_f64() * 1000.);
        let start = Instant::now();
        let blocks = Blocks::of(&glyphs);
        times.push(start.elapsed().as_secs_f64() * 1000.);
        if speed {
            continue;
        }
        let [segmented, margins, captions, columns, old, new, reorder] = &mut counts;
        *segmented += usize::from(!blocks.is_empty());
        *columns += usize::from(blocks.columns() >= 2);
        *reorder += usize::from(blocks.order.iter().enumerate().any(|(i, &j)| i != j as usize));
        let (before, after) = leaks(&blocks);
        *old += before;
        *new += after;
        let show = detail == Some(page + 1);
        let mut sampled = false;
        for (i, b) in blocks.blocks().iter().enumerate() {
            *margins += usize::from(b.kind == Kind::Margin);
            *captions += usize::from(b.kind == Kind::Caption);
            if show || (samples < 3 && b.kind == Kind::Margin) {
                sampled = true;
                let text = block_text(&blocks, i, &glyphs);
                println!(
                    "page {} {:?} {:?} {}",
                    page + 1,
                    b.kind,
                    b.rect,
                    text.chars()
                        .take(if show { usize::MAX } else { 40 })
                        .collect::<String>()
                );
            }
        }
        samples += usize::from(sampled);
    }
    let name = path.file_stem().unwrap().to_string_lossy();
    let n = times.len();
    let block = timings(&mut times);
    let text = timings(&mut text_times);
    if speed {
        println!("pages {n}, blocks ms {block}, text ms {text}");
        return;
    }
    let [segmented, margins, captions, columns, old, new, reorder] = counts;
    println!(
        "{name} | {layout} | {n} | {segmented} | {margins} | {captions} | {columns} | {old} | {new} | {reorder} | {block} | {:.3}",
        text_times[n / 2]
    );
    assert_eq!(new, 0, "{name}");
}

#[test]
#[ignore]
fn pdf_blocks_speed() {
    let Ok(path) = std::env::var("PDF_BENCH") else { return };
    measure(Path::new(&path), "-", 1, None, true);
}

#[test]
#[ignore]
fn pdf_blocks_corpus() {
    let Ok(dir) = std::env::var("PDF_CORPUS") else { return };
    let root = Path::new(&dir);
    let mut paths = vec![];
    files(root, &mut paths);
    paths.sort();
    assert!(!paths.is_empty());
    let manifest: Vec<serde_json::Value> = std::fs::read(root.join("manifest.json"))
        .map(|v| serde_json::from_slice(&v).unwrap())
        .unwrap_or_default();
    let number = |key| std::env::var(key).ok().and_then(|s| s.parse::<usize>().ok());
    println!(
        "pdf | layout | pages | segmented | margins | captions | columns2 | leak_old | leak_new | reorder | blocks ms median/p95/max | text ms median"
    );
    for path in paths {
        let layout = manifest
            .iter()
            .find(|v| v["path"].as_str().is_some_and(|p| root.join(p) == path))
            .and_then(|v| v["layout"].as_str())
            .unwrap_or("-");
        measure(
            &path,
            layout,
            number("PDF_CORPUS_EVERY").unwrap_or(1).max(1),
            number("PDF_CORPUS_PAGE"),
            false,
        );
    }
}

pub(crate) const PARA: [&str; 4] = [
    "Alpha one begins the paragraph and runs on",
    "alpha two keeps going across the column",
    "alpha three goes on with more of the words",
    "alpha four ends the paragraph.",
];
const NOTE: [&str; 3] = ["Notebook 5.1", "Least squares", "loss"];
const NEXT: [&str; 2] = ["Beta one starts a second paragraph", "beta two ends it."];
const LEFT: [&str; 5] = [
    "Left one opens the first column here.",
    "Left two goes on in the first column.",
    "Left three is the middle of column one.",
    "Left four goes on in column one.",
    "Left five ends column one.",
];
const RIGHT: [&str; 5] = [
    "Right one opens the second column.",
    "Right two goes on in column two.",
    "Right three is the middle of it.",
    "Right four goes on in column two.",
    "Right five ends column two.",
];
const ABOVE: [&str; 3] = [
    "Gamma one opens the text above the figure",
    "gamma two goes on above it",
    "gamma three ends the text above.",
];
const SIDE: [&str; 2] = ["Figure 2.1 A side caption", "beside its figure."];
const BELOW: [&str; 3] = [
    "Delta one opens the text below the figure",
    "delta two goes on below it",
    "delta three ends the text below.",
];
const TOP_L: [&str; 3] = [
    "Left one opens the first column.",
    "Left two goes on in column one.",
    "Left three ends the top of column one.",
];
const TOP_R: [&str; 3] = [
    "Right one opens the second column.",
    "Right two goes on in column two.",
    "Right three ends the top of column two.",
];
const WIDE: &str =
    "Figure 1. A wide figure that runs across both of the columns of this page, with its caption under it.";
const LOW_L: [&str; 3] = [
    "Left four starts below the figure.",
    "Left five goes on below it.",
    "Left six ends the first column.",
];
const LOW_R: [&str; 3] = [
    "Right four starts below the figure.",
    "Right five goes on below it.",
    "Right six ends the second column.",
];

fn line(top: f32, x: f32, right: f32, n: usize, em: f32) -> Vec<PageGlyph> {
    let width = (right - x + 4.) / n as f32;
    (0..n)
        .map(|i| {
            let left = x + i as f32 * width;
            PageGlyph {
                text: "word".into(),
                rect: [left, top, left + width - 4., top + em],
                em,
            }
        })
        .collect()
}
fn paragraph(top: f32, lines: usize) -> Vec<PageGlyph> {
    (0..lines)
        .flat_map(|i| line(top + 12. * i as f32, 150., 450., 6, 10.))
        .collect()
}
fn hanging() -> Vec<PageGlyph> {
    let mut g = paragraph(0., 5);
    g.extend(line(0., 125., 137., 2, 10.));
    g.extend(line(24., 40., 95., 3, 8.));
    g.extend(line(34., 40., 95., 3, 8.));
    g
}

#[test]
fn a_page_without_text_has_no_blocks_and_selects_as_before() {
    let b = Blocks::of(&[]);
    assert!(b.is_empty());
    assert_eq!(b.runs(Some(2), Some(7), 10), vec![(2, 7)]);
    assert_eq!(b.runs(Some(7), Some(2), 10), vec![(2, 7)]);
    assert!(b.runs(None, None, 0).is_empty());
}
#[test]
fn rotated_or_scattered_glyphs_give_no_blocks() {
    let g: Vec<_> = (0..30)
        .flat_map(|i| {
            let x = i as f32 * 30.;
            line(x, x, x + 10., 1, 10.)
        })
        .collect();
    assert!(Blocks::of(&g).is_empty());
}
#[test]
fn a_single_column_page_selects_exactly_as_the_page_draws() {
    let g: Vec<_> = (0..3).flat_map(|i| paragraph(i as f32 * 76., 4)).collect();
    let blocks = Blocks::of(&g);
    assert_eq!(blocks.blocks().len(), 3);
    for a in (0..g.len()).step_by(3) {
        for b in (0..g.len()).step_by(3) {
            assert_eq!(blocks.runs(Some(a), Some(b), g.len()), vec![(a.min(b), a.max(b))]);
        }
    }
}
#[test]
fn a_small_run_inside_a_paragraph_belongs_to_it() {
    let mut g = paragraph(0., 4);
    g.extend(line(21., 200., 204., 1, 6.));
    let b = Blocks::of(&g);
    assert_eq!(b.block_of(g.len() - 1), Some(b.block_of(0).unwrap()));
}
#[test]
fn a_heading_number_hanging_in_the_margin_stays_in_the_text() {
    let b = Blocks::of(&hanging());
    assert_eq!(b.blocks()[b.block_of(30).unwrap()].kind, Kind::Body);
    assert_eq!(b.blocks()[b.block_of(32).unwrap()].kind, Kind::Margin);
}
#[test]
fn the_end_of_a_drag_enters_a_margin_note_only_when_the_pointer_is_on_it() {
    let g = hanging();
    let b = Blocks::of(&g);
    assert_eq!(reader::glyph_at(&g, 120., 29.), Some(34));
    assert_eq!(b.focus_at(&g, Some(0), 120., 29.), Some(12));
    assert_eq!(b.focus_at(&g, Some(0), 41., 29.), Some(32));
    assert_eq!(b.focus_at(&g, Some(0), 96., 29.), Some(34));
    assert_eq!(b.focus_at(&g, Some(32), 151., 29.), Some(12));
}

type Leaf = (Vec<PageGlyph>, Vec<Rect>, f32, Blocks);
fn read(streams: &[&str]) -> Vec<Leaf> {
    read_pages(pdf_pages(streams))
        .into_iter()
        .map(|(g, ink, h)| {
            let blocks = Blocks::of(&g);
            (g, ink, h, blocks)
        })
        .collect()
}
pub(crate) fn at(g: &[PageGlyph], word: &str) -> usize {
    let text: String = g.iter().map(|g| g.text.as_str()).collect();
    text[..text.find(word).unwrap()].chars().count()
}
fn marks(book: &[Leaf], page: usize, first: &str, last: &str) -> (Mark, Mark) {
    let g = &book[page].0;
    (
        Mark {
            page,
            glyph: at(g, first),
        },
        Mark {
            page,
            glyph: at(g, last) + last.len() - 1,
        },
    )
}
fn copied(book: &[Leaf], a: Mark, b: Mark, with: bool) -> String {
    reader::text_across(a, b, |n| {
        book.get(n)
            .map_or(reader::Page::default(), |(glyphs, ink, height, blocks)| reader::Page {
                glyphs,
                ink,
                height: *height,
                blocks: with.then_some(blocks),
            })
    })
}
fn tinted(book: &[Leaf], a: Mark, b: Mark, page: usize) -> Vec<Rect> {
    let (from, to) = ordered(a, b, |n| Some(&book[n].3));
    let (glyphs, _, _, blocks) = &book[page];
    boxes(glyphs, runs_on(from, to, page, glyphs.len(), Some(blocks)))
}
fn stream(x: u32, y: u32, size: u32, lines: &[&str]) -> String {
    let lines = lines.join(&format!(") Tj 0 -{} Td (", size + 2));
    format!("BT /F1 {size} Tf {x} {y} Td ({lines}) Tj ET")
}
pub(crate) fn margin_page() -> String {
    [
        stream(150, 700, 10, &PARA[..1]),
        stream(40, 698, 8, &NOTE),
        stream(150, 688, 10, &PARA[1..]),
        stream(150, 640, 10, &NEXT),
    ]
    .join(" ")
}

#[test]
fn a_drag_over_a_paragraph_leaves_out_the_margin_note_beside_it() {
    let book = read(&[&margin_page()]);
    let (a, b) = marks(&book, 0, "Alpha", PARA[3]);
    assert!(copied(&book, a, b, false).contains("Notebook"));
    assert_eq!(copied(&book, a, b, true), PARA.join(" "));
    assert_eq!(copied(&book, b, a, true), PARA.join(" "));
    let lines = tinted(&book, a, b, 0);
    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|r| r[0] >= 149.));
    let (g, _, _, blocks) = &book[0];
    let notes: Vec<_> = blocks
        .blocks()
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == Kind::Margin)
        .map(|(i, _)| block_text(blocks, i, g))
        .collect();
    assert_eq!(notes, [NOTE.join(" ")]);
}

#[test]
fn a_drag_from_a_paragraph_into_the_next_skips_the_note_and_one_into_the_note_takes_it() {
    let book = read(&[&margin_page()]);
    let copy = |start, end| {
        let (a, b) = marks(&book, 0, start, end);
        copied(&book, a, b, true)
    };
    assert_eq!(copy("Alpha", NEXT[1]), [&PARA[..], &NEXT].concat().join(" "));
    assert_eq!(copy("Alpha", "squares"), [&PARA[..], &NOTE[..2]].concat().join(" "));
    assert_eq!(copy("Notebook", "loss"), NOTE.join(" "));
}

#[test]
fn a_drag_down_the_first_column_flows_into_the_top_of_the_second() {
    let left = stream(72, 700, 10, &LEFT);
    let right = stream(322, 700, 10, &RIGHT);
    let book = read(&[&format!("{left} {right}"), &format!("{right} {left}")]);
    for page in 0..2 {
        let (a, b) = marks(&book, page, "Left three", RIGHT[1]);
        let expected = [&LEFT[2..], &RIGHT[..2]].concat().join(" ");
        assert_eq!(copied(&book, a, b, true), expected);
        assert_eq!(copied(&book, b, a, true), expected);
        if page == 1 {
            assert_ne!(copied(&book, a, b, false), expected);
        }
        let lines = tinted(&book, a, b, page);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines.iter().filter(|r| r[0] < 300.).count(), 3);
        assert_eq!(lines.iter().filter(|r| r[0] > 300.).count(), 2);
        let (a, b) = marks(&book, page, "Left two", LEFT[3]);
        assert_eq!(copied(&book, a, b, true), LEFT[1..=3].join(" "));
    }
}
#[test]
fn a_drag_past_a_figure_leaves_out_its_side_caption_unless_it_goes_into_it() {
    let page = [
        stream(72, 700, 10, &ABOVE),
        "0.85 g 72 470 250 180 re f 0 g".into(),
        stream(350, 600, 8, &SIDE),
        stream(72, 440, 10, &BELOW),
    ]
    .join(" ");
    let book = read(&[&page]);
    let (a, b) = marks(&book, 0, "Gamma", BELOW[2]);
    assert_eq!(copied(&book, a, b, true), [ABOVE, BELOW].concat().join(" "));
    let (_, b) = marks(&book, 0, "Gamma", "beside");
    assert_eq!(
        copied(&book, a, b, true),
        format!("{} {} beside", ABOVE.join(" "), SIDE[0])
    );
    let blocks = &book[0].3;
    assert_eq!(blocks.blocks()[blocks.block_of(b.glyph).unwrap()].kind, Kind::Caption);
}
#[test]
fn a_drag_across_a_full_width_figure_reads_band_by_band() {
    let page = [
        stream(322, 420, 10, &LOW_R),
        "0.85 g 72 470 468 180 re f 0 g".into(),
        stream(72, 455, 9, &[WIDE]),
        stream(72, 700, 10, &TOP_L),
        stream(72, 420, 10, &LOW_L),
        stream(322, 700, 10, &TOP_R),
    ]
    .join(" ");
    let book = read(&[&page]);
    let (a, b) = marks(&book, 0, "Left two", LOW_R[1]);
    assert_eq!(
        copied(&book, a, b, true),
        [&TOP_L[1..], &TOP_R, &LOW_L, &LOW_R[..2]].concat().join(" ")
    );
    let (a, b) = marks(&book, 0, "Left three", "wide");
    // Keep the reader's word spacing around the number and its period.
    let caption = reader::text_between(&book[0].0, at(&book[0].0, "Figure"), b.glyph);
    assert_eq!(caption.replace(" .", "."), "Figure 1. A wide");
    assert_eq!(
        copied(&book, a, b, true),
        format!("{} {} {caption}", TOP_L[2], TOP_R.join(" "))
    );
}
#[test]
fn a_drag_over_pages_skips_each_pages_margin_note_and_running_heads() {
    // Keep the repeated paragraph below the running-header band.
    let page = |n| {
        format!(
            "BT /F1 9 Tf 150 760 Td (Least squares {n}) Tj ET q 1 0 0 1 0 -60 cm {} Q BT /F1 9 Tf 300 40 Td ({n}) Tj ET",
            margin_page()
        )
    };
    let book = read(&[&page(1), &page(2), &page(3)]);
    let (a, _) = marks(&book, 0, "alpha three", PARA[3]);
    let (_, b) = marks(&book, 2, "Alpha", PARA[1]);
    assert_eq!(
        copied(&book, a, b, true),
        [&PARA[2..], &NEXT, &PARA, &NEXT, &PARA[..2]].concat().join(" ")
    );
}

#[test]
fn a_narrow_equation_symbol_inside_a_column_is_body_text() {
    let mut g = paragraph(0., 4);
    g.extend(line(80., 200., 203., 1, 6.));
    let b = Blocks::of(&g);
    assert_eq!(b.blocks()[b.block_of(g.len() - 1).unwrap()].kind, Kind::Body);
}
