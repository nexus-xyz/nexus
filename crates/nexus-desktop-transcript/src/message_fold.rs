//! The fold another session's message sits in: a row that says who wrote it, two lines of its text under it, and the
//! whole text as written once open. It is in the same grammar as a thought or a run of work, and never looks like a
//! message the person wrote. Desktop's linked and inbox messages and the browser app draw with these.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::{disclosure, glyph};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;

/// How many lines of a folded message show under its row.
pub const PREVIEW_LINES: usize = 2;

/// A message's line height (`message_body`).
pub const LINE_HEIGHT: f32 = 22.;

/// The longest one-line message that shows whole, with no fold: about one row of the transcript's column.
pub const FOLD_CHARS: usize = 160;

/// A folded excerpt: the text as one paragraph, its line breaks and runs of spaces made single spaces. GPUI's
/// `line_clamp` counts only the wraps inside one paragraph, and still lays out every line after a `\n`, so a clamp on
/// the text as written shows all of it.
pub fn excerpt(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many lines the text has as written, blank ones at its ends aside.
pub fn line_count(text: &str) -> usize {
    text.trim().lines().count()
}

/// Whether a message folds: it has more than one line, or more than about one row of text. A shorter one shows whole.
pub fn foldable(text: &str) -> bool {
    line_count(text) > 1 || text.trim().chars().count() > FOLD_CHARS
}

/// A folded text under its row `head`: two lines of its excerpt, or all of it as written with its `images` once
/// `open`. The excerpt is one paragraph clamped with an ellipsis, and its box is capped at two lines besides.
pub fn text_fold(
    key: i64,
    head: Stateful<Div>,
    text: &str,
    open: bool,
    images: Option<AnyElement>,
    palette: Palette,
) -> Div {
    let preview = (!open).then(|| {
        rail(palette)
            .child(
                message_body(excerpt(text), palette.muted)
                    .line_clamp(PREVIEW_LINES)
                    .text_ellipsis()
                    .max_h(px(LINE_HEIGHT * PREVIEW_LINES as f32))
                    .debug_selector(move || format!("session-message-preview-{key}")),
            )
            .into_any_element()
    });
    let full = open.then(|| {
        rail(palette)
            .pt(px(4.))
            .gap(px(8.))
            .child(
                message_body(text.to_string(), palette.foreground)
                    .debug_selector(move || format!("session-message-body-{key}")),
            )
            .children(images)
            .into_any_element()
    });
    v_flex()
        .w_full()
        .debug_selector(move || format!("session-message-fold-{key}"))
        .child(head)
        // The preview gives way to the whole text as the row opens, and comes back as it closes.
        .child(motion::reveal(("session-message-preview", key as u64), !open, preview))
        .child(motion::reveal(("session-message-body", key as u64), open, full))
}

/// How soon after it was sent a message still pops in as it draws: later, it loaded with the session or scrolled back
/// into view, and sits still.
pub const ARRIVAL_WINDOW_MS: i64 = 1_500;

/// Whether a message sent at `at` is landing now, at `now` (both ms since 1970).
pub fn arrived_now(at: i64, now: i64) -> bool {
    at > 0 && (0..ARRIVAL_WINDOW_MS).contains(&(now - at))
}

/// "8 lines": the lines a folded message holds, when it has more than one.
pub fn lines_count(text: &str, palette: Palette) -> Option<Div> {
    let lines = line_count(text);
    (lines > 1).then(|| facts(tr("{count} lines").replace("{count}", &lines.to_string()), palette))
}

/// "2" beside an image mark: the images a folded message holds.
pub fn image_count(count: usize, palette: Palette) -> Div {
    h_flex()
        .flex_none()
        .gap(px(4.))
        .child(glyph(Lucide::Image, palette.faint))
        .child(facts(count.to_string(), palette))
}

/// Keyboard focus on a fold's row: Tab reaches it, and Enter or Space clicks it (GPUI synthesizes the click), with
/// the focus ring inside its box.
pub fn focusable(element: Stateful<Div>, palette: Palette) -> Stateful<Div> {
    element
        .tab_index(0)
        .focus_visible(move |style| style.shadow(vec![palette.focus_ring_inside()]))
}

/// A fold's row: the hover fill fading under it, then its turning chevron. Its owner adds what it says. `open` is
/// None for a message too short to fold: no chevron (its space stays, so the rows line up), no keyboard stop, no hand.
pub fn fold_head(group: String, open: Option<bool>, palette: Palette) -> Stateful<Div> {
    let id = SharedString::from(group);
    let selector = id.to_string();
    let row = h_flex().id(id.clone());
    let row = if open.is_some() {
        focusable(row, palette).cursor_pointer()
    } else {
        row
    };
    row.debug_selector(move || selector)
        .group(id.clone())
        .relative()
        .w_full()
        .min_h(px(28.))
        .px(px(6.))
        .mx(px(-6.))
        .gap(px(8.))
        .text_size(px(14.))
        .child(motion::hover_fill(
            SharedString::from(format!("{id}-fill")),
            palette.hover,
            8.,
        ))
        .child(match open {
            Some(open) => {
                disclosure(SharedString::from(format!("{id}-chevron")), open, palette.faint).into_any_element()
            }
            None => div().flex_none().size(px(14.)).into_any_element(),
        })
}

/// What the row says: muted, and full ink under the pointer.
pub fn label(text: SharedString, group: String, palette: Palette) -> Div {
    div()
        .flex_none()
        .text_color(palette.muted)
        .group_hover(SharedString::from(group), |style| style.text_color(palette.foreground))
        .child(text)
}

/// A session's title: plain, one line, cut short when the column is narrow.
pub fn session_title(title: &str, palette: Palette) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_color(palette.secondary)
        .child(title.to_string())
}

/// The row's age or a child's ending, faint at its end.
pub fn facts(text: String, palette: Palette) -> Div {
    div()
        .flex_none()
        .text_size(px(13.))
        .text_color(palette.faint)
        .child(text)
}

/// The rail an open fold's content hangs on: a 1 px line under the chevron, as sub-agents' rows hang.
/// No `w_full()`: with its left margin that overflowed the column by 6.5 px. Every caller puts it in a
/// `motion::reveal`, whose full-width box stretches it to the column.
pub fn rail(palette: Palette) -> Div {
    v_flex()
        .ml(px(6.5))
        .pl(px(15.5))
        .border_l_1()
        .border_color(palette.border)
}

/// A small square button on the row; its tooltip names it.
pub fn icon_button(id: impl Into<ElementId>, icon: Lucide, tip: SharedString, palette: Palette) -> Stateful<Div> {
    // Not a tab stop: it shows only under the pointer. The row itself takes the keyboard.
    div()
        .id(id)
        .flex_none()
        .size(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(0.7))
        .tip_icon(tip)
        .child(glyph(icon, palette.faint))
}

/// A small tag beside who wrote a message: the agent a session runs, or a sub-agent's type.
pub fn tag(text: impl Into<SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(6.))
        .rounded(px(4.))
        .text_size(px(12.))
        .bg(palette.hover)
        .text_color(palette.muted)
        .child(text.into())
}

/// The text as written, never as markup.
pub fn message_body(text: String, color: Hsla) -> Div {
    div()
        .w_full()
        .text_size(px(14.))
        .line_height(px(LINE_HEIGHT))
        .text_color(color)
        .child(text)
}
