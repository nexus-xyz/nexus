//! The PDF reader's toolbar: one strip across the top of the pages and the contents, on the fill of a strip that covers
//! scrolling content (`frost::cover`) laid on the floating glass, set off by a hairline. The pages scroll on under it, and every page shown lands
//! below it (`pdf_layout::Layout::below`). On its left the contents button (on a PDF with an outline) and the page field;
//! on its right the zoom, Find and the View menu: the layout, the zoom's fits, the page theme and the contents, each
//! checked while it is the one shown. The file's name is in the Files header above, so the strip does not say it again.
//! In a row too narrow for every control, zoom out and zoom in move into the View menu, and the page field truncates
//! last (`fit`). Where the window offers focus reading (`PdfFocus`), the View menu ends with it, and while it is on an
//! Exit button ends the strip: the Files header, and its file name, are gone then.

use super::super::pdf_layout::Zoom;
use super::pdf_canvas::{ACTUAL_SIZE_KEYS, ZOOM_IN_KEYS, ZOOM_OUT_KEYS};
use super::*;
use crate::ui::menu::{MenuTrigger as _, menu_box, menu_divider, menu_item_hover, menu_label};

/// The toolbar's height, its hairline included: what the pages start below.
pub(super) const TOOLBAR: f32 = 36.;
/// Its padding at each end, the gap between its controls, and their widths.
const PAD: f32 = 6.;
const GAP: f32 = 2.;
const BUTTON: f32 = 26.;
const ZOOM_LABEL: f32 = 44.;
/// The markup tools' buttons, before Find: Note, Pen and Eraser (`pdf_marks::markup_tools`).
const MARKUP_BUTTONS: f32 = 3.;
/// The page field's padding at each side of its words.
const FIELD_PAD: f32 = 4.;
/// What stays free between the two sides while zoom out and zoom in show: less, and they move into the View menu.
const SLACK: f32 = 56.;

/// Focus reading's keys, on and off (`ToggleFocusReading`): ⌥⌘F, with the contents' ⌥⌘3, since ⇧⌘F filters the
/// sidebar and ⌃⌘F is the system's full screen; elsewhere Ctrl+Alt+F, since Ctrl+Shift+F filters the sidebar there.
pub const FOCUS_READING_KEYS: &str = if cfg!(target_os = "macos") {
    "alt-cmd-f"
} else {
    "ctrl-alt-f"
};

/// How the toolbar fits its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// Every control.
    Full,
    /// Zoom out and zoom in in the View menu; the zoom, Find, View, the page field and the contents button stay.
    Compact,
}

/// How the toolbar fits a row `room` wide, whose page field's words take `field` at the longest (the last page's): every
/// control while they fit with `SLACK` between the two sides, else compact. `contents`: the contents button shows.
/// `zoom`: the zoom shows (on the canvas); without it there is nothing to move.
pub(super) fn fit(room: f32, field: f32, contents: bool, zoom: bool) -> Fit {
    if !zoom {
        return Fit::Full;
    }
    let left = if contents { BUTTON + GAP } else { 0. } + field + 2. * FIELD_PAD;
    let right = 2. * BUTTON + ZOOM_LABEL + 2. * BUTTON + 4. * GAP + MARKUP_BUTTONS * (BUTTON + GAP);
    if 2. * PAD + left + SLACK + right <= room {
        Fit::Full
    } else {
        Fit::Compact
    }
}

/// One of the View menu's items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ViewItem {
    Layout(ReadMode),
    /// Fit width, Fit page, or Actual size (a scale of 1).
    Zoom(Zoom),
    ZoomIn,
    ZoomOut,
    Theme(Theme),
    Contents,
    FocusReading,
}

impl ViewItem {
    fn label(self) -> &'static str {
        match self {
            ViewItem::Layout(ReadMode::Continuous) => "Continuous",
            ViewItem::Layout(ReadMode::Book) => "Book pages",
            ViewItem::Layout(ReadMode::OnePage) => "One page",
            ViewItem::Zoom(Zoom::FitWidth) => "Fit width",
            ViewItem::Zoom(Zoom::FitPage) => "Fit page",
            ViewItem::Zoom(Zoom::Scale(_)) => "Actual size",
            ViewItem::ZoomIn => "Zoom in",
            ViewItem::ZoomOut => "Zoom out",
            ViewItem::Theme(theme) => theme.name(),
            ViewItem::Contents => "Contents",
            ViewItem::FocusReading => "Focus reading",
        }
    }

    /// Its element id, and the name a test finds it by.
    fn id(self) -> &'static str {
        match self {
            ViewItem::Layout(ReadMode::Continuous) => "pdf-view-continuous",
            ViewItem::Layout(ReadMode::Book) => "pdf-view-book",
            ViewItem::Layout(ReadMode::OnePage) => "pdf-view-one-page",
            ViewItem::Zoom(Zoom::FitWidth) => "pdf-view-fit-width",
            ViewItem::Zoom(Zoom::FitPage) => "pdf-view-fit-page",
            ViewItem::Zoom(Zoom::Scale(_)) => "pdf-view-actual-size",
            ViewItem::ZoomIn => "pdf-view-zoom-in",
            ViewItem::ZoomOut => "pdf-view-zoom-out",
            ViewItem::Theme(Theme::Light) => "pdf-view-light",
            ViewItem::Theme(Theme::Sepia) => "pdf-view-sepia",
            ViewItem::Theme(Theme::Dark) => "pdf-view-dark",
            ViewItem::Contents => "pdf-view-contents",
            ViewItem::FocusReading => "pdf-view-focus-reading",
        }
    }

    fn keys(self) -> Option<&'static str> {
        match self {
            ViewItem::Zoom(Zoom::Scale(_)) => Some(ACTUAL_SIZE_KEYS),
            ViewItem::ZoomIn => Some(ZOOM_IN_KEYS),
            ViewItem::ZoomOut => Some(ZOOM_OUT_KEYS),
            ViewItem::Contents => Some(pdf_contents::CONTENTS_KEYS),
            ViewItem::FocusReading => Some(FOCUS_READING_KEYS),
            _ => None,
        }
    }
}

/// The View menu's groups, each under its label (none for the last), with each item and whether it is checked: the
/// layout; on the canvas the zoom, with zoom in and out when `fit` is compact; the page theme; the contents, on a PDF
/// with an outline, and focus reading, where the window offers it (`focus`).
pub(super) fn view_groups(
    pdf: &PdfPages,
    fit: Fit,
    focus: PdfFocus,
) -> Vec<(Option<&'static str>, Vec<(ViewItem, bool)>)> {
    let mut groups = Vec::new();
    let layouts = [ReadMode::Continuous, ReadMode::Book, ReadMode::OnePage];
    groups.push((
        Some("Layout"),
        layouts
            .into_iter()
            .map(|mode| (ViewItem::Layout(mode), pdf.mode == mode))
            .collect(),
    ));
    if pdf.mode != ReadMode::OnePage {
        let mut zoom: Vec<(ViewItem, bool)> = [Zoom::FitWidth, Zoom::FitPage, Zoom::Scale(1.)]
            .into_iter()
            .map(|choice| (ViewItem::Zoom(choice), pdf.zoom == choice))
            .collect();
        if fit == Fit::Compact {
            zoom.extend([(ViewItem::ZoomIn, false), (ViewItem::ZoomOut, false)]);
        }
        groups.push((Some("Zoom"), zoom));
    }
    groups.push((
        Some("Page theme"),
        Theme::ALL
            .into_iter()
            .map(|theme| (ViewItem::Theme(theme), pdf.theme == theme))
            .collect(),
    ));
    let mut last = Vec::new();
    if !pdf.contents.outline.is_empty() {
        last.push((ViewItem::Contents, pdf.contents.shows()));
    }
    if focus != PdfFocus::Unavailable {
        last.push((ViewItem::FocusReading, focus == PdfFocus::On));
    }
    if !last.is_empty() {
        groups.push((None, last));
    }
    groups
}

impl PdfPages {
    /// The page field's words at their longest: on the last page.
    pub(super) fn widest_indicator(&self) -> String {
        let Some(pages) = self.pages else {
            return self.indicator();
        };
        match self.labels.printed(pages) {
            Some(label) if label != pages.to_string() => format!("Page {label} ({pages} of {pages})"),
            _ => format!("Page {pages} of {pages}"),
        }
    }
}

impl FileView {
    /// Whether the View menu is open.
    fn view_menu_open(&self) -> bool {
        matches!(&self.state, State::Ready { body: Body::Pdf(pdf), .. } if pdf.view_menu)
    }

    fn toggle_view_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.view_menu = !pdf.view_menu;
            cx.notify();
        }
    }

    fn close_view_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut().filter(|pdf| pdf.view_menu) {
            pdf.view_menu = false;
            cx.notify();
        }
    }

    /// Choose `item` in the View menu, which closes.
    pub(super) fn choose_view(&mut self, item: ViewItem, window: &mut Window, cx: &mut Context<Self>) {
        self.close_view_menu(cx);
        match item {
            ViewItem::Layout(mode) => self.set_mode(mode, cx),
            ViewItem::Zoom(zoom) => self.zoom_canvas(zoom, None, cx),
            ViewItem::ZoomIn => self.zoom_step(true, cx),
            ViewItem::ZoomOut => self.zoom_step(false, cx),
            ViewItem::Theme(theme) => self.set_page_theme(theme, cx),
            ViewItem::Contents => self.toggle_contents(window, cx),
            ViewItem::FocusReading => self.toggle_focus_reading(window, cx),
        }
    }

    /// Ask the window for focus reading, on or off: only it can hide its sidebar and the Workbench's tabs. The action
    /// goes from the page, which takes the keys first, so it reaches the window whatever had them, and Escape leaves.
    fn toggle_focus_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_pdf(window, cx);
        window.dispatch_action(Box::new(ToggleFocusReading), cx);
    }
}

/// The toolbar for a PDF in a row `room` wide, whose page field's words take `field` at the longest, with focus reading
/// as the window has it (`focus`).
pub(super) fn toolbar(
    pdf: &PdfPages,
    focus: PdfFocus,
    room: f32,
    field: f32,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    let contents = pdf_contents::contents_button(pdf, palette, cx);
    let zoom = pdf.mode != ReadMode::OnePage && pdf.canvas.is_some();
    let focused = focus == PdfFocus::On;
    // The Exit button takes its room from the rest.
    let room = if focused { room - BUTTON - GAP } else { room };
    let fit = fit(room, field, contents.is_some(), zoom);
    let open = pdf.view_menu;
    let view = div()
        .relative()
        .flex_none()
        .child(
            icon_button("pdf-view", Lucide::SlidersHorizontal, palette)
                .debug_selector(|| "pdf-view".into())
                .when(open, |button| button.bg(palette.menu_hover))
                .tip_icon("View")
                .menu_trigger(open, cx, FileView::view_menu_open, |this, _, cx| {
                    this.toggle_view_menu(cx)
                }),
        )
        .children(
            crate::motion::presence("pdf-view-menu", open, cx)
                .map(|phase| view_menu(pdf, fit, focus, phase, palette, cx)),
        );
    // Focus reading leaves no other way back on screen: its Exit button ends the strip while it is on.
    let exit = focused.then(|| {
        icon_button("pdf-exit-focus", Lucide::Minimize2, palette)
            .debug_selector(|| "pdf-exit-focus".into())
            .flex_none()
            .tip_icon_keys("Exit focus", "escape")
            .on_click(cx.listener(|this, _, window, cx| this.toggle_focus_reading(window, cx)))
    });
    let left = h_flex()
        .flex_1()
        .min_w(px(0.))
        .gap(px(GAP))
        .children(contents)
        .child(page_field(pdf, palette, cx));
    let right = h_flex()
        .flex_none()
        .gap(px(GAP))
        .children(pdf_canvas::zoom_tools(pdf, fit == Fit::Compact, palette, cx))
        // The markup tools come here, before Find.
        .children(pdf_marks::markup_tools(pdf, palette, cx))
        .child(pdf_find::find_button(pdf, palette, cx))
        .child(view)
        .children(exit);
    h_flex()
        .id("pdf-toolbar")
        .debug_selector(|| "pdf-toolbar".into())
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(TOOLBAR))
        .px(px(PAD))
        .gap(px(8.))
        .occlude()
        // The cover's fill, on glass on a see-through window: the little of the pages it lets through blurs instead
        // of reading sharp under the controls. Solid on an opaque window.
        .floating_ground(0., crate::frost::cover(&palette), false, &palette)
        .border_b_1()
        .border_color(palette.border)
        .child(left)
        .child(right)
        .into_any_element()
}

/// "Page 56 (70 of 541)": pressing it turns it into a field to type the page to go to, a printed label or a number.
fn page_field(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> AnyElement {
    let pages = pdf.pages;
    match &pdf.goto {
        Some((input, _)) => h_flex()
            .flex_none()
            .px(px(FIELD_PAD))
            .gap(px(4.))
            .text_size(px(12.))
            .text_color(palette.foreground)
            .child("Page")
            .child(
                div()
                    .w(px(48.))
                    .child(Input::new(input).xsmall())
                    .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        let modifiers = event.keystroke.modifiers;
                        let plain = !modifiers.platform && !modifiers.control && !modifiers.alt;
                        if plain && event.keystroke.key == "escape" && this.close_goto(window, cx) {
                            cx.stop_propagation();
                        }
                    })),
            )
            .child(
                pages
                    .map(|pages| format!("of {pages}"))
                    .unwrap_or_else(|| "of …".into()),
            )
            .into_any_element(),
        None => div()
            .id("pdf-page-number")
            .debug_selector(|| "pdf-page-number".into())
            .min_w(px(0.))
            .h(px(BUTTON))
            .flex()
            .items_center()
            .px(px(FIELD_PAD))
            .text_size(px(12.))
            .text_color(palette.foreground)
            .child(div().min_w(px(0.)).truncate().child(pdf.indicator()))
            .when(pages.is_some(), |label| {
                label
                    .cursor_pointer()
                    .rounded(px(6.))
                    .hover(|style| style.bg(palette.hover))
                    // A text label shows no tooltip; its accessible name says what pressing it does.
                    .aria_label(format!("{}, go to page", pdf.indicator()))
                    .on_click(cx.listener(|this, _, window, cx| this.start_goto(window, cx)))
            })
            .into_any_element(),
    }
}

/// The View menu under its button: each group under its label, a hairline between them, each item with a check while
/// it is the one shown and its keys.
fn view_menu(
    pdf: &PdfPages,
    fit: Fit,
    focus: PdfFocus,
    phase: crate::motion::Phase,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    use crate::shortcut_label::label;
    let row = |item: ViewItem, checked: bool| {
        let id = item.id();
        let name = item.label();
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(28.))
            .pl(px(6.))
            .pr(px(8.))
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| menu_item_hover(style, palette))
            .child(
                div()
                    .flex_none()
                    .size(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(checked, |slot| {
                        slot.child(
                            gpui_kit::component::Icon::new(Lucide::Check)
                                .size(px(14.))
                                .text_color(palette.foreground),
                        )
                    }),
            )
            .child(div().flex_1().child(name))
            .when_some(item.keys(), |row, keys| {
                row.child(div().text_size(px(12.)).text_color(palette.faint).child(label(keys)))
            })
            // A text row shows no tooltip; its accessible name says whether it is the one shown.
            .aria_label(if checked {
                format!("{name}, checked")
            } else {
                name.to_string()
            })
            .on_click(cx.listener(move |this, _, window, cx| this.choose_view(item, window, cx)))
    };
    let mut menu = menu_box("pdf-view-menu", 220., palette)
        .debug_selector(|| "pdf-view-menu".into())
        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_view_menu(cx)));
    for (n, (name, items)) in view_groups(pdf, fit, focus).into_iter().enumerate() {
        if n > 0 {
            menu = menu.child(menu_divider(palette));
        }
        if let Some(name) = name {
            menu = menu.child(menu_label(name, palette));
        }
        menu = menu.children(items.into_iter().map(|(item, checked)| row(item, checked)));
    }
    div()
        .absolute()
        .right_0()
        .top(px(BUTTON + 6.))
        .child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.))
                    .child(phase.menu("pdf-view-menu", -4., menu)),
            )
            .with_priority(1),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{BUTTON, FIELD_PAD, Fit, GAP, MARKUP_BUTTONS, PAD, SLACK, ZOOM_LABEL, fit};

    #[test]
    fn the_toolbar_moves_zoom_out_and_in_into_the_view_menu_only_when_the_row_runs_out_of_room() {
        // "Page 527 (541 of 541)" takes about 125 px at 12 px.
        let book = 125.;
        assert_eq!(fit(1200., book, true, true), Fit::Full);
        assert_eq!(fit(720., book, true, true), Fit::Full);
        assert_eq!(fit(560., book, true, true), Fit::Full);
        assert_eq!(fit(380., book, true, true), Fit::Compact, "a narrow pane");
        // A short field leaves room for every control in the same row.
        assert_eq!(fit(400., 70., false, true), Fit::Full);
        // One page at a time has no zoom to move.
        assert_eq!(fit(200., book, true, false), Fit::Full);
        // Widening the row brings them back, once all fit with the slack: the markup tools (Note, Pen, Eraser) count.
        let needed = 2. * PAD
            + BUTTON
            + GAP
            + book
            + 2. * FIELD_PAD
            + SLACK
            + 4. * BUTTON
            + ZOOM_LABEL
            + 4. * GAP
            + MARKUP_BUTTONS * (BUTTON + GAP);
        assert_eq!(fit(needed - 1., book, true, true), Fit::Compact);
        assert_eq!(fit(needed, book, true, true), Fit::Full);
    }
}
