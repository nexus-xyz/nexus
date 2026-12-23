//! PROTOTYPE, never merged: measurements for the sticky-notes design, on a real book (`PDF_SAMPLE`). Each test is
//! ignored; run one by name with `--ignored --nocapture`. Results go to `NOTES_OUT` (default: the worktree's
//! `.nexus/artifacts/notes-proto/`).
#![allow(dead_code, unused_imports)]

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use hayro::hayro_interpret::kurbo::Affine;
use hayro::hayro_interpret::{InterpreterSettings, TransformExt as _};
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::pdf_layout::{Layout, STEPS};
use crate::pdf_theme::Theme;

pub(super) const HUES: [(&str, u32); 5] = [
    ("apricot", 0xF1AD71),
    ("ice", 0x68CCF5),
    ("mint", 0x6FD5B0),
    ("iris", 0xA9B8FF),
    ("orchid", 0xDCA7EC),
];
/// The ink a note's own words are written in (the mock's #111113).
pub(super) const NOTE_INK: u32 = 0x111113;

pub(super) fn book_path() -> std::path::PathBuf {
    std::env::var("PDF_SAMPLE").map(Into::into).unwrap_or_else(|_| {
        std::path::PathBuf::from(std::env::var("HOME").unwrap())
            .join("nexus-worktrees/nexus/reading/UnderstandingDeepLearning.pdf")
    })
}

pub(super) fn out(name: &str) -> std::path::PathBuf {
    let dir = std::env::var("NOTES_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.nexus/artifacts/notes-proto")
        });
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn unit(hex: u32) -> [f32; 3] {
    [hex >> 16, hex >> 8, hex].map(|c| (c & 0xFF) as f32 / 255.)
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn luminance(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb.map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(super) fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn difference(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (oklab(a), oklab(b));
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

/// `top` at opacity `alpha` over `under`, as the GPU blends sRGB values.
fn over(under: [f32; 3], top: [f32; 3], alpha: f32) -> [f32; 3] {
    std::array::from_fn(|n| under[n] + (top[n] - under[n]) * alpha)
}

fn percentile(values: &mut [f32], p: f32) -> f32 {
    values.sort_by(f32::total_cmp);
    if values.is_empty() {
        return f32::NAN;
    }
    values[((values.len() - 1) as f32 * p).round() as usize]
}

/// Each page's size in points and its glyphs in points from its top left.
fn pages_of(bytes: &Arc<Vec<u8>>) -> Vec<((f32, f32), Vec<crate::pdf::PageGlyph>, String)> {
    let pdf = Pdf::new(bytes.clone()).expect("the book opens");
    let pages = pdf.pages();
    pages
        .iter()
        .map(|sheet| {
            let start: Affine = sheet.initial_transform(true).to_kurbo();
            let (_, glyphs) = crate::pdf::text_of(sheet, start);
            // As a selection copies it and find reads it: a space where words part.
            let text = if glyphs.is_empty() {
                String::new()
            } else {
                crate::reader::text_between(&glyphs, 0, glyphs.len() - 1)
            };
            (sheet.render_dimensions(), glyphs, text)
        })
        .collect()
}

/// The page's text block: the glyphs' extent `[left, top, right, bottom]`, in points, without blanks.
fn block(glyphs: &[crate::pdf::PageGlyph]) -> Option<[f32; 4]> {
    glyphs
        .iter()
        .filter(|g| !g.text.trim().is_empty() && g.rect[2] > g.rect[0])
        .fold(None, |acc: Option<[f32; 4]>, g| {
            Some(match acc {
                None => g.rect,
                Some(b) => [
                    b[0].min(g.rect[0]),
                    b[1].min(g.rect[1]),
                    b[2].max(g.rect[2]),
                    b[3].max(g.rect[3]),
                ],
            })
        })
}

/// Book facts for the offline models (`notes_model.py`): every page's size, text block and text.
#[test]
#[ignore]
fn proto_book_facts() {
    let bytes = Arc::new(std::fs::read(book_path()).unwrap());
    let started = Instant::now();
    let pages = pages_of(&bytes);
    let mut json = String::from("[\n");
    for (n, ((w, h), glyphs, text)) in pages.iter().enumerate() {
        let b = block(glyphs).unwrap_or([0., 0., 0., 0.]);
        let _ = write!(
            json,
            "{}{{\"page\":{},\"w\":{w:.2},\"h\":{h:.2},\"block\":[{:.2},{:.2},{:.2},{:.2}],\"glyphs\":{},\"text\":{}}}",
            if n == 0 { "" } else { ",\n" },
            n + 1,
            b[0],
            b[1],
            b[2],
            b[3],
            glyphs.len(),
            serde_json::to_string(text).unwrap()
        );
    }
    json.push_str("\n]\n");
    std::fs::write(out("book.json"), json).unwrap();
    eprintln!("{} pages read in {:?}", pages.len(), started.elapsed());
}

/// Peek legibility: every hue at opacity α over real page pixels, on each page theme. For each glyph on a sample of
/// text pages, its ink pixel (farthest from the paper in luminance) and its ground pixel (nearest the paper), both
/// under the note at α; WCAG contrast between them. Also the note's own ink against its fill at α, and how far the
/// faded fill stands from the paper (OKLab).
#[test]
#[ignore]
fn proto_peek_contrast() {
    let bytes = Arc::new(std::fs::read(book_path()).unwrap());
    let pdf = Pdf::new(bytes.clone()).unwrap();
    let pages = pdf.pages();
    const PPP: f32 = 2.;
    // Text-heavy pages spread over the book.
    let sample: Vec<usize> = (20..pages.len()).step_by(26).collect();
    let alphas: Vec<f32> = (0..=100).map(|n| n as f32 / 100.).collect();
    let mut report = String::new();
    let _ = writeln!(
        report,
        "pages sampled (file, from 1): {:?}",
        sample.iter().map(|p| p + 1).collect::<Vec<_>>()
    );
    let _ = writeln!(
        report,
        "\n| theme | hue | own p10 | p10 @.16 | med @.16 | α max (p10 ≥ 4.5) | α max (p10 ≥ 90% own) | α max (note ink ≤ 3:1) | α min (fill ΔE ≥ .06) | note ink @.16 | fill ΔE @.16 |"
    );
    let _ = writeln!(report, "|---|---|---|---|---|---|---|---|---|---|---|");
    for theme in Theme::ALL {
        let paper = unit(theme.paper());
        let paper_l = luminance(paper);
        // (ink, ground) per glyph over the sample.
        let mut pairs: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for &n in &sample {
            let sheet = &pages[n];
            let start: Affine = sheet.initial_transform(true).to_kurbo();
            let (_, glyphs) = crate::pdf::text_of(sheet, start);
            let pixmap = hayro::render(
                sheet,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings {
                    x_scale: PPP,
                    y_scale: PPP,
                    bg_color: WHITE,
                },
            );
            let (wide, high) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
            let mut pixels = pixmap.data_as_u8_slice().to_vec();
            theme.recolour(&mut pixels, false);
            for glyph in glyphs
                .iter()
                .filter(|g| g.text.chars().any(char::is_alphanumeric) && g.em >= 6.)
            {
                let [l, t, r, b] = glyph.rect.map(|v| v * PPP);
                let (x0, x1) = ((l.floor().max(0.)) as usize, (r.ceil() as usize).min(wide));
                let (y0, y1) = ((t.floor().max(0.)) as usize, (b.ceil() as usize).min(high));
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                let (mut ink, mut ink_d) = (paper, -1f32);
                let (mut ground, mut ground_d) = (paper, f32::MAX);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let at = (y * wide + x) * 4;
                        let c = [pixels[at], pixels[at + 1], pixels[at + 2]].map(|v| f32::from(v) / 255.);
                        let d = (luminance(c) - paper_l).abs();
                        if d > ink_d {
                            (ink, ink_d) = (c, d);
                        }
                        if d < ground_d {
                            (ground, ground_d) = (c, d);
                        }
                    }
                }
                pairs.push((ink, ground));
            }
        }
        let mut own: Vec<f32> = pairs.iter().map(|(i, g)| contrast(*i, *g)).collect();
        let own_p10 = percentile(&mut own, 0.1);
        for (name, hue) in HUES {
            let fill = unit(hue);
            let p_at = |alpha: f32, p: f32| {
                let mut v: Vec<f32> = pairs
                    .iter()
                    .map(|(i, g)| contrast(over(*i, fill, alpha), over(*g, fill, alpha)))
                    .collect();
                percentile(&mut v, p)
            };
            let note_ink = |alpha: f32| contrast(over(paper, unit(NOTE_INK), alpha), over(paper, fill, alpha));
            let shows = |alpha: f32| difference(over(paper, fill, alpha), paper);
            let max_where = |ok: &dyn Fn(f32) -> bool| alphas.iter().copied().filter(|a| ok(*a)).fold(0f32, f32::max);
            let a_wcag = max_where(&|a| p_at(a, 0.1) >= 4.5);
            let a_own = max_where(&|a| p_at(a, 0.1) >= 0.9 * own_p10);
            let a_ink = max_where(&|a| note_ink(a) <= 3.);
            let a_show = alphas.iter().copied().find(|a| shows(*a) >= 0.06).unwrap_or(1.);
            let _ = writeln!(
                report,
                "| {} | {name} | {own_p10:.1} | {:.1} | {:.1} | {a_wcag:.2} | {a_own:.2} | {a_ink:.2} | {a_show:.2} | {:.2} | {:.3} |",
                theme.name(),
                p_at(0.16, 0.1),
                p_at(0.16, 0.5),
                note_ink(0.16),
                shows(0.16),
            );
        }
        // The curve, for the hues together (they differ by under 0.1:1): page text p10 / median, and its share of the
        // page's own.
        let mut own_med: Vec<f32> = pairs.iter().map(|(i, g)| contrast(*i, *g)).collect();
        let own_med = percentile(&mut own_med, 0.5);
        let mut curve = format!("{} curve (α: p10, median, p10 as % of own):", theme.name());
        for alpha in [0.06f32, 0.08, 0.10, 0.12, 0.14, 0.16, 0.20, 0.25, 0.30] {
            let (mut lo, mut mid) = (Vec::new(), Vec::new());
            for (_, hue) in HUES {
                let fill = unit(hue);
                let mut v: Vec<f32> = pairs
                    .iter()
                    .map(|(i, g)| contrast(over(*i, fill, alpha), over(*g, fill, alpha)))
                    .collect();
                lo.push(percentile(&mut v, 0.1));
                mid.push(percentile(&mut v, 0.5));
            }
            let lo = lo.iter().copied().fold(f32::MAX, f32::min);
            let mid = mid.iter().copied().fold(f32::MAX, f32::min);
            let _ = write!(curve, " {alpha:.2}: {lo:.1}, {mid:.1}, {:.0}%;", 100. * lo / own_p10);
        }
        let _ = writeln!(report, "\n{curve} own: p10 {own_p10:.1}, median {own_med:.1}\n");
        let _ = writeln!(report, "<!-- {} glyphs measured on {} -->", pairs.len(), theme.name());
    }
    eprintln!("{report}");
    std::fs::write(out("peek-contrast.md"), report).unwrap();
}

/// Lift and put back: a note's home is its page and a point on it, in points. Placing it at any zoom, in either
/// layout, after any round of zooms, lands on the same pixel as a note never lifted; and a drop turned back into
/// points (`locate`) and placed again moves it by how much.
#[test]
#[ignore]
fn proto_return_exact() {
    let bytes = Arc::new(std::fs::read(book_path()).unwrap());
    let pdf = Pdf::new(bytes).unwrap();
    let sizes: Vec<(f32, f32)> = pdf.pages().iter().map(|p| p.render_dimensions()).collect();
    let mut scales: Vec<f32> = STEPS.to_vec();
    scales.push(0.58);
    for width in [380f32, 720., 1200.] {
        scales.push(crate::pdf_layout::fit_width(&sizes, false, width));
        scales.push(crate::pdf_layout::fit_width(&sizes, true, width));
    }
    let homes: Vec<(usize, f32, f32)> = (0..sizes.len())
        .flat_map(|p| {
            [
                (p, 31.7, 12.25),
                (p, sizes[p].0 * 0.61, sizes[p].1 * 0.437),
                (p, sizes[p].0 - 40., sizes[p].1 - 3.3),
            ]
        })
        .collect();
    let (mut exact_misses, mut worst_drop) = (0usize, 0f32);
    let started = Instant::now();
    for book in [false, true] {
        for width in [380f32, 720., 1200.] {
            let layouts: Vec<Layout> = scales
                .iter()
                .map(|s| Layout::new(&sizes, *s, book, width).below(super::pdf_toolbar::TOOLBAR))
                .collect();
            for (n, layout) in layouts.iter().enumerate() {
                for &(p, x, y) in &homes {
                    let resting = layout.place(p, x, y);
                    // Lifted at this zoom, zoomed through every other layout, put back here.
                    for other in &layouts {
                        let _ = other.place(p, x, y);
                    }
                    let back = layouts[n].place(p, x, y);
                    if resting != back {
                        exact_misses += 1;
                    }
                    // Dropped back by hand at its pixel: locate, then place.
                    let (q, qx, qy) = layout.locate(resting.0, resting.1);
                    let again = layout.place(q, qx, qy);
                    worst_drop = worst_drop
                        .max((again.0 - resting.0).abs())
                        .max((again.1 - resting.1).abs());
                }
            }
        }
    }
    let report = format!(
        "homes: {} on {} pages; scales: {} (STEPS, 58%, fit width at 380/720/1200 in both layouts); layouts: 2 x 3 widths\n\
         put back after zooming through every other scale: {exact_misses} misses (bitwise-equal pixels otherwise)\n\
         drop by hand (locate then place): worst {worst_drop:.6} px\nchecked in {:?}\n",
        homes.len(),
        sizes.len(),
        scales.len(),
        started.elapsed()
    );
    eprintln!("{report}");
    std::fs::write(out("return-exact.txt"), report).unwrap();
    assert_eq!(exact_misses, 0);
}

/// A handwriting-like stroke: a loop-and-line scribble sampled at 120 Hz, as a trackpad or a mouse sends moves, with
/// a little jitter.
pub(super) fn scribble(seed: u64, points: usize, origin: (f32, f32), size: f32) -> Vec<(f32, f32, f64)> {
    let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut jitter = move || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((rng >> 33) as f32 / (1u64 << 31) as f32 - 0.5) * 0.8
    };
    (0..points)
        .map(|n| {
            let t = n as f32 / points as f32;
            let x = origin.0 + size * (t + 0.08 * (t * 18.).sin()) + jitter();
            let y = origin.1 + size * 0.18 * (t * 11.).sin() + jitter();
            (x, y, n as f64 / 120.)
        })
        .collect()
}

/// The one-euro filter (Casiez, Roussel, Vogel 2012) on one coordinate: a low-pass whose cutoff rises with speed,
/// so a slow hand loses its jitter and a fast one keeps up.
#[derive(Clone, Copy)]
pub(super) struct OneEuro {
    pub min_cutoff: f64,
    pub beta: f64,
    pub d_cutoff: f64,
    last: Option<(f64, f64, f64)>,
}

impl OneEuro {
    pub(super) fn new(min_cutoff: f64, beta: f64) -> Self {
        Self {
            min_cutoff,
            beta,
            d_cutoff: 1.,
            last: None,
        }
    }

    pub(super) fn filter(&mut self, x: f64, t: f64) -> f64 {
        let alpha = |cutoff: f64, dt: f64| {
            let tau = 1. / (2. * std::f64::consts::PI * cutoff);
            1. / (1. + tau / dt)
        };
        let Some((last_t, last_x, last_dx)) = self.last else {
            self.last = Some((t, x, 0.));
            return x;
        };
        let dt = (t - last_t).max(1e-4);
        let dx = (x - last_x) / dt;
        let a_d = alpha(self.d_cutoff, dt);
        let dx_hat = last_dx + a_d * (dx - last_dx);
        let cutoff = self.min_cutoff + self.beta * dx_hat.abs();
        let a = alpha(cutoff, dt);
        let x_hat = last_x + a * (x - last_x);
        self.last = Some((t, x_hat, dx_hat));
        x_hat
    }
}

/// A stroke through `points` as a centripetal-free (uniform) Catmull-Rom spline, each span one cubic Bézier.
pub(super) fn stroke_path(points: &[(f32, f32)], width: f32) -> Option<gpui_kit::Path> {
    use gpui_kit::{PathBuilder, point, px};
    if points.len() < 2 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(width));
    let at = |n: usize| {
        let (x, y) = points[n.min(points.len() - 1)];
        point(px(x), px(y))
    };
    builder.move_to(at(0));
    for n in 0..points.len() - 1 {
        let p0 = at(n.saturating_sub(1));
        let (p1, p2, p3) = (at(n), at(n + 1), at(n + 2));
        let c1 = p1 + (p2 - p0) * (1. / 6.);
        let c2 = p2 - (p3 - p1) * (1. / 6.);
        builder.cubic_bezier_to(p2, c1, c2);
    }
    builder.build().ok()
}

/// Finished strokes of a page drawn once into a transparent bitmap (`w` x `h` pixels, `scale` pixels per point), as
/// the render thread would: then a frame paints one image for them, whatever their count.
pub(super) fn raster(strokes: &[Vec<(f32, f32)>], scale: f32, (w, h): (u16, u16)) -> hayro::vello_cpu::Pixmap {
    use hayro::vello_cpu::kurbo::{BezPath, Point, Stroke};
    use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
    let mut ctx = RenderContext::new(w, h);
    ctx.set_paint(hayro::vello_cpu::color::palette::css::BLACK);
    ctx.set_stroke(Stroke::new(f64::from(1.6 * scale)));
    for stroke in strokes.iter().filter(|s| s.len() > 1) {
        let at = |n: usize| {
            let (x, y) = stroke[n.min(stroke.len() - 1)];
            Point::new(f64::from(x * scale), f64::from(y * scale))
        };
        let mut path = BezPath::new();
        path.move_to(at(0));
        for n in 0..stroke.len() - 1 {
            let (p0, p1, p2, p3) = (at(n.saturating_sub(1)), at(n), at(n + 1), at(n + 2));
            path.curve_to(p1 + (p2 - p0) / 6., p2 - (p3 - p1) / 6., p2);
        }
        ctx.stroke_path(&path);
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(w, h);
    ctx.render(&mut pixmap, &mut Resources::default());
    pixmap
}

#[test]
#[ignore]
fn proto_ink_raster() {
    let mut report = String::new();
    // A Letter page at Fit width in a 720 pane on a Retina screen: 1.15 x 2 pixels per point.
    let scale = 1.15 * 2.;
    let size = ((612. * scale) as u16, (792. * scale) as u16);
    for count in [1u64, 100, 1000] {
        let strokes: Vec<Vec<(f32, f32)>> = (0..count)
            .map(|seed| {
                scribble(
                    seed,
                    60,
                    (60. + (seed % 9) as f32 * 50., 120. + (seed % 40) as f32 * 14.),
                    40.,
                )
                .into_iter()
                .map(|(x, y, _)| (x, y))
                .collect()
            })
            .collect();
        let started = Instant::now();
        let _ = raster(&strokes, scale, size);
        let _ = writeln!(
            report,
            "{count:>4} strokes drawn into a {}x{} bitmap: {:.1} ms",
            size.0,
            size.1,
            started.elapsed().as_secs_f64() * 1000.
        );
    }
    eprintln!("{report}");
    std::fs::write(out("ink-raster.txt"), report).unwrap();
}

/// Ink cost on the CPU: the filter per pointer event, and building (tessellating) the strokes' paths for a page of 1,
/// 100 and 1000 strokes, both rebuilt every frame and with the finished strokes kept built.
#[test]
#[ignore]
fn proto_ink_cost() {
    let mut report = String::new();
    // Per-event filter cost.
    let raw = scribble(7, 200_000, (0., 0.), 400.);
    let mut fx = OneEuro::new(1.0, 0.02);
    let mut fy = OneEuro::new(1.0, 0.02);
    let started = Instant::now();
    let mut sink = 0f64;
    for &(x, y, t) in &raw {
        sink += fx.filter(f64::from(x), t) + fy.filter(f64::from(y), t);
    }
    let per_event = started.elapsed().as_nanos() as f64 / raw.len() as f64;
    let _ = writeln!(
        report,
        "one-euro (x and y) per event: {per_event:.1} ns  (sink {})",
        sink as i64 % 7
    );
    // How much the filter removes and how far it lags, on a jittery stroke at 120 Hz.
    for (min_cutoff, beta) in [(0.5, 0.005), (1.0, 0.007), (1.0, 0.02), (2.0, 0.02), (3.0, 0.05)] {
        let clean = scribble(9, 600, (0., 0.), 300.);
        let (mut fx, mut fy) = (OneEuro::new(min_cutoff, beta), OneEuro::new(min_cutoff, beta));
        let (mut wiggle_in, mut wiggle_out, mut lag) = (0f64, 0f64, 0f64);
        let mut last: Option<(f64, f64, f64, f64)> = None;
        for &(x, y, t) in &clean {
            let (sx, sy) = (fx.filter(f64::from(x), t), fy.filter(f64::from(y), t));
            lag += ((sx - f64::from(x)).powi(2) + (sy - f64::from(y)).powi(2)).sqrt();
            if let Some((lx, ly, lsx, lsy)) = last {
                wiggle_in += ((f64::from(x) - lx).powi(2) + (f64::from(y) - ly).powi(2)).sqrt();
                wiggle_out += ((sx - lsx).powi(2) + (sy - lsy).powi(2)).sqrt();
            }
            last = Some((f64::from(x), f64::from(y), sx, sy));
        }
        let _ = writeln!(
            report,
            "one-euro min_cutoff {min_cutoff} beta {beta}: path length kept {:.1}% (jitter removed), mean lag {:.2} px",
            100. * wiggle_out / wiggle_in,
            lag / clean.len() as f64
        );
    }
    // Building paths.
    let stroke = |seed: u64| -> Vec<(f32, f32)> {
        scribble(seed, 60, ((seed % 7) as f32 * 60., (seed % 31) as f32 * 20.), 80.)
            .into_iter()
            .map(|(x, y, _)| (x, y))
            .collect()
    };
    let live = stroke(1);
    let runs = 200;
    let started = Instant::now();
    for _ in 0..runs {
        let _ = stroke_path(&live, 1.6);
    }
    let live_ms = started.elapsed().as_secs_f64() * 1000. / runs as f64;
    let _ = writeln!(report, "live stroke (60 points) built: {live_ms:.3} ms");
    let started = Instant::now();
    for _ in 0..runs {
        let _ = stroke_path(&live[..2], 1.6);
    }
    let _ = writeln!(
        report,
        "one new segment (2 points) built: {:.4} ms",
        started.elapsed().as_secs_f64() * 1000. / runs as f64
    );
    for count in [1usize, 100, 1000] {
        let strokes: Vec<Vec<(f32, f32)>> = (0..count as u64).map(stroke).collect();
        let reps = if count >= 1000 { 3 } else { 20 };
        let started = Instant::now();
        for _ in 0..reps {
            let built: Vec<_> = strokes.iter().filter_map(|s| stroke_path(s, 1.6)).collect();
            assert_eq!(built.len(), count);
        }
        let all_ms = started.elapsed().as_secs_f64() * 1000. / reps as f64;
        let _ = writeln!(
            report,
            "page of {count} strokes (60 points each), all rebuilt: {all_ms:.2} ms"
        );
    }
    eprintln!("{report}");
    std::fs::write(out("ink-cost.txt"), report).unwrap();
}
