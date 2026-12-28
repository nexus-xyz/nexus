//! The PDF reader's page memory. Every page image the reader holds, in every PDF open and in every layout, is counted at
//! one point, `FileView::hold_pdf_images`, once each frame is prepared; together they stay under one hard cap, `CAP`.
//! Past it the reader lets go of what is off screen first, least recently shown first, then of the pages drawn ahead
//! around the view, farthest first; never of a page on screen. The pages on screen alone never ask for more than the
//! cap: past it they draw smaller (`steps_down`). A page around the view is asked for only while it fits under the cap
//! (`FileView::prepare_canvas`), so a page let go for the cap is not drawn again at once.
//!
//! The other PDFs open count too. When the one read needs the room, they let go of what they hold before it lets go of
//! its own (`make_room`): all of it once they have not painted for `STALE` (a tab behind another), else what they hold
//! off screen.
//!
//! Hayro also keeps up to 128 MiB of decoded image data per render cache outside the page budget.
//! The reader drops these buffers when it renews the cache after `CACHE_DRAWS` draws.
//!
//! A tripwire watches the whole process: every `WATCH_EVERY` it reads the process's memory, and when it passes
//! `TRIPWIRE` it logs what the reader holds, per holder; once per crossing, quiet below it.
//!
//! **Images of a new kind** (note renders, say) come under the cap like this: add a `Holder` for them, list each one
//! in `PdfPages::held` with its `Rank` and a `Slot` naming it, let it go by that slot in `PdfPages::let_go`, and free
//! what is let go with `free_image`. The cap then covers them, and the tripwire's log names them.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::super::pdf_engine::{Key, TileKey, bucket_scale};
use super::pdf_canvas::free_image;
use super::pdf_ink::InkKey;
use super::*;

/// The most memory the reader's page images take, in bytes, across every PDF open and every holder: about 130 pages
/// at 100% on a Retina screen.
pub(super) const CAP: usize = 1024 * 1024 * 1024;

/// The process memory past which the tripwire logs what the reader holds.
pub(super) const TRIPWIRE: u64 = 4 * 1024 * 1024 * 1024;

/// How often the tripwire reads the process's memory: one system call.
const WATCH_EVERY: Duration = Duration::from_secs(10);

/// A PDF view that has not painted for this long is not on screen (a tab behind another, a closed pane): when the one
/// read needs the room it lets go of everything it holds, what it last showed included.
const STALE: Duration = Duration::from_secs(2);

/// What holds a page image, as the tripwire's log names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Holder {
    /// The canvas's drawings (Continuous and Book), in the page theme shown.
    Drawings,
    /// A drawing kept only for the link preview's band.
    Preview,
    /// One page at a time: the pages shown, those turning over, and those painted last frame.
    OnePage,
    /// Let go (another theme's drawings, a page drawn again), freed from the GPU at the next frame.
    LetGo,
    /// Ink drawn on a page: one bitmap per page and zoom bucket (`pdf_marks.rs`, `PdfNotes::held_ink`).
    NoteInk,
    /// Tiles of the pages past the size cap, at the true zoom over the capped drawing (`pdf_tiles.rs`).
    Tiles,
}

impl Holder {
    const ALL: [Holder; 6] = [
        Holder::Drawings,
        Holder::Preview,
        Holder::OnePage,
        Holder::LetGo,
        Holder::NoteInk,
        Holder::Tiles,
    ];

    fn name(self) -> &'static str {
        match self {
            Holder::Drawings => "drawings",
            Holder::Preview => "link preview",
            Holder::OnePage => "one page",
            Holder::LetGo => "let go",
            Holder::NoteInk => "note ink",
            Holder::Tiles => "tiles",
        }
    }
}

/// How much an image matters now, least first: the order the cap lets them go in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    /// Not shown: a page scrolled away, a drawing at another zoom, a view not on screen.
    Off,
    /// Shown around the view, drawn ahead of a scroll, or standing in for a sharper drawing on its way.
    Ahead,
    /// On screen: a page in view, the link preview's band, the page one page at a time shows. Never let go for the cap.
    Visible,
}

/// Which image, for its holder to let it go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// A canvas drawing.
    Drawing(Key),
    /// One chunk of a page's ink bitmaps at a zoom bucket and theme (`PdfNotes::let_go_ink`).
    #[allow(dead_code, reason = "the ink feature holds these")]
    NoteInk(InkKey),
    /// One tile of a page past the size cap (`Canvas::let_go_tile`).
    Tile(TileKey),
    /// Counted, but not let go by the cap: one page at a time keeps only what it shows, and what is let go already
    /// leaves at the next frame.
    Fixed,
}

/// One page image the reader holds: which, what holds it, its bytes, how much it matters, and its place among those of
/// its rank (lower goes first: the least recently shown, the farthest from the view).
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub slot: Slot,
    pub holder: Holder,
    pub bytes: usize,
    pub rank: Rank,
    pub order: u64,
}

/// An image's bytes in memory: BGRA, four a pixel.
pub(super) fn bytes(image: &RenderImage) -> usize {
    let size = image.size(0);
    (size.width.0.max(0) as usize) * (size.height.0.max(0) as usize) * 4
}

/// The bytes a page of `size` points takes drawn at `bucket`, never fewer than it will.
pub(super) fn page_bytes(size: (f32, f32), bucket: i32) -> usize {
    let scale = bucket_scale(bucket);
    (size.0 * scale).ceil() as usize * (size.1 * scale).ceil() as usize * 4
}

/// How many buckets smaller the pages in view draw so they fit `cap` together: `cost` is their bytes that many steps
/// smaller. None while they fit as asked.
pub(super) fn steps_down(cost: impl Fn(i32) -> usize, cap: usize) -> i32 {
    // 40 steps are a thousandth of the size: a page that does not fit then has no pixels to lose.
    (0..40).find(|&step| cost(step) <= cap).unwrap_or(40)
}

/// What to let go of `held` so they and the `elsewhere` bytes other views hold fit `cap`, and what is off screen fits
/// the view's own `budget` (the drawings kept to scroll back to): off screen first, least recently shown first; then
/// what is drawn ahead, stand-ins first, then farthest from the view first. Never what is visible, nor a fixed slot.
pub(super) fn let_go(held: &[Held], elsewhere: usize, cap: usize, budget: usize) -> Vec<Slot> {
    let mut total: usize = held.iter().map(|held| held.bytes).sum();
    let mut order: Vec<&Held> = held
        .iter()
        .filter(|held| held.rank != Rank::Visible && held.slot != Slot::Fixed)
        .collect();
    order.sort_by_key(|held| (held.rank, held.order));
    let mut gone = Vec::new();
    for held in order {
        let over_cap = total + elsewhere > cap;
        let over_budget = held.rank == Rank::Off && total > budget;
        if over_cap || over_budget {
            total -= held.bytes;
            gone.push(held.slot);
        }
    }
    gone
}

/// Notes each time the process's memory passes `TRIPWIRE`. Once past, it notes it again only after the process has
/// fallen back under nine tenths of it, so memory that hovers at the line logs once.
#[derive(Default)]
pub(super) struct Tripwire {
    above: bool,
}

impl Tripwire {
    /// The process holds `bytes` now: whether it has just passed the line.
    pub(super) fn passed(&mut self, bytes: u64) -> bool {
        if self.above {
            self.above = bytes >= TRIPWIRE / 10 * 9;
            false
        } else {
            self.above = bytes >= TRIPWIRE;
            self.above
        }
    }
}

/// The process's memory, in bytes: its physical footprint (what Activity Monitor shows as Memory, compressed pages
/// included) and its resident size. None where it cannot be read.
fn process_memory() -> Option<(u64, u64)> {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        }
        // `rusage_info_v2`: after a 16-byte id and six counters, `ri_resident_size` and `ri_phys_footprint`.
        let mut info = [0u64; 32];
        // SAFETY: flavor 2 (RUSAGE_INFO_V2) writes its 160 bytes, inside the 256 given.
        let read = unsafe { proc_pid_rusage(std::process::id() as i32, 2, info.as_mut_ptr()) };
        (read == 0).then_some((info[9], info[8]))
    }
    #[cfg(target_os = "linux")]
    {
        // Resident memory, in kB, from the kernel's own account of the process.
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let resident = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))?
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse::<u64>()
            .ok()?
            * 1024;
        Some((resident, resident))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// A PDF view the cap counts, and when it last painted.
struct Watched {
    id: EntityId,
    view: WeakEntity<FileView>,
    painted: Instant,
}

/// The PDF views the cap counts, the tripwire's state, and the cap (tests set a smaller one).
#[derive(Default)]
struct Registry {
    views: Vec<Watched>,
    watching: bool,
    tripwire: Tripwire,
    cap: Option<usize>,
}

/// The app's page memory: every PDF view that holds page images.
#[derive(Default)]
pub(super) struct PdfMemory(RefCell<Registry>);

impl Global for PdfMemory {}

fn registry(cx: &mut App) -> &PdfMemory {
    if cx.try_global::<PdfMemory>().is_none() {
        cx.set_global(PdfMemory::default());
    }
    cx.global::<PdfMemory>()
}

/// The cap in force: `CAP`, or the one a test set.
fn cap(cx: &mut App) -> usize {
    registry(cx).0.borrow().cap.unwrap_or(CAP)
}

/// Tests: hold the reader to `cap` bytes instead of `CAP`, to reach it with a few pages.
#[cfg(test)]
pub(super) fn set_cap(cap: usize, cx: &mut App) {
    registry(cx).0.borrow_mut().cap = Some(cap);
}

/// The bytes the other PDF views hold than `id`, forgetting the views gone.
fn elsewhere(id: EntityId, cx: &mut App) -> usize {
    let others: Vec<WeakEntity<FileView>> = {
        let mut registry = registry(cx).0.borrow_mut();
        registry.views.retain(|watched| watched.view.upgrade().is_some());
        registry
            .views
            .iter()
            .filter(|watched| watched.id != id)
            .map(|watched| watched.view.clone())
            .collect()
    };
    others
        .iter()
        .filter_map(|view| view.upgrade())
        .map(|view| view.read(cx).pdf_held().iter().map(|held| held.bytes).sum::<usize>())
        .sum()
}

/// Ask the other PDF views than `id` to let go of `need` bytes, those not on screen first; answers how many they did.
fn make_room(id: EntityId, need: usize, cx: &mut App) -> usize {
    let now = cx.background_executor().now();
    let mut others: Vec<(WeakEntity<FileView>, bool)> = registry(cx)
        .0
        .borrow()
        .views
        .iter()
        .filter(|watched| watched.id != id)
        .map(|watched| {
            let stale = now.saturating_duration_since(watched.painted) >= STALE;
            (watched.view.clone(), stale)
        })
        .collect();
    others.sort_by_key(|(_, stale)| !stale);
    let mut freed = 0;
    for (view, stale) in others {
        if freed >= need {
            break;
        }
        freed += view
            .update(cx, |view, cx| view.trim_pdf_images(need - freed, stale, cx))
            .unwrap_or(0);
    }
    freed
}

/// The room view `id`'s canvas has for its drawings this frame, in bytes: the cap less what the other PDF views and
/// its own `fixed` images (one page at a time, those let go) hold. When the pages around the view need `wanted` bytes
/// and there is less, the other views let go of theirs first. It may be less than the pages in view take.
pub(super) fn room(id: EntityId, fixed: usize, wanted: usize, cx: &mut App) -> usize {
    let cap = cap(cx);
    let mut taken = fixed + elsewhere(id, cx);
    if wanted + taken > cap && make_room(id, wanted + taken - cap, cx) > 0 {
        taken = fixed + elsewhere(id, cx);
    }
    cap.saturating_sub(taken)
}

/// The bytes of the images in `held` the cap counts but cannot let go.
pub(super) fn fixed(held: &[Held]) -> usize {
    held.iter()
        .filter(|held| held.slot == Slot::Fixed)
        .map(|held| held.bytes)
        .sum()
}

/// The steps smaller the pages in view draw so they alone fit the cap: `cost` is their bytes that many steps smaller.
pub(super) fn shrink(cost: impl Fn(i32) -> usize, cx: &mut App) -> i32 {
    let cap = cap(cx);
    steps_down(cost, cap)
}

/// View `id` painted its PDF now: count it, and start the tripwire with the first one.
fn painted(id: EntityId, view: WeakEntity<FileView>, cx: &mut App) {
    let now = cx.background_executor().now();
    let start = {
        let mut registry = registry(cx).0.borrow_mut();
        match registry.views.iter_mut().find(|watched| watched.id == id) {
            Some(watched) => watched.painted = now,
            None => registry.views.push(Watched { id, view, painted: now }),
        }
        // UI tests run on a deterministic clock, where a timer that never ends would keep firing.
        let start = !registry.watching && !cfg!(any(test, feature = "test-support"));
        registry.watching |= start;
        start
    };
    if start {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(WATCH_EVERY).await;
                cx.update(watch);
            }
        })
        .detach();
    }
}

/// One look by the tripwire: past `TRIPWIRE` for the first time since it was under, log what the reader holds.
fn watch(cx: &mut App) {
    let Some((footprint, resident)) = process_memory() else {
        return;
    };
    if !registry(cx).0.borrow_mut().tripwire.passed(footprint) {
        return;
    }
    let views: Vec<Entity<FileView>> = registry(cx)
        .0
        .borrow()
        .views
        .iter()
        .filter_map(|watched| watched.view.upgrade())
        .collect();
    let held: Vec<Held> = views.iter().flat_map(|view| view.read(cx).pdf_held()).collect();
    log::warn!(
        "the process passed {} with {} in memory ({} resident); the PDF reader holds {} in page images over {} PDFs \
         (cap {}): {}",
        megabytes(TRIPWIRE as usize),
        megabytes(footprint as usize),
        megabytes(resident as usize),
        megabytes(held.iter().map(|held| held.bytes).sum()),
        views.len(),
        megabytes(cap(cx)),
        summary(&held)
    );
}

/// What `held` holds per holder: how many images and their bytes.
fn summary(held: &[Held]) -> String {
    Holder::ALL
        .iter()
        .map(|&holder| {
            let (count, bytes) = held
                .iter()
                .filter(|held| held.holder == holder)
                .fold((0, 0), |(count, bytes), held| (count + 1, bytes + held.bytes));
            format!("{} {count} ({})", holder.name(), megabytes(bytes))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn megabytes(bytes: usize) -> String {
    format!("{:.0} MB", bytes as f64 / 1_048_576.)
}

impl FileView {
    /// Every page image this view's PDF holds, in any layout.
    pub(super) fn pdf_held(&self) -> Vec<Held> {
        match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => pdf.held(false),
            _ => Vec::new(),
        }
    }

    /// The one accounting point, after each frame is prepared: count the images this view's PDF holds, and let go of
    /// what takes it and the other PDF views past the cap, or what is off screen past the view's own budget; freed from
    /// the GPU with the window about to draw.
    pub(super) fn hold_pdf_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shows_pdf() {
            return;
        }
        let id = cx.entity_id();
        painted(id, cx.entity().downgrade(), cx);
        let cap = cap(cx);
        // The drawings asked for and not back yet: their room is kept, so their coming never passes the cap.
        let pending = match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } if pdf.mode != ReadMode::OnePage => pdf.canvas.as_ref().map_or(0, |canvas| canvas.pending()),
            _ => 0,
        };
        // The other views not on screen give up theirs before this one's off screen pages go.
        let own: usize = self.pdf_held().iter().map(|held| held.bytes).sum::<usize>() + pending;
        let mut others = elsewhere(id, cx);
        if own + others > cap && make_room(id, own + others - cap, cx) > 0 {
            others = elsewhere(id, cx);
        }
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let budget = pdf.canvas.as_ref().map_or(0, |canvas| canvas.drawing_budget);
        for slot in let_go(&pdf.held(false), others + pending, cap, budget) {
            if let Some(image) = pdf.let_go(slot) {
                free_image(image, Some(&mut *window), cx);
            }
        }
    }

    /// Another view needs the room: let go of up to `need` bytes of what this PDF holds. Once the view is `stale` (not
    /// on screen) all of it may go; else only what is off screen, so two PDFs on screen never take their pages ahead
    /// from each other, each drawing them again by turns. Freed from every window once the update under way is over.
    /// Answers the bytes let go.
    fn trim_pdf_images(&mut self, need: usize, stale: bool, cx: &mut App) -> usize {
        let Some(pdf) = self.pdf_mut() else {
            return 0;
        };
        let mut held = pdf.held(stale);
        for held in held.iter_mut().filter(|held| held.rank == Rank::Ahead) {
            held.rank = Rank::Visible;
        }
        let total: usize = held.iter().map(|held| held.bytes).sum();
        let mut freed = 0;
        for slot in let_go(&held, 0, total.saturating_sub(need), usize::MAX) {
            if let Some(image) = pdf.let_go(slot) {
                freed += bytes(&image);
                free_image(image, None, cx);
            }
        }
        freed
    }
}

impl PdfPages {
    /// Every page image held, each once: the canvas's drawings (all off screen one page at a time, or when the view is
    /// `stale`), those let go, and one page at a time's pages. A new kind of image adds its own here.
    pub(super) fn held(&self, stale: bool) -> Vec<Held> {
        let mut held = self
            .canvas
            .as_ref()
            .map(|canvas| canvas.held(stale || self.mode == ReadMode::OnePage))
            .unwrap_or_default();
        let mut sheets: Vec<Arc<RenderImage>> = self.sheet_images();
        for image in &self.painted {
            if !sheets.iter().any(|kept| Arc::ptr_eq(kept, image)) {
                sheets.push(image.clone());
            }
        }
        held.extend(sheets.iter().map(|image| Held {
            slot: Slot::Fixed,
            holder: Holder::OnePage,
            bytes: bytes(image),
            rank: Rank::Visible,
            order: 0,
        }));
        held.extend(self.notes.held_ink());
        held
    }

    /// Let go of the image in `slot`, to be freed. A new kind of image lets its own go here.
    pub(super) fn let_go(&mut self, slot: Slot) -> Option<Arc<RenderImage>> {
        match slot {
            Slot::Drawing(key) => self.canvas.as_mut()?.let_go(key),
            Slot::NoteInk(key) => self.notes.let_go_ink(key),
            Slot::Tile(key) => self.canvas.as_mut()?.let_go_tile(key),
            Slot::Fixed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`, which brings GPUI's `test` attribute.
    use super::{
        CAP, Held, Holder, Key, Rank, Slot, Tripwire, bucket_scale, let_go, page_bytes, process_memory, steps_down,
        summary,
    };
    use crate::pdf_theme::Theme;

    fn held(rank: Rank, order: u64, megabytes: usize) -> Held {
        Held {
            slot: Slot::Drawing(Key {
                page: order as usize,
                bucket: rank as i32,
                theme: Theme::Light,
            }),
            holder: Holder::Drawings,
            bytes: megabytes << 20,
            rank,
            order,
        }
    }

    #[test]
    fn past_the_cap_the_reader_lets_go_of_what_is_off_screen_first_then_what_is_ahead_and_never_what_shows() {
        let images = [
            held(Rank::Visible, 0, 30),
            held(Rank::Ahead, 9, 10),
            held(Rank::Off, 7, 10),
            held(Rank::Ahead, 2, 10),
            held(Rank::Off, 3, 10),
        ];
        let slot = |n: usize| images[n].slot;
        // 70 MB held against a cap of 60: the least recently shown goes.
        assert_eq!(let_go(&images, 0, 60 << 20, usize::MAX), [slot(4)]);
        // With 25 MB held elsewhere: everything off screen, then what is ahead farthest first (the lower order).
        assert_eq!(
            let_go(&images, 25 << 20, 60 << 20, usize::MAX),
            [slot(4), slot(2), slot(3), slot(1)]
        );
        // Never what shows, though it alone passes the cap; nor a fixed image.
        let mut alone = images.to_vec();
        alone.push(Held {
            slot: Slot::Fixed,
            ..held(Rank::Off, 0, 10)
        });
        let gone = let_go(&alone, 0, 20 << 20, usize::MAX);
        assert_eq!(gone, [slot(4), slot(2), slot(3), slot(1)]);
        // Under the cap, only what is off screen past the view's budget goes.
        assert_eq!(let_go(&images, 0, 1 << 30, 65 << 20), [slot(4)]);
        assert!(let_go(&images, 0, 1 << 30, 1 << 30).is_empty());
    }

    #[test]
    fn pages_in_view_that_alone_pass_the_cap_draw_a_step_smaller_until_they_fit() {
        let letter = (612., 792.);
        // Two Letter pages at 400% (bucket 8): ~31 MB each.
        let cost = |step: i32| 2 * page_bytes(letter, 8 - step);
        assert_eq!(steps_down(cost, CAP), 0, "well under the real cap");
        let step = steps_down(cost, 20 << 20);
        assert!(
            cost(step) <= 20 << 20 && cost(step - 1) > 20 << 20,
            "the largest that fits: {step}"
        );
        assert_eq!(
            steps_down(|_| usize::MAX, 1),
            40,
            "a page that never fits stops shrinking"
        );
        // An estimate is never short of the drawing: hayro's pixmap is the size scaled, rounded down.
        assert_eq!(page_bytes(letter, 0), 612 * 792 * 4);
        assert!(page_bytes(letter, 1) >= (612. * bucket_scale(1)) as usize * (792. * bucket_scale(1)) as usize * 4);
    }

    #[test]
    fn the_tripwire_notes_each_time_the_process_passes_four_gigabytes_once() {
        let mut tripwire = Tripwire::default();
        let gb = |n: f64| (n * (1u64 << 30) as f64) as u64;
        let seen: Vec<bool> = [1., 3.9, 4.1, 6., 4.5, 3.7, 4.2, 3.5, 4.0]
            .into_iter()
            .map(|at| tripwire.passed(gb(at)))
            .collect();
        assert_eq!(
            seen,
            [false, false, true, false, false, false, false, false, true],
            "once at 4.1; hovering at the line (3.7 then 4.2) logs nothing; once more after falling well under"
        );
    }

    #[test]
    fn the_process_memory_reads_and_the_log_names_every_holder() {
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            let (footprint, resident) = process_memory().expect("the process's memory reads");
            assert!(footprint > 1 << 20 && resident > 1 << 20, "{footprint} {resident}");
        }
        let images = [
            held(Rank::Visible, 0, 2),
            held(Rank::Off, 1, 3),
            Held {
                holder: Holder::OnePage,
                ..held(Rank::Visible, 2, 1)
            },
        ];
        assert_eq!(
            summary(&images),
            "drawings 2 (5 MB), link preview 0 (0 MB), one page 1 (1 MB), let go 0 (0 MB), note ink 0 (0 MB), tiles 0 (0 MB)"
        );
    }
}
