//! A row of the project menu, with the letters that a search matched drawn strong, and a section's title over the rows.
//! Desktop's menu and the browser app's draw these.

use std::ops::Range;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::menu::menu_item_hover;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;

use crate::place::RunPlace;

/// A row's words and the byte ranges in them to mark.
pub struct Label {
    pub text: SharedString,
    pub marks: Vec<Range<usize>>,
}

impl Label {
    /// `text` with `marks` strong.
    pub fn marked(text: impl Into<SharedString>, marks: Vec<Range<usize>>) -> Label {
        Label {
            text: text.into(),
            marks,
        }
    }
}

impl From<&'static str> for Label {
    fn from(text: &'static str) -> Label {
        Label::marked(text, Vec::new())
    }
}

impl From<String> for Label {
    fn from(text: String) -> Label {
        Label::marked(text, Vec::new())
    }
}

impl From<SharedString> for Label {
    fn from(text: SharedString) -> Label {
        Label::marked(text, Vec::new())
    }
}

/// What a project menu row shows on the right, in a slot of its own so the rows' columns line up: where its project
/// lives, as icons (this computer, Cloud, a server), or a GitHub repository's lock and how long since its last push.
pub enum Badge {
    None,
    Places(Vec<(Lucide, String)>),
    GitHub {
        private: bool,
        age: Option<String>,
    },
    /// Where a project with no copy here opens: the whole line when it fits, else the place's icon and name with the
    /// line on hover.
    Opens {
        place: RunPlace,
        line: String,
        whole: bool,
    },
}

/// A section's title, with its count on the right.
pub fn section_label(title: SharedString, count: Option<SharedString>, palette: Palette) -> impl IntoElement {
    h_flex()
        .px(px(10.))
        .pt(px(8.))
        .pb(px(2.))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.faint)
        .child(div().flex_1().min_w(px(0.)).truncate().child(title))
        .children(count)
}

/// `label` with its marks drawn strong.
fn marked(label: Label, palette: Palette) -> StyledText {
    let mark = HighlightStyle {
        color: Some(palette.strong),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let text = label.text;
    let highlights: Vec<(Range<usize>, HighlightStyle)> = label
        .marks
        .into_iter()
        .filter(|range| range.start < range.end && range.end <= text.len())
        .filter(|range| text.is_char_boundary(range.start) && text.is_char_boundary(range.end))
        .map(|range| (range, mark))
        .collect();
    StyledText::new(text).with_highlights(highlights)
}

/// A row of the project menu: the icon, the name, the repository it works on or its owner (muted), its badge on the
/// right, and a check on the picked one.
pub fn pick_row(
    id: impl Into<ElementId>,
    icon: Lucide,
    name: Label,
    detail: Option<Label>,
    badge: Badge,
    picked: bool,
    palette: Palette,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let badge_id = ElementId::NamedChild(std::sync::Arc::new(id.clone()), "badge".into());
    let slot = !matches!(badge, Badge::Opens { .. });
    let badge = match badge {
        Badge::None => div(),
        Badge::Opens { place, line, whole } => {
            div()
                .gap(px(4.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .map(|badge| {
                    if whole {
                        return badge.child(line);
                    }
                    badge
                        .child(glyph(place.icon(), palette.faint).size(px(12.)))
                        .child(div().max_w(px(140.)).truncate().child(place.name()))
                        .child(div().id(badge_id).absolute().inset_0().tip_status(line))
                })
        }
        Badge::Places(places) => {
            let names = places
                .iter()
                .map(|(_, name)| name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            div()
                .children(
                    places
                        .into_iter()
                        .map(|(icon, _)| glyph(icon, palette.faint).size(px(13.))),
                )
                .child(div().id(badge_id).absolute().inset_0().tip_status(names))
        }
        Badge::GitHub { private, age } => div()
            .gap(px(4.))
            .text_size(px(11.))
            .text_color(palette.faint)
            .when(private, |badge| {
                badge.child(glyph(Lucide::Lock, palette.faint).size(px(11.)))
            })
            .children(age),
    };
    h_flex()
        .id(id)
        .w_full()
        .h(px(30.))
        .px(px(10.))
        .gap(px(10.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| menu_item_hover(style, palette))
        .child(glyph(icon, palette.icon).size(px(15.)).flex_none())
        .child(
            div()
                .flex_none()
                .max_w(px(200.))
                .truncate()
                .text_size(px(13.5))
                .child(marked(name, palette)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(12.))
                .text_color(palette.faint)
                .children(detail.map(|detail| marked(detail, palette))),
        )
        // The badge's slot keeps its width on every row, so the icons and the checks line up.
        .child(
            badge
                .relative()
                .flex()
                .flex_none()
                .when(slot, |badge| badge.w(px(64.)))
                .gap(px(6.))
                .items_center()
                .justify_end(),
        )
        .child(div().w(px(14.)).flex_none().when(picked, |slot| {
            slot.child(Icon::new(Lucide::Check).size(px(14.)).text_color(palette.foreground))
        }))
}
