//! Smart zoom in the PDF reader: the trackpad's two-finger double tap (macOS) zooms to the block of text under the
//! pointer, so its lines fill the view's width, and a second double tap goes back to the zoom and place it came from.
//! The block is found from the page's glyph boxes: glyphs that share a line make a run, and the runs above and below
//! the one under the pointer join it while they keep its column and type size and the space between them stays about a
//! line's. Where there is no text near the pointer (a figure, a margin, a page whose text has not come yet) it zooms to
//! `FALLBACK_SCALE` at the pointer. The move glides (`motion::PANEL`, `motion::standard`) and holds still with reduced
//! motion. The system detects the gesture (it needs "Smart zoom" on in the Trackpad settings): it can't run in tests,
//! so the block finder, the toggle and the poses are plain functions.

use std::time::{Duration, Instant};

use super::super::pdf::PageGlyph;
use super::super::pdf_layout::{self as layout, Layout, Zoom};
use super::pdf_toolbar::TOOLBAR;
use super::*;

/// PROVISIONAL: the scale (logical pixels per point; 2 is 200%) at the pointer where there is no text block to fit.
pub(super) const FALLBACK_SCALE: f32 = 2.;
/// PROVISIONAL: a block never zooms past this, so a one-line caption does not fill the view.
const MAX_BLOCK_SCALE: f32 = 4.;
/// PROVISIONAL: room left on each side of the block, in logical pixels.
const SIDE_MARGIN: f32 = 12.;
/// PROVISIONAL: the glide to a block and back.
const GLIDE: Duration = crate::motion::PANEL;
/// PROVISIONAL: glyphs on one line are one run while no more than this many em apart; a column gutter is wider.
const RUN_GAP_EM: f32 = 1.2;
/// PROVISIONAL: a run joins the block while the space between is at most this many em of the block's type: a line's
/// leading, and a paragraph's, but not a heading's.
const LINE_GAP_EM: f32 = 0.9;
/// PROVISIONAL: the pointer finds a run this many em away at most (between two lines or paragraphs, beside a column).
const REACH_EM: f32 = 2.5;
/// A run joins a block when its type is within this ratio of the block's.
const SAME_SIZE: f32 = 1.35;
/// A second double tap goes back only while the scale is still the one the first landed on, within this share.
const SAME_SCALE: f32 = 0.03;

/// A document point, and where it sits in the view: `(x, y)` points from the top left of page `page` (from 0) is at
/// `(wx, wy)` logical pixels from the view's top left (toolbar included), with `scale` logical pixels per point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub(super) scale: f32,
    pub(super) page: usize,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) wx: f32,
    pub(super) wy: f32,
}

impl Pose {
    /// The pose `t` of the way from `self` to `to` (0 to 1): the scale moves by ratio, so a zoom feels even.
    fn between(self, to: Pose, t: f32) -> Pose {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Pose {
            scale: (self.scale.ln() + (to.scale.ln() - self.scale.ln()) * t).exp(),
            page: self.page,
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            wx: mix(self.wx, to.wx),
            wy: mix(self.wy, to.wy),
        }
    }
}

/// Where a smart zoom came from, to go back to: the zoom (a fit stays a fit) and the pose, and the scale it landed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Back {
    zoom: Zoom,
    pose: Pose,
    landed: f32,
}

/// The canvas's smart zoom: where to go back to, and the glide in flight (dropping it stops it).
#[derive(Default)]
pub(super) struct SmartZoom {
    back: Option<Back>,
    glide: Option<Task<()>>,
}

/// What a double tap does: the pose to glide to, what a second tap goes back to, and the zoom to take up once there.
#[derive(Debug, PartialEq)]
struct Plan {
    to: Pose,
    back: Option<Back>,
    finish: Option<Zoom>,
}

/// A run of glyphs on one line, as a box `[left, top, right, bottom]` in points, and its type size.
#[derive(Clone, Copy, Debug)]
struct Run {
    rect: [f32; 4],
    em: f32,
}

impl Run {
    fn union(self, other: Run) -> Run {
        let (a, b) = (self.rect, other.rect);
        Run {
            rect: [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
            em: self.em.max(other.em),
        }
    }

    fn width(&self) -> f32 {
        self.rect[2] - self.rect[0]
    }
}

/// Glyphs on one line, close enough to read as one run.
fn same_line(a: &Run, b: &Run) -> bool {
    let (a_box, b_box) = (a.rect, b.rect);
    let across = a_box[3].min(b_box[3]) - a_box[1].max(b_box[1]);
    let tall = (a_box[3] - a_box[1]).min(b_box[3] - b_box[1]);
    let gap = (b_box[0] - a_box[2]).max(a_box[0] - b_box[2]);
    across >= 0.6 * tall && gap <= RUN_GAP_EM * a.em.min(b.em)
}

/// The page's glyphs as runs, one per stretch of a line.
fn runs(glyphs: &[PageGlyph]) -> Vec<Run> {
    let mut next: Vec<Run> = Vec::new();
    for glyph in glyphs {
        let [left, top, right, bottom] = glyph.rect;
        let sound = [left, top, right, bottom].iter().all(|v| v.is_finite()) && right > left && bottom > top;
        if glyph.text.trim().is_empty() || !sound {
            continue;
        }
        let em = if glyph.em.is_finite() && glyph.em > 0. {
            glyph.em
        } else {
            bottom - top
        };
        let run = Run { rect: glyph.rect, em };
        match next.last_mut() {
            Some(last) if same_line(last, &run) => *last = last.union(run),
            _ => next.push(run),
        }
    }
    // A page that draws its text out of order leaves one line in pieces: join those.
    let mut runs: Vec<Run> = Vec::new();
    for run in next {
        match runs.iter_mut().find(|other| same_line(other, &run)) {
            Some(other) => *other = other.union(run),
            None => runs.push(run),
        }
    }
    runs
}

/// How far the point `(x, y)` is from `rect`: 0 inside it.
fn away(rect: [f32; 4], x: f32, y: f32) -> f32 {
    let dx = (rect[0] - x).max(x - rect[2]).max(0.);
    let dy = (rect[1] - y).max(y - rect[3]).max(0.);
    dx.hypot(dy)
}

/// Whether `run` joins the block `block` of type size `em`: the same size of type, in the same column (it overlaps at
/// least half of the narrower), and no more than a line or paragraph gap away.
fn joins(block: [f32; 4], em: f32, run: &Run) -> bool {
    let size = run.em / em;
    if !(1. / SAME_SIZE..=SAME_SIZE).contains(&size) {
        return false;
    }
    let overlap = block[2].min(run.rect[2]) - block[0].max(run.rect[0]);
    if overlap < 0.5 * (block[2] - block[0]).min(run.width()) {
        return false;
    }
    let gap = (run.rect[1] - block[3]).max(block[1] - run.rect[3]);
    gap <= LINE_GAP_EM * em
}

/// The box `[left, top, right, bottom]` (points) of the block of text at `(x, y)` on a page: the paragraph or column
/// the glyphs give, or None when no text is near.
pub(super) fn text_block(glyphs: &[PageGlyph], x: f32, y: f32) -> Option<[f32; 4]> {
    let runs = runs(glyphs);
    let (seed, near) = runs
        .iter()
        .enumerate()
        .map(|(n, run)| (n, away(run.rect, x, y)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if near > REACH_EM * runs[seed].em {
        return None;
    }
    let em = runs[seed].em;
    let mut block = runs[seed].rect;
    let mut taken = vec![false; runs.len()];
    taken[seed] = true;
    loop {
        let mut grew = false;
        for (n, run) in runs.iter().enumerate() {
            if !taken[n] && joins(block, em, run) {
                taken[n] = true;
                grew = true;
                block = [
                    block[0].min(run.rect[0]),
                    block[1].min(run.rect[1]),
                    block[2].max(run.rect[2]),
                    block[3].max(run.rect[3]),
                ];
            }
        }
        if !grew {
            return Some(block);
        }
    }
}

/// The pose that shows the block at `here` with its lines across the view (`view`, toolbar included): centred when it
/// fits the view's height, else keeping the pointer's line where it is. Without a block, `FALLBACK_SCALE` at the pointer.
fn target(here: Pose, glyphs: Option<&[PageGlyph]>, view: (f32, f32)) -> Pose {
    let Some(block) = glyphs.and_then(|glyphs| text_block(glyphs, here.x, here.y)) else {
        return Pose {
            scale: FALLBACK_SCALE,
            ..here
        };
    };
    let scale = ((view.0 - 2. * SIDE_MARGIN) / (block[2] - block[0])).clamp(layout::MIN_SCALE, MAX_BLOCK_SCALE);
    let below = view.1 - TOOLBAR;
    let (y, wy) = if (block[3] - block[1]) * scale <= below - 2. * SIDE_MARGIN {
        ((block[1] + block[3]) / 2., TOOLBAR + below / 2.)
    } else {
        (
            here.y.clamp(block[1], block[3]),
            here.wy.clamp(TOOLBAR + SIDE_MARGIN, view.1 - SIDE_MARGIN),
        )
    };
    Pose {
        scale,
        page: here.page,
        x: (block[0] + block[2]) / 2.,
        y,
        wx: view.0 / 2.,
        wy,
    }
}

/// What a double tap at `here` does. A second one, while the scale is still the one the first landed on, goes back
/// (wherever the pointer is: landing centres the block, so the pointer may now be over another page or the gap); any
/// other zooms to the block and remembers where it came from. `zoom` is the zoom now; `glyphs` the pointer's page's.
fn plan(back: Option<Back>, here: Pose, zoom: Zoom, glyphs: Option<&[PageGlyph]>, view: (f32, f32)) -> Plan {
    if let Some(back) = back
        && (here.scale / back.landed - 1.).abs() <= SAME_SCALE
    {
        return Plan {
            to: back.pose,
            back: None,
            finish: Some(back.zoom),
        };
    }
    let to = target(here, glyphs, view);
    Plan {
        to,
        back: Some(Back {
            zoom,
            pose: here,
            landed: to.scale,
        }),
        finish: None,
    }
}

/// The scroll (positive) that puts `pose`'s point at its place in a view of `view` size, kept within the canvas.
fn scroll_for(layout: &Layout, pose: Pose, view: (f32, f32)) -> (f32, f32) {
    let (x, y) = layout.place(pose.page, pose.x, pose.y);
    (
        (x - pose.wx).clamp(0., (layout.width - view.0).max(0.)),
        (y - pose.wy).clamp(0., (layout.height - view.1).max(0.)),
    )
}

impl FileView {
    /// A smart zoom (two-finger double tap) at `position` (window pixels).
    pub(super) fn smart_zoom(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let fallback = self.width;
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        if pdf.mode == ReadMode::OnePage {
            return;
        }
        let zoom = pdf.zoom;
        let Some(canvas) = pdf.canvas.as_mut() else {
            return;
        };
        let (Some(scale), Some(origin), Some((page, x, y))) = (
            canvas.layout.as_ref().map(|layout| layout.scale),
            canvas.view.get().map(|bounds| bounds.origin),
            canvas.locate(position),
        ) else {
            return;
        };
        let here = Pose {
            scale,
            page,
            x,
            y,
            wx: f32::from(position.x - origin.x),
            wy: f32::from(position.y - origin.y),
        };
        let text = canvas.texts.get(&page).cloned();
        let plan = plan(
            canvas.smart.back,
            here,
            zoom,
            text.as_ref().map(|text| text.glyphs.as_slice()),
            canvas.view_size(fallback),
        );
        canvas.smart.back = plan.back;
        if cx.reduce_motion() {
            canvas.smart.glide = None;
            self.land(plan.to, plan.finish, cx);
            return;
        }
        let (to, finish) = (plan.to, plan.finish);
        let task = cx.spawn(async move |this, cx| {
            let start = Instant::now();
            loop {
                let t = (start.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.);
                let pose = here.between(to, crate::motion::standard(t));
                let done = t >= 1.;
                let moved = this.update(cx, |this, cx| {
                    if done {
                        this.land(to, finish, cx);
                    } else {
                        this.show_pose(pose, cx);
                    }
                });
                if done || moved.is_err() {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis((1000. / crate::motion::LOOP_FPS) as u64))
                    .await;
            }
        });
        if let Some(canvas) = self.canvas_mut() {
            canvas.smart.glide = Some(task);
        }
    }

    /// Show `pose`: zoom to its scale, then scroll its point to its place.
    fn show_pose(&mut self, pose: Pose, cx: &mut Context<Self>) {
        self.zoom_canvas(Zoom::Scale(pose.scale), None, cx);
        let fallback = self.width;
        if let Some(canvas) = self.canvas_mut()
            && let Some(layout) = canvas.layout.as_ref()
        {
            let scroll = scroll_for(layout, pose, canvas.view_size(fallback));
            canvas.scroll_to(scroll);
        }
    }

    /// End at `pose`, and take up `finish` (the zoom a return goes back to: a fit is a fit again).
    fn land(&mut self, pose: Pose, finish: Option<Zoom>, cx: &mut Context<Self>) {
        self.show_pose(pose, cx);
        if let Some(zoom) = finish
            && let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &mut self.state
        {
            pdf.zoom = zoom;
        }
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    /// `n` words of one line from `x0` to `x1` at `top`, 4 points apart, in type `em` tall.
    fn line(top: f32, x0: f32, x1: f32, n: usize, em: f32) -> Vec<PageGlyph> {
        let width = ((x1 - x0) - 4. * (n as f32 - 1.)) / n as f32;
        (0..n)
            .map(|i| {
                let left = x0 + i as f32 * (width + 4.);
                PageGlyph {
                    text: "word".into(),
                    rect: [left, top, left + width, top + em],
                    em,
                }
            })
            .collect()
    }

    /// A page of two columns (50 to 250 and 300 to 500), a heading over the left one in larger type, and in the left
    /// column two paragraphs of three and two lines with a wide space between them.
    fn page() -> Vec<PageGlyph> {
        let mut glyphs = line(60., 50., 250., 2, 16.);
        for top in [100., 112., 124.] {
            glyphs.extend(line(top, 50., 250., 4, 10.));
        }
        for top in [160., 172.] {
            glyphs.extend(line(top, 50., 250., 4, 10.));
        }
        for top in [100., 112., 124., 136.] {
            glyphs.extend(line(top, 300., 500., 4, 10.));
        }
        glyphs
    }

    #[test]
    fn the_block_under_the_pointer_is_the_paragraph_and_not_the_next_column() {
        assert_eq!(text_block(&page(), 120., 118.), Some([50., 100., 250., 134.]));
        assert_eq!(text_block(&page(), 400., 130.), Some([300., 100., 500., 146.]));
    }

    #[test]
    fn a_wide_gap_ends_a_block_and_a_larger_type_is_its_own() {
        assert_eq!(text_block(&page(), 120., 165.), Some([50., 160., 250., 182.]));
        assert_eq!(text_block(&page(), 100., 66.), Some([50., 60., 250., 76.]));
    }

    #[test]
    fn a_pointer_between_lines_or_beside_a_column_still_finds_its_block() {
        assert_eq!(text_block(&page(), 120., 147.), Some([50., 100., 250., 134.]));
        assert_eq!(text_block(&page(), 268., 110.), Some([50., 100., 250., 134.]));
    }

    #[test]
    fn a_pointer_far_from_any_text_finds_no_block() {
        assert_eq!(text_block(&page(), 120., 600.), None);
        assert_eq!(text_block(&[], 120., 118.), None);
    }

    #[test]
    fn spaces_and_unsound_boxes_are_left_out() {
        let mut glyphs = line(100., 50., 250., 4, 10.);
        glyphs.push(PageGlyph {
            text: " ".into(),
            rect: [250., 100., 600., 110.],
            em: 10.,
        });
        glyphs.push(PageGlyph {
            text: "x".into(),
            rect: [f32::NAN, 0., 1., 1.],
            em: 10.,
        });
        assert_eq!(text_block(&glyphs, 100., 105.), Some([50., 100., 250., 110.]));
    }

    #[test]
    fn a_line_drawn_in_pieces_out_of_order_is_one_run() {
        let mut glyphs = line(100., 50., 100., 2, 10.);
        glyphs.extend(line(112., 50., 250., 4, 10.));
        glyphs.extend(line(100., 104., 250., 2, 10.));
        assert_eq!(text_block(&glyphs, 60., 105.), Some([50., 100., 250., 122.]));
    }

    fn here(scale: f32) -> Pose {
        Pose {
            scale,
            page: 0,
            x: 120.,
            y: 118.,
            wx: 300.,
            wy: 400.,
        }
    }

    const VIEW: (f32, f32) = (600., 800.);

    #[test]
    fn a_block_that_fits_the_view_is_centred_across_it_at_the_scale_that_fills_the_width() {
        let to = target(here(1.), Some(&page()), VIEW);
        assert!((to.scale - (600. - 24.) / 200.).abs() < 1e-4);
        assert_eq!((to.page, to.x, to.y), (0, 150., 117.));
        assert_eq!(to.wx, 300.);
        assert_eq!(to.wy, TOOLBAR + (800. - TOOLBAR) / 2.);
    }

    #[test]
    fn a_block_too_tall_for_the_view_keeps_the_pointers_line_where_it_is() {
        let tall: Vec<PageGlyph> = (0..40)
            .flat_map(|n| line(100. + 12. * n as f32, 50., 250., 4, 10.))
            .collect();
        let to = target(here(1.), Some(&tall), VIEW);
        assert_eq!((to.y, to.wy), (118., 400.));
    }

    #[test]
    fn a_small_block_never_zooms_past_the_cap() {
        let on_the_word = Pose {
            x: 60.,
            y: 105.,
            ..here(1.)
        };
        let to = target(on_the_word, Some(&line(100., 50., 90., 1, 10.)), VIEW);
        assert_eq!(to.scale, MAX_BLOCK_SCALE);
    }

    #[test]
    fn with_no_block_it_zooms_to_the_fallback_scale_at_the_pointer() {
        let to = target(here(1.), None, VIEW);
        assert_eq!(
            to,
            Pose {
                scale: FALLBACK_SCALE,
                ..here(1.)
            }
        );
        assert_eq!(target(here(1.), Some(&page()[..0]), VIEW), to);
    }

    #[test]
    fn a_second_double_tap_goes_back_to_the_first_zoom_and_a_third_goes_again() {
        let first = plan(None, here(1.25), Zoom::FitWidth, Some(&page()), VIEW);
        assert_eq!(first.finish, None);
        let back = first.back.expect("the first tap remembers where it came from");
        assert_eq!((back.zoom, back.pose), (Zoom::FitWidth, here(1.25)));

        let landed = Pose {
            scale: first.to.scale,
            ..here(1.)
        };
        let second = plan(first.back, landed, Zoom::Scale(first.to.scale), Some(&page()), VIEW);
        assert_eq!(second.to, here(1.25));
        assert_eq!(second.finish, Some(Zoom::FitWidth));
        assert_eq!(second.back, None);

        let third = plan(second.back, here(1.25), Zoom::FitWidth, Some(&page()), VIEW);
        assert_eq!(third.to, first.to);
    }

    #[test]
    fn a_double_tap_after_zooming_by_hand_zooms_in_again() {
        let first = plan(None, here(1.), Zoom::FitWidth, Some(&page()), VIEW);
        let by_hand = Pose {
            scale: first.to.scale * 1.5,
            ..here(1.)
        };
        let again = plan(first.back, by_hand, Zoom::Scale(by_hand.scale), Some(&page()), VIEW);
        assert_eq!(again.finish, None);
        assert_eq!(again.back.map(|back| back.pose), Some(by_hand));
    }

    #[test]
    fn a_second_double_tap_goes_back_even_with_the_pointer_over_another_page() {
        // Landing centres the block, so the pointer can end up over the page before it or the gap.
        let first = plan(None, here(1.), Zoom::FitWidth, Some(&page()), VIEW);
        let elsewhere = Pose {
            scale: first.to.scale,
            page: 3,
            ..here(1.)
        };
        let back = plan(first.back, elsewhere, Zoom::Scale(elsewhere.scale), None, VIEW);
        assert_eq!(back.finish, Some(Zoom::FitWidth));
        assert_eq!(back.to, here(1.));
    }

    #[test]
    fn the_glide_starts_and_ends_on_its_poses_and_moves_the_scale_by_ratio() {
        let (a, b) = (
            here(1.),
            Pose {
                scale: 4.,
                x: 150.,
                wx: 100.,
                ..here(1.)
            },
        );
        assert_eq!(a.between(b, 0.), a);
        let end = a.between(b, 1.);
        assert!((end.scale - 4.).abs() < 1e-4);
        assert_eq!((end.x, end.y, end.wx, end.wy), (b.x, b.y, b.wx, b.wy));
        let middle = a.between(b, 0.5);
        assert!((middle.scale - 2.).abs() < 1e-4);
        assert_eq!((middle.x, middle.wx), (135., 200.));
    }

    #[test]
    fn the_scroll_puts_the_point_at_its_place_and_stays_inside_the_canvas() {
        let layout = Layout::new(&[(612., 792.)], 2., false, 600.).below(TOOLBAR);
        let pose = Pose {
            scale: 2.,
            page: 0,
            x: 306.,
            y: 400.,
            wx: 300.,
            wy: 400.,
        };
        let (x, y) = layout.place(0, 306., 400.);
        assert_eq!(
            scroll_for(&layout, pose, VIEW),
            ((x - 300.).clamp(0., layout.width - 600.), y - 400.)
        );
        let corner = Pose { x: 0., y: 0., ..pose };
        assert_eq!(scroll_for(&layout, corner, VIEW), (0., 0.));
        let far = Pose {
            x: 612.,
            y: 792.,
            wx: 0.,
            wy: 0.,
            ..pose
        };
        assert_eq!(
            scroll_for(&layout, far, VIEW),
            (layout.width - 600., layout.height - 800.)
        );
    }
}
