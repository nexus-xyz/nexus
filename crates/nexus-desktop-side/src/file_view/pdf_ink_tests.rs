//! The Pen and the Eraser: smoothing, strokes kept in page points through zoom, layout, theme and reopening, the
//! eraser, ⌘Z and Escape, the ink bitmaps under the memory cap, and the cost of each pointer event.

use core::prelude::v1::test;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{
    AppContext, Bounds, Context, Entity, IntoElement, Render, TestAppContext, VisualTestContext, Window,
    WindowAppearance, div, point, px, size,
};

use super::super::pdf_marks::MarkupTool;
use super::super::pdf_memory::{self, Holder, Rank};
use super::super::{Body, FileView, FileViewState, ReadMode, State};
use super::*;
use crate::palette::Palette;
use crate::pdf_layout::Zoom;
use crate::pdf_notes::{Hue, Ink, Kind, Note, Notes, NotesKey};
use crate::pdf_theme::Theme;

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus ink fixture {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create isolated fixture directory");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Host;

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )))
    });
}

fn pdf_of(view: &mut FileView) -> &mut super::super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Open `name` in `dir` in a 640 px pane, painted at the window's top left 640 by 800, until its pages are laid out
/// and its notes have loaded.
fn open(host: &Entity<Host>, dir: &TempDir, name: &str, cx: &mut VisualTestContext) -> Entity<FileView> {
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: name.into(),
        ..Default::default()
    };
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    });
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            let laid_out = pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some());
            if laid_out {
                let canvas = pdf.canvas.as_ref().unwrap();
                canvas
                    .view
                    .set(Some(Bounds::new(point(px(0.), px(0.)), size(px(640.), px(800.)))));
            }
            laid_out && pdf.notes.notes.is_some()
        });
        if ready {
            return view;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out");
}

/// Draw a few frames, letting the ink bitmaps asked for come back.
fn frames(view: &Entity<FileView>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    }
}

/// Where page `page`'s (from 0) point `[x, y]` is in the window: on the canvas, or one page at a time.
fn at(view: &mut FileView, page: usize, [x, y]: [f32; 2]) -> gpui_kit::Point<gpui_kit::Pixels> {
    let pdf = pdf_of(view);
    let (place, _) = page_place(pdf, page).expect("the page is shown");
    let origin = container_origin(pdf).expect("painted");
    let [x, y] = place.at([x, y]);
    point(origin.x + px(x), origin.y + px(y))
}

/// The strokes on page `page` (from 1).
fn strokes(view: &mut FileView, page: usize) -> Strokes {
    page_strokes(pdf_of(view).notes.notes.as_ref().unwrap(), page).0
}

/// Draw with `tool` along `points` of page `page` (from 0), pressing at the first and letting go at the last, an
/// event every 8 ms (120 Hz).
fn drag(view: &Entity<FileView>, tool: MarkupTool, page: usize, points: &[[f32; 2]], cx: &mut VisualTestContext) {
    let first = view.update_in(cx, |view, window, cx| {
        if pdf_of(view).notes.tool != tool {
            view.toggle_ink_tool(tool, window, cx);
        }
        let first = at(view, page, points[0]);
        view.ink_press(page, first, window, cx);
        first
    });
    for (n, point) in points.iter().enumerate().skip(1) {
        cx.executor().advance_clock(std::time::Duration::from_millis(8));
        view.update(cx, |view, cx| {
            let position = at(view, page, *point);
            view.ink_drag(position, n + 1 < points.len(), cx);
        });
    }
    if points.len() == 1 {
        view.update(cx, |view, cx| view.ink_drag(first, false, cx));
    }
}

/// A line of `count` points from `from` to `to`, snapped as notes keep them.
fn line(from: [f32; 2], to: [f32; 2], count: usize) -> Vec<[f32; 2]> {
    (0..count)
        .map(|n| {
            let t = n as f32 / (count - 1) as f32;
            [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t].map(snap)
        })
        .collect()
}

/// A stroke's distance from the line through `from` and `to`, at its farthest point.
fn off_line(stroke: &[[f32; 2]], from: [f32; 2], to: [f32; 2]) -> f32 {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let length = dx.hypot(dy);
    stroke
        .iter()
        .map(|[x, y]| ((x - from[0]) * dy - (y - from[1]) * dx).abs() / length)
        .fold(0., f32::max)
}

/// A seeded scribble: `count` points from `start`, wandering within `reach`.
fn scribble(seed: u64, count: usize, start: [f32; 2], reach: f32) -> Vec<[f32; 2]> {
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as f32 / (1u64 << 31) as f32) - 0.5
    };
    let (mut x, mut y) = (start[0], start[1]);
    (0..count)
        .map(|_| {
            x = (x + next() * reach / 4.).clamp(start[0] - reach, start[0] + reach);
            y = (y + next() * reach / 4.).clamp(start[1] - reach, start[1] + reach);
            [x, y]
        })
        .collect()
}

#[test]
fn smoothing_keeps_the_shape_of_a_stroke_and_takes_out_its_jitter() {
    // A circle of radius 100 points drawn at 120 Hz in a second, the hand shaking by up to a point either way.
    let mut state = 3u64;
    let mut shake = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as f32 / (1u64 << 31) as f32) * 2. - 1.
    };
    let mut live = Live::new(Target::Page(1), [300., 200.], Instant::now());
    let mut raw = vec![[300., 200.]];
    for n in 1..120 {
        let angle = n as f32 / 119. * std::f32::consts::TAU;
        let (x, y) = (200. + 100. * angle.cos(), 200. + 100. * angle.sin());
        let [jx, jy] = [shake(), shake()];
        raw.push([x + jx, y + jy]);
        live.add_at([x + jx, y + jy], n as f64 / 120., 0.);
    }
    let points = &live.points;
    assert_eq!(points.len(), 120);
    assert_eq!(points[0], [300., 200.], "a stroke starts where it was pressed");
    // Off the circle: the shake is smoothed out, the shape kept (a slight lag inward, never a new shape).
    let off: Vec<f32> = points
        .iter()
        .map(|[x, y]| ((x - 200.).hypot(y - 200.) - 100.).abs())
        .collect();
    let mean = off.iter().sum::<f32>() / off.len() as f32;
    assert!(mean < 4., "{mean} points off the circle on average");
    assert!(off.iter().all(|off| *off < 12.), "{off:?}");
    // Each point's wobble off the chord of its neighbours is less than half the hand's.
    let wobble = |points: &[[f32; 2]]| {
        let steps: Vec<f32> = points.windows(3).map(|w| off_line(&w[1..2], w[0], w[2])).collect();
        steps.iter().sum::<f32>() / steps.len() as f32
    };
    let (smoothed, hand) = (wobble(points), wobble(&raw));
    assert!(smoothed < hand / 2., "{smoothed} against the hand's {hand}");
    // It closes back near its start.
    let last = points.last().unwrap();
    assert!((last[0] - 300.).hypot(last[1] - 200.) < 15., "{last:?}");
}

#[test]
fn the_curve_passes_through_every_point_and_a_press_without_a_move_is_a_dot() {
    let points = [[0., 0.], [10., 5.], [20., 0.], [30., 10.]];
    let spans = curve(&points);
    assert_eq!(spans.len(), 3);
    for (span, point) in spans.iter().zip(&points[1..]) {
        assert_eq!(span[2], *point);
    }
    // A straight line stays straight.
    assert!(
        curve(&line([0., 0.], [30., 30.], 4))
            .iter()
            .flatten()
            .all(|[x, y]| (x - y).abs() < 1e-4)
    );
    let (_, dot) = Live::new(Target::Page(1), [10.3, 20.], Instant::now()).finished();
    assert_eq!(dot.len(), 2);
    assert_eq!(dot[0], [snap(10.3), 20.]);
    assert!(dot[1][0] > dot[0][0] && dot[1][0] - dot[0][0] < 0.1);
    assert!(stroke_path(&dot, |[x, y]| point(px(x), px(y)), 1.5).is_some());
}

#[test]
fn the_eraser_removes_only_the_strokes_it_touches_and_takes_whole_strokes() {
    let mut notes = Notes::new(NotesKey("eraser".into()));
    let page = Target::Page(3);
    let lines = [
        line([100., 100.], [300., 100.], 20),
        line([100., 140.], [300., 140.], 20),
        line([100., 300.], [100., 500.], 20),
    ];
    for stroke in &lines {
        add_stroke(&mut notes, &page, stroke.clone()).unwrap();
    }
    add_stroke(&mut notes, &Target::Page(4), lines[0].clone()).unwrap();
    assert_eq!(notes.all().len(), 2, "one ink note a page");
    // Rubbing along the first line, 3.5 points under it (in reach with half its width) and 36.5 above the second:
    // only the first goes, whole; 4 points away is out of reach.
    assert!(erase(&mut notes, &page, [200., 104.], [210., 104.], 3.).is_empty());
    let removed = erase(&mut notes, &page, [200., 103.5], [210., 103.5], 3.);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].1, lines[0]);
    assert_eq!(page_strokes(&notes, 3).0, [lines[1].clone(), lines[2].clone()]);
    assert_eq!(page_strokes(&notes, 4).0.len(), 1, "another page's ink is untouched");
    // A fast drag between two events still takes a stroke it crossed between them.
    let crossed = erase(&mut notes, &page, [50., 400.], [150., 400.], 1.);
    assert_eq!(crossed.len(), 1);
    assert_eq!(crossed[0].1, lines[2]);
    // Nothing in reach, nothing taken.
    assert!(erase(&mut notes, &page, [500., 600.], [520., 620.], 6.).is_empty());
    // The last stroke rubbed out takes the page's ink note with it; putting them back brings it again, same id.
    let id = notes
        .all()
        .iter()
        .find(|note| note.page() == Some(3))
        .unwrap()
        .id
        .clone();
    let last = erase(&mut notes, &page, [200., 140.], [200., 140.], 1.);
    assert!(notes.get(&id).is_none());
    put_back(&mut notes, &page, last);
    put_back(&mut notes, &page, crossed);
    put_back(&mut notes, &page, removed);
    assert_eq!(notes.get(&id).unwrap().page(), Some(3));
    let mut back = page_strokes(&notes, 3).0;
    back.sort_by(|a, b| a[0][1].total_cmp(&b[0][1]).then(a[0][0].total_cmp(&b[0][0])));
    assert_eq!(back, lines);
    // Taking a stroke off takes the last one equal to it.
    take_off(&mut notes, &page, &lines[1]);
    assert_eq!(page_strokes(&notes, 3).0.len(), 2);
}

#[test]
fn a_page_shows_its_bitmap_with_only_the_strokes_it_lacks_as_paths() {
    let image = draw_bitmap(
        &vec![line([0., 0.], [10., 10.], 3)],
        1.5,
        [0., 0., 20., 20.],
        2.,
        PAGE_INK,
    )
    .unwrap();
    let old: Arc<Strokes> = Arc::new(vec![line([0., 0.], [10., 10.], 3)]);
    let bitmap = Bitmap {
        key: InkKey {
            key: Key {
                page: 0,
                bucket: 4,
                theme: Theme::Light,
            },
            tile: (0, 0),
        },
        rect: [0., 0., 20., 20.],
        image,
        strokes: old.clone(),
        used: 0,
    };
    // Fresh: no paths.
    let (shown, paths) = choose(Some(&bitmap), &old);
    assert!(shown.is_some() && paths.is_empty());
    // A stroke drawn since: the bitmap, and that stroke as a path.
    let more: Strokes = vec![old[0].clone(), line([5., 5.], [9., 1.], 3)];
    let (shown, paths) = choose(Some(&bitmap), &more);
    assert!(shown.is_some());
    assert_eq!(paths, &more[1..]);
    // A stroke rubbed out since: the bitmap is hidden and the strokes left are paths, until it is drawn again.
    let fewer: Strokes = Vec::new();
    let (shown, paths) = choose(Some(&bitmap), &fewer);
    assert!(shown.is_none() && paths.is_empty());
    let other: Strokes = vec![line([1., 1.], [2., 2.], 2)];
    let (shown, paths) = choose(Some(&bitmap), &other);
    assert!(shown.is_none());
    assert_eq!(paths, &other[..]);
    // However many strokes the chunk has, one rubbed out hides the bitmap that holds it.
    let many: Strokes = (0..200u64).map(|seed| scribble(seed, 4, [10., 10.], 5.)).collect();
    let rest: Strokes = many[1..].to_vec();
    let big = Bitmap {
        strokes: Arc::new(many.clone()),
        image: bitmap.image.clone(),
        ..bitmap
    };
    let (shown, paths) = choose(Some(&big), &rest);
    assert!(shown.is_none());
    assert_eq!(paths.len(), 199);
}

#[test]
fn a_page_is_split_into_chunks_by_tile_and_a_chunk_keeps_its_strokes_while_they_are_the_same() {
    let near = line([10., 10.], [40., 40.], 5);
    let far = line([500., 700.], [520., 720.], 5);
    let also_near = line([20., 80.], [90., 20.], 5);
    let chunks = split(vec![near.clone(), far.clone(), also_near.clone()], PEN_WIDTH, &[]);
    assert_eq!(chunks.len(), 2);
    assert_eq!(*chunks[0].strokes, vec![near.clone(), also_near.clone()]);
    assert_eq!(*chunks[1].strokes, vec![far.clone()]);
    // A stroke rubbed out of the far chunk leaves the near one the very same `Arc`.
    let again = split(vec![near.clone(), also_near.clone()], PEN_WIDTH, &chunks);
    assert_eq!(again.len(), 1);
    assert!(Arc::ptr_eq(&again[0].strokes, &chunks[0].strokes));
    // One drawn into the near chunk changes only that one.
    let more = split(
        vec![near, far, also_near, line([30., 30.], [60., 60.], 3)],
        PEN_WIDTH,
        &chunks,
    );
    assert!(!Arc::ptr_eq(&more[0].strokes, &chunks[0].strokes));
    assert!(Arc::ptr_eq(&more[1].strokes, &chunks[1].strokes));
    assert!(more[0].rect[0] < 10. && more[0].rect[2] > 60.);
}

#[test]
fn page_ink_is_near_black_on_light_and_stays_legible_on_sepia_and_dark() {
    // WCAG relative luminance and contrast.
    let luminance = |rgb: u32| {
        let channel = |shift: u32| {
            let value = ((rgb >> shift) & 0xFF) as f32 / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    };
    assert_eq!(ink_colour(Theme::Light), PAGE_INK);
    for theme in Theme::ALL {
        let (ink, paper) = (luminance(ink_colour(theme)), luminance(theme.paper()));
        let contrast = (ink.max(paper) + 0.05) / (ink.min(paper) + 0.05);
        assert!(contrast >= 7., "{theme:?}: ink on its paper {contrast:.1}:1");
    }
    // The bitmap's pixels are the ink's colour, coverage in alpha.
    let image = draw_bitmap(
        &vec![line([2., 10.], [18., 10.], 2)],
        2.,
        [0., 0., 20., 20.],
        1.,
        ink_colour(Theme::Dark),
    )
    .unwrap();
    let bytes = image.as_bytes(0).unwrap();
    let solid = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .find(|pixel| pixel[3] == 255)
        .expect("a solid pixel");
    let dark = ink_colour(Theme::Dark);
    assert_eq!(solid[..3], [dark as u8, (dark >> 8) as u8, (dark >> 16) as u8], "BGRA");
    assert!(
        bytes.as_chunks::<4>().0.iter().any(|pixel| pixel[3] == 0),
        "transparent off the stroke"
    );
}

/// The cost of each pointer event on a page that already holds a thousand strokes (60 points each), in this build:
/// the smoothing and the stroke being drawn built as a path, what each frame redraws of it. The finished strokes are
/// one bitmap, drawn off the UI thread, so their count adds nothing to an event. Debug builds give upper bounds.
#[test]
fn drawing_on_a_page_of_a_thousand_strokes_costs_well_under_a_frame_an_event() {
    let mut notes = Notes::new(NotesKey("latency".into()));
    let page = Target::Page(1);
    let thousand: Strokes = (0..1000u64)
        .map(|seed| {
            let start = [40. + (seed % 9) as f32 * 60., 60. + (seed % 40) as f32 * 17.];
            scribble(seed, 60, start, 40.)
                .into_iter()
                .map(|point| point.map(snap))
                .collect()
        })
        .collect();
    notes
        .add(Note::new(
            Kind::Ink {
                page: 1,
                ink: Ink {
                    width: PEN_WIDTH,
                    strokes: thousand.clone(),
                },
            },
            Hue::default(),
            None,
        ))
        .unwrap();
    let mut ink = PdfInk::default();
    let (chunks, width) = ink.chunks_of(&notes, 1);
    let strokes: Strokes = chunks.iter().flat_map(|chunk| chunk.strokes.iter().cloned()).collect();
    assert_eq!(strokes.len(), 1000);
    // The page's bitmap in one piece, as it was drawn before chunks (what a change redrew): a Letter page at Fit
    // width in a 720 px pane, Retina.
    let scale = 1.15 * 2.;
    let started = Instant::now();
    let rect = ink_rect(&strokes, width);
    let whole = draw_bitmap(&strokes, width, rect, scale, PAGE_INK).unwrap();
    let drawn_ms = started.elapsed().as_secs_f64() * 1000.;
    drop(whole);
    // The same page as chunks, each as the background draws it: a change redraws one of them.
    let mut chunk_ms = Vec::new();
    let bitmaps: Vec<Bitmap> = chunks
        .iter()
        .map(|chunk| {
            let started = Instant::now();
            let image = draw_bitmap(&chunk.strokes, width, chunk.rect, scale, PAGE_INK).unwrap();
            chunk_ms.push(started.elapsed().as_secs_f64() * 1000.);
            Bitmap {
                key: InkKey {
                    key: Key {
                        page: 0,
                        bucket: 0,
                        theme: Theme::Light,
                    },
                    tile: chunk.tile,
                },
                rect: chunk.rect,
                image,
                strokes: chunk.strokes.clone(),
                used: 0,
            }
        })
        .collect();
    let (chunk_total, chunk_max) = (
        chunk_ms.iter().sum::<f64>(),
        chunk_ms.iter().cloned().fold(0., f64::max),
    );
    let chunk_mean = chunk_total / chunk_ms.len() as f64;
    println!(
        "ink rebuild on a page of 1000 strokes (debug): one bitmap for the page {drawn_ms:.0} ms; as {} chunks, one \
         chunk {chunk_mean:.0} ms on average, {chunk_max:.0} ms at most, all of them {chunk_total:.0} ms",
        chunks.len()
    );
    // A stroke of 240 events at 120 Hz: each event smoothed and kept, then what a frame does for the page: its bitmap
    // and strokes looked up, and the stroke being drawn built as a path. The stroke is drawn `RUNS` times: a machine
    // busy with the other tests only ever adds to an event's time, so each event's least time over the runs is its
    // cost, and the asserts read those; the first run's own times are printed beside them.
    const RUNS: usize = 5;
    let path = scribble(77, 240, [300., 400.], 120.);
    let mut least = vec![f64::INFINITY; path.len() - 1];
    let mut first = Vec::new();
    let mut points = 0;
    for run in 0..RUNS {
        let mut live = Live::new(page.clone(), path[0], Instant::now());
        for (n, point) in path.iter().enumerate().skip(1) {
            let started = Instant::now();
            live.add_at(*point, n as f64 / 120., MIN_STEP / scale);
            let (chunks, _) = ink.chunks_of(&notes, 1);
            for (chunk, bitmap) in chunks.iter().zip(&bitmaps) {
                let (shown, lacking) = choose(Some(bitmap), &chunk.strokes);
                assert!(shown.is_some() && lacking.is_empty());
            }
            let built = stroke_path(&live.points, |[x, y]| gpui_kit::point(px(x * 1.15), px(y * 1.15)), 1.7);
            assert!(built.is_some());
            let ms = started.elapsed().as_secs_f64() * 1000.;
            least[n - 1] = least[n - 1].min(ms);
            if run == 0 {
                first.push(ms);
            }
        }
        points = live.points.len();
    }
    let sorted = |mut costs: Vec<f64>| {
        costs.sort_by(f64::total_cmp);
        costs
    };
    let (costs, first) = (sorted(least), sorted(first));
    let at = |costs: &[f64], share: f64| costs[((costs.len() - 1) as f64 * share) as usize];
    let mean = costs.iter().sum::<f64>() / costs.len() as f64;
    // The eraser's event: every stroke of the page tested against the pointer's move, its least time over the runs.
    let mut erase_ms = f64::INFINITY;
    for _ in 0..RUNS {
        let mut erasing = notes.clone();
        let started = Instant::now();
        let rubbed = erase(&mut erasing, &page, [5., 5.], [8., 8.], 6.);
        erase_ms = erase_ms.min(started.elapsed().as_secs_f64() * 1000.);
        assert!(rubbed.is_empty());
    }
    // What a frame would cost without the bitmap: every finished stroke built as a path.
    let started = Instant::now();
    let all = strokes
        .iter()
        .filter_map(|stroke| stroke_path(stroke, |[x, y]| gpui_kit::point(px(x), px(y)), 1.7))
        .count();
    let all_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(all, 1000);
    println!(
        "ink on a page of 1000 strokes, per pointer event (smoothing + the page's ink looked up + the live stroke \
         built as a path, {points} points at the end), least of {RUNS} runs: mean {mean:.3} ms, p50 {:.3} ms, p95 \
         {:.3} ms, max {:.3} ms (the first run alone: p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms); the eraser's hit test \
         over every stroke {erase_ms:.3} ms; the 1000 strokes drawn into one {}x{} bitmap (off the UI thread) \
         {drawn_ms:.0} ms; all 1000 as paths, as a frame without the bitmap would build them, {all_ms:.0} ms",
        at(&costs, 0.5),
        at(&costs, 0.95),
        at(&costs, 1.),
        at(&first, 0.5),
        at(&first, 0.95),
        at(&first, 1.),
        ((rect[2] - rect[0]) * scale).ceil(),
        ((rect[3] - rect[1]) * scale).ceil(),
    );
    // In a debug build: the typical event a quarter of a frame at 60 Hz, nearly every event under half of one, and the
    // eraser's within one. A real regression raises every run's times, so the least of them still catches it.
    assert!(at(&costs, 0.5) < 4., "p50 {:.3} ms an event", at(&costs, 0.5));
    assert!(at(&costs, 0.95) < 8., "p95 {:.3} ms an event", at(&costs, 0.95));
    assert!(mean < 4., "mean {mean:.3} ms an event");
    assert!(erase_ms < 16., "the eraser's event {erase_ms:.3} ms");
}

#[gpui_kit::test]
fn strokes_stay_put_through_zoom_and_every_layout_and_the_eraser_finds_them_there(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), crate::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", cx);
    // A line drawn across the first page, 25 events.
    let path = line([100., 200.], [400., 260.], 25);
    drag(&view, MarkupTool::Pen, 0, &path, cx);
    let kept = view.update(cx, |view, _| strokes(view, 1));
    assert_eq!(kept.len(), 1, "one stroke, on file page 1");
    let stroke = kept[0].clone();
    assert_eq!(
        stroke[0],
        [100., 200.],
        "it starts where it was pressed, in page points"
    );
    assert!(stroke.len() >= 10, "{} points", stroke.len());
    assert!(
        off_line(&stroke, path[0], path[24]) < 1.,
        "a straight hand draws a straight line"
    );
    let end = stroke.last().unwrap();
    assert!(
        (end[0] - 400.).hypot(end[1] - 260.) < 0.05,
        "it ends where the pen lifted: {end:?}"
    );
    let middle = stroke[stroke.len() / 2];
    // At another zoom, in a book, and one page at a time, the stroke is where it was drawn on the page: the eraser
    // pressed at that page point takes it, and ⌘Z puts it back.
    let erase_at_middle = |view: &Entity<FileView>, cx: &mut VisualTestContext| {
        drag(view, MarkupTool::Eraser, 0, &[middle], cx);
        assert!(view.update(cx, |view, _| strokes(view, 1)).is_empty(), "rubbed out");
        view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
        assert_eq!(
            view.update(cx, |view, _| strokes(view, 1)),
            std::slice::from_ref(&stroke),
            "put back as it was"
        );
        // A press a little off the stroke takes nothing.
        drag(view, MarkupTool::Eraser, 0, &[[middle[0], middle[1] + 30.]], cx);
        assert_eq!(view.update(cx, |view, _| strokes(view, 1)).len(), 1);
    };
    view.update(cx, |view, cx| view.zoom_canvas(Zoom::Scale(1.5), None, cx));
    frames(&view, cx);
    erase_at_middle(&view, cx);
    view.update(cx, |view, cx| view.set_mode(ReadMode::Book, cx));
    frames(&view, cx);
    erase_at_middle(&view, cx);
    view.update(cx, |view, cx| view.set_mode(ReadMode::OnePage, cx));
    for _ in 0..400 {
        frames(&view, cx);
        let drawn = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            pdf.drawn
                .as_ref()
                .is_some_and(|(sheets, _)| sheets.iter().any(|sheet| sheet.page == 1))
        });
        if drawn {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        pdf.image_bounds
            .set(Some(Bounds::new(point(px(20.), px(40.)), size(px(600.), px(800.)))));
    });
    erase_at_middle(&view, cx);
    // Its bitmap one page at a time is for the sheet's own scale.
    frames(&view, cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.notes.ink.bitmap_keys().len(), 1);
        assert_eq!(pdf.notes.ink.bitmap_keys()[0].page, 0);
    });
}

#[gpui_kit::test]
fn strokes_survive_a_theme_change_and_reopening_the_file(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("paper.pdf"), crate::pdf::tests::pdf(4)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "paper.pdf", cx);
    drag(&view, MarkupTool::Pen, 0, &line([80., 90.], [200., 300.], 12), cx);
    drag(&view, MarkupTool::Pen, 0, &line([300., 90.], [320., 400.], 12), cx);
    frames(&view, cx);
    let drawn = view.update(cx, |view, _| strokes(view, 1));
    assert_eq!(drawn.len(), 2);
    let light = view.update(cx, |view, _| pdf_of(view).notes.ink.bitmap_keys());
    assert_eq!(light.len(), 2, "one bitmap for each stroke's chunk");
    assert!(light.iter().all(|key| key.theme == Theme::Light));
    // On Dark pages the bitmap is drawn again in Dark's ink; the strokes are the same.
    view.update(cx, |view, cx| view.set_page_theme(Theme::Dark, cx));
    frames(&view, cx);
    view.update(cx, |view, _| {
        let keys = pdf_of(view).notes.ink.bitmap_keys();
        assert_eq!(keys.len(), 2, "the Light ones let go: {keys:?}");
        assert!(
            keys.iter()
                .all(|key| (key.theme, key.bucket) == (Theme::Dark, light[0].bucket))
        );
        assert_eq!(strokes(view, 1), drawn);
    });
    // Closed and opened again, the strokes come back exactly.
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    let again = open(&host, &dir, "paper.pdf", cx);
    let back = again.update(cx, |view, _| strokes(view, 1));
    assert_eq!(back, drawn);
    // And ⌘Z has nothing of the old view's to take back.
    again.update(cx, |view, cx| assert!(!view.undo_notes(cx)));
}

#[gpui_kit::test]
fn escape_cancels_a_stroke_being_drawn_then_puts_the_pen_down(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("paper.pdf"), crate::pdf::tests::pdf(4)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "paper.pdf", cx);
    drag(&view, MarkupTool::Pen, 0, &line([80., 90.], [200., 300.], 12), cx);
    view.update_in(cx, |view, window, cx| {
        // Pressed and dragged, not let go: Escape drops the stroke, and the pen stays in hand.
        let (from, to) = (at(view, 0, [100., 400.]), at(view, 0, [300., 420.]));
        view.ink_press(0, from, window, cx);
        view.ink_drag(to, true, cx);
        assert!(pdf_of(view).notes.ink.takes_escape());
        assert!(view.cancel_ink(cx));
        assert_eq!(strokes(view, 1).len(), 1, "only the stroke let go before");
        assert_eq!(pdf_of(view).notes.tool, MarkupTool::Pen);
        // The release that comes after keeps nothing.
        view.ink_drag(to, false, cx);
        assert_eq!(strokes(view, 1).len(), 1);
        // The eraser dragged over the stroke, then Escape: the stroke is back.
        view.toggle_ink_tool(MarkupTool::Eraser, window, cx);
        let point = strokes(view, 1)[0][3];
        let on = at(view, 0, point);
        view.ink_press(0, on, window, cx);
        assert!(strokes(view, 1).is_empty());
        assert!(view.cancel_ink(cx));
        assert_eq!(strokes(view, 1).len(), 1);
        // Then Escape puts the tool down, as any markup tool, and the next has nothing to do.
        assert!(!view.cancel_ink(cx));
        assert!(!pdf_of(view).notes.ink.takes_escape());
        assert!(pdf_of(view).notes.takes_escape());
        assert!(view.escape_note_tools(window, cx));
        assert_eq!(pdf_of(view).notes.tool, MarkupTool::None);
        assert!(!view.escape_note_tools(window, cx));
        // ⌘Z takes back the stroke kept; with nothing left it lets the key go on.
        assert!(view.undo_notes(cx));
        assert!(strokes(view, 1).is_empty());
        assert!(!view.undo_notes(cx));
    });
}

#[gpui_kit::test]
fn the_pen_draws_on_a_card_typed_in_in_the_cards_own_points_and_the_eraser_rubs_it_out(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("paper.pdf"), crate::pdf::tests::pdf(4)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "paper.pdf", cx);
    // A card stuck at 100, 120 on the first page, open to type in; the Pen taken from its strip.
    let id = view
        .update_in(cx, |view, window, cx| {
            view.place_note(1, [100., 120.], None, window, cx)
        })
        .expect("a card");
    view.update_in(cx, |view, window, cx| view.toggle_ink_tool(MarkupTool::Pen, window, cx));
    let on_card = |view: &mut FileView, point: [f32; 2]| {
        let pdf = pdf_of(view);
        let (place, _) = card_place(pdf, &id).expect("the card is shown");
        let origin = container_origin(pdf).expect("painted");
        let [x, y] = place.at(point);
        gpui_kit::point(origin.x + px(x), origin.y + px(y))
    };
    let scribble = line([20., 30.], [110., 60.], 10);
    let first = view.update(cx, |view, cx| {
        let pdf = pdf_of(view);
        let note = pdf.notes.notes.as_ref().unwrap().get(&id).unwrap().clone();
        assert!(
            card_surface(pdf, &note, 1., cx).is_some(),
            "the pen takes the card typed in"
        );
        on_card(view, scribble[0])
    });
    view.update_in(cx, |view, window, cx| {
        view.ink_press_on(Target::Card(id.clone()), first, window, cx)
    });
    for (n, point) in scribble.iter().enumerate().skip(1) {
        cx.executor().advance_clock(std::time::Duration::from_millis(8));
        view.update(cx, |view, cx| {
            let position = on_card(view, *point);
            view.ink_drag(position, n + 1 < scribble.len(), cx);
        });
    }
    let card_strokes = |view: &mut FileView| {
        let notes = pdf_of(view).notes.notes.as_ref().unwrap();
        notes.get(&id).unwrap().card.as_ref().unwrap().ink.strokes.clone()
    };
    view.update(cx, |view, _| {
        let drawn = card_strokes(view);
        assert_eq!(drawn.len(), 1, "the stroke is the card's");
        assert_eq!(drawn[0][0], [20., 30.], "in the card's own points");
        assert_eq!(*drawn[0].last().unwrap(), [110., 60.]);
        assert!(strokes(view, 1).is_empty(), "nothing on the page");
        assert!(pdf_of(view).notes.editing() == Some(&id), "still typed in");
    });
    // ⌘Z takes it back; drawn again, the Eraser on the card rubs it out.
    view.update(cx, |view, cx| {
        assert!(view.undo_notes(cx));
        assert!(card_strokes(view).is_empty());
    });
    view.update_in(cx, |view, window, cx| {
        let from = on_card(view, [20., 30.]);
        view.ink_press_on(Target::Card(id.clone()), from, window, cx);
        let to = on_card(view, [60., 80.]);
        view.ink_drag(to, false, cx);
        assert_eq!(card_strokes(view).len(), 1);
        view.toggle_ink_tool(MarkupTool::Eraser, window, cx);
        let on = on_card(view, [40., 55.]);
        view.ink_press_on(Target::Card(id.clone()), on, window, cx);
        view.ink_drag(on, false, cx);
        assert!(card_strokes(view).is_empty(), "rubbed out");
        assert!(view.undo_notes(cx));
        assert_eq!(card_strokes(view).len(), 1, "and back");
    });
}

/// A thousand scribbles of 60 points (none above 20 points down the page), as the latency test draws them.
fn thousand() -> Strokes {
    (0..1000u64)
        .map(|seed| {
            let start = [40. + (seed % 9) as f32 * 60., 60. + (seed % 40) as f32 * 17.];
            scribble(seed, 60, start, 40.)
                .into_iter()
                .map(|point| point.map(snap))
                .collect()
        })
        .collect()
}

/// A short line near the top of the page, clear of every scribble.
fn alone() -> Vec<[f32; 2]> {
    line([300., 8.], [340., 12.], 6)
}

/// Put `strokes` on page 1 as one ink note, as a document opened with them has.
fn ink_page_one(view: &Entity<FileView>, strokes: Strokes, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        let notes = pdf_of(view).notes.notes.as_mut().unwrap();
        notes
            .add(Note::new(
                Kind::Ink {
                    page: 1,
                    ink: Ink {
                        width: PEN_WIDTH,
                        strokes,
                    },
                },
                Hue::default(),
                None,
            ))
            .unwrap();
        view.notes_changed(cx);
    });
}

/// Draw frames until no bitmap is being drawn and every chunk shown has its own.
fn settle(view: &Entity<FileView>, cx: &mut VisualTestContext) {
    for _ in 0..3000 {
        frames(view, cx);
        if !view.update(cx, |view, _| pdf_of(view).notes.ink.is_building()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the ink bitmaps were never drawn");
}

/// What page `page` (from 0) paints of its ink as of now: the strokes of each bitmap shown, and the paths.
fn painted(view: &mut FileView, page: usize) -> (Vec<Arc<Strokes>>, Strokes) {
    let notes = &mut pdf_of(view).notes;
    let (chunks, _) = notes.ink.chunks_of(notes.notes.as_ref().unwrap(), page + 1);
    let mut bitmaps = Vec::new();
    let mut paths = Vec::new();
    for (bitmap, lacking) in shown_chunks(&notes.ink, page, &chunks) {
        bitmaps.extend(bitmap.map(|bitmap| bitmap.strokes.clone()));
        paths.extend_from_slice(lacking);
    }
    (bitmaps, paths)
}

#[gpui_kit::test]
fn an_erased_stroke_is_gone_the_next_frame_and_one_erase_redraws_one_chunk(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), crate::pdf::tests::pdf(4)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", cx);
    let mut all = thousand();
    all.push(alone());
    ink_page_one(&view, all, cx);
    settle(&view, cx);
    let before = view.update(cx, |view, _| pdf_of(view).notes.ink.chunk_images());
    assert!(before.len() > 10, "the page is chunks: {}", before.len());
    let (shown, paths) = view.update(cx, |view, _| painted(view, 0));
    assert_eq!(shown.len(), before.len());
    assert!(paths.is_empty(), "every chunk has its bitmap: {} paths", paths.len());
    // The eraser rubs out the one stroke, and the very next frame, before any bitmap is drawn again, paints it nowhere:
    // not in a bitmap, not as a path; the other chunks still show theirs.
    drag(&view, MarkupTool::Eraser, 0, &[[320., 10.]], cx);
    assert_eq!(view.update(cx, |view, _| strokes(view, 1)).len(), 1000);
    view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    view.update(cx, |view, _| {
        let (shown, paths) = painted(view, 0);
        assert!(!paths.contains(&alone()), "a path of the erased stroke");
        assert!(shown.iter().all(|strokes| !strokes.contains(&alone())), "its bitmap");
        assert_eq!(shown.len(), before.len() - 1, "only its chunk's bitmap is hidden");
        assert!(
            (1..64).contains(&paths.len()),
            "its chunk's strokes as paths: {}",
            paths.len()
        );
    });
    // Drawn again, one chunk's bitmap is new and the others are the very images they were.
    settle(&view, cx);
    let after = view.update(cx, |view, _| pdf_of(view).notes.ink.chunk_images());
    assert_eq!(after.len(), before.len());
    let redrawn: Vec<_> = after
        .iter()
        .filter(|(key, image)| !before.get(*key).is_some_and(|old| Arc::ptr_eq(old, image)))
        .collect();
    assert_eq!(redrawn.len(), 1, "one erase redraws one chunk");
    view.update(cx, |view, _| {
        let (shown, paths) = painted(view, 0);
        assert_eq!(shown.len(), after.len());
        assert!(paths.is_empty());
    });
    // Putting it back with ⌘Z redraws one chunk again, and the stroke shows at the next frame.
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    view.update(cx, |view, _| {
        let (shown, paths) = painted(view, 0);
        // Put back at the end of its chunk: the chunk's bitmap still holds the strokes before it, so it stays, and
        // only the stroke put back is a path.
        assert_eq!(paths, [alone()], "the stroke back as a path until its chunk is drawn");
        assert_eq!(shown.len(), after.len());
    });
    settle(&view, cx);
    let again = view.update(cx, |view, _| pdf_of(view).notes.ink.chunk_images());
    let redrawn = again
        .iter()
        .filter(|(key, image)| !after.get(*key).is_some_and(|old| Arc::ptr_eq(old, image)))
        .count();
    assert_eq!(redrawn, 1, "one stroke put back redraws one chunk");
}

#[gpui_kit::test]
fn the_chunk_bitmaps_are_held_under_the_cap_and_let_go_off_screen(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), crate::pdf::tests::pdf(30)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", cx);
    ink_page_one(&view, thousand(), cx);
    settle(&view, cx);
    let ink_held = |view: &Entity<FileView>, cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            view.pdf_held()
                .into_iter()
                .filter(|held| held.holder == Holder::NoteInk)
                .collect::<Vec<_>>()
        })
    };
    let images = view.update(cx, |view, _| pdf_of(view).notes.ink.chunk_images());
    let held = ink_held(&view, cx);
    assert!(held.len() > 10);
    assert_eq!(held.len(), images.len(), "every chunk's bitmap is counted by the cap");
    assert!(held.iter().all(|held| held.rank == Rank::Visible));
    let bytes: usize = images.values().map(|image| pdf_memory::bytes(image)).sum();
    assert_eq!(held.iter().map(|held| held.bytes).sum::<usize>(), bytes);
    // Under a cap of only what shows, the ink on screen included, everything held stays under it and the ink stays.
    let cap: usize = view
        .update(cx, |view, _| view.pdf_held())
        .iter()
        .filter(|held| held.rank == Rank::Visible)
        .map(|held| held.bytes)
        .sum();
    cx.update(|_, cx| pdf_memory::set_cap(cap, cx));
    // Where the reader counts (as each frame is prepared) everything held is under the cap; a page drawn ahead that
    // arrives meanwhile is let go at the next frame.
    view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    let all: usize = view.update(cx, |view, _| view.pdf_held().iter().map(|held| held.bytes).sum());
    let by_holder: Vec<_> = view
        .update(cx, |view, _| view.pdf_held())
        .iter()
        .map(|held| (held.holder, held.rank, held.bytes))
        .collect();
    assert!(all <= cap, "{all} held under a cap of {cap}: {by_holder:?}");
    assert_eq!(ink_held(&view, cx).len(), images.len(), "the ink on screen kept");
    cx.update(|_, cx| pdf_memory::set_cap(usize::MAX, cx));
    // Scrolled far from the page, every chunk's bitmap is let go and freed.
    let weak: Vec<_> = images.values().map(Arc::downgrade).collect();
    drop(images);
    let freed = super::super::pdf_canvas::FREED.with(std::cell::Cell::get);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let top = canvas.layout.as_ref().unwrap().pages[20][1];
        canvas.scroll_to((0., top));
    });
    frames(&view, cx);
    assert!(ink_held(&view, cx).is_empty(), "nothing held off screen");
    assert!(
        weak.iter().all(|image| image.upgrade().is_none()),
        "the bitmaps were let go"
    );
    assert!(super::super::pdf_canvas::FREED.with(std::cell::Cell::get) >= freed + weak.len());
    // Back on the page they are drawn again; the document going frees them all.
    view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().scroll_to((0., 0.)));
    settle(&view, cx);
    assert_eq!(ink_held(&view, cx).len(), weak.len());
    let last: Vec<_> = view
        .update(cx, |view, _| pdf_of(view).notes.ink.chunk_images())
        .values()
        .map(Arc::downgrade)
        .collect();
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    assert!(
        last.iter().all(|image| image.upgrade().is_none()),
        "the view going frees its ink"
    );
}

#[gpui_kit::test]
fn the_ink_bitmap_is_held_under_the_cap_and_let_go_off_screen(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), crate::pdf::tests::pdf(30)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", cx);
    drag(&view, MarkupTool::Pen, 0, &line([80., 90.], [500., 700.], 30), cx);
    frames(&view, cx);
    let ink_held = |view: &Entity<FileView>, cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            view.pdf_held()
                .into_iter()
                .filter(|held| held.holder == Holder::NoteInk)
                .collect::<Vec<_>>()
        })
    };
    // Counted by the cap as the note ink holder, on screen.
    let held = ink_held(&view, cx);
    assert_eq!(held.len(), 1, "one bitmap for the page");
    assert_eq!(held[0].rank, Rank::Visible);
    let first = Arc::downgrade(&view.update(cx, |view, _| pdf_of(view).notes.ink.bitmap_images()[0].clone()));
    assert_eq!(held[0].bytes, pdf_memory::bytes(&first.upgrade().unwrap()));
    // Smaller than the page's own drawing: it covers the strokes' box only.
    let page = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        pdf_memory::bytes(&canvas.drawn_images()[0])
    });
    assert!(held[0].bytes < page, "{} against a page of {page}", held[0].bytes);
    // Under a cap of only what shows, the ink on screen included, everything the reader holds stays under it: the
    // pages drawn ahead give way, never the ink.
    let all_held = view.update(cx, |view, _| view.pdf_held());
    let cap: usize = all_held
        .iter()
        .filter(|held| held.rank == Rank::Visible)
        .map(|held| held.bytes)
        .sum();
    assert!(
        all_held.iter().any(|held| held.rank != Rank::Visible),
        "pages drawn ahead before the cap: {all_held:?}"
    );
    cx.update(|_, cx| pdf_memory::set_cap(cap, cx));
    frames(&view, cx);
    let all: usize = view.update(cx, |view, _| view.pdf_held().iter().map(|held| held.bytes).sum());
    assert!(all <= cap, "{all} held under a cap of {cap}");
    assert_eq!(ink_held(&view, cx).len(), 1, "the ink on screen kept");
    cx.update(|_, cx| pdf_memory::set_cap(usize::MAX, cx));
    // A zoom draws it again at the new bucket; the old one leaves the GPU.
    let freed = super::super::pdf_canvas::FREED.with(std::cell::Cell::get);
    view.update(cx, |view, cx| view.zoom_canvas(Zoom::Scale(2.), None, cx));
    frames(&view, cx);
    let held = ink_held(&view, cx);
    assert_eq!(held.len(), 1);
    assert!(first.upgrade().is_none(), "the bitmap at the old zoom was let go");
    assert!(super::super::pdf_canvas::FREED.with(std::cell::Cell::get) > freed);
    let zoomed = Arc::downgrade(&view.update(cx, |view, _| pdf_of(view).notes.ink.bitmap_images()[0].clone()));
    // Scrolled far from the page, its bitmap is let go and freed.
    let freed = super::super::pdf_canvas::FREED.with(std::cell::Cell::get);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let top = canvas.layout.as_ref().unwrap().pages[20][1];
        canvas.scroll_to((0., top));
    });
    frames(&view, cx);
    assert!(ink_held(&view, cx).is_empty(), "nothing held off screen");
    assert!(zoomed.upgrade().is_none(), "the bitmap off screen was let go");
    assert!(super::super::pdf_canvas::FREED.with(std::cell::Cell::get) > freed);
    // Back on the page, it is drawn again; the document going frees it.
    view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().scroll_to((0., 0.)));
    frames(&view, cx);
    assert_eq!(ink_held(&view, cx).len(), 1);
    let last = Arc::downgrade(&view.update(cx, |view, _| pdf_of(view).notes.ink.bitmap_images()[0].clone()));
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    assert!(last.upgrade().is_none(), "the view going frees its ink");
}
