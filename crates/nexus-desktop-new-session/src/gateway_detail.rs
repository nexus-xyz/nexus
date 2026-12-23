//! The model panel's right pane for a chat's row: the model, its maker, what it costs and where it runs. Effort and
//! permissions belong to an agent on a computer, so a chat's row has neither.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::palette::Palette;

/// What the pane shows, as its host works it out.
pub struct GatewayLook {
    /// The maker's mark, when it has one.
    pub mark: Option<AnyElement>,
    /// The model's name.
    pub name: SharedString,
    /// The pin button, where models can be pinned.
    pub pin: Option<AnyElement>,
    /// Each fact and its value: the maker, the price, who pays.
    pub facts: Vec<(&'static str, String)>,
    /// A line under the facts.
    pub hint: Option<String>,
}

/// The pane for a chat's row.
pub fn render_gateway_detail(look: GatewayLook, palette: Palette) -> Div {
    let facts = look.facts.into_iter().map(|(label, value)| {
        h_flex()
            .gap(px(8.))
            .text_size(px(12.5))
            .child(div().w(px(76.)).flex_none().text_color(palette.faint).child(label))
            .child(div().min_w(px(0.)).text_color(palette.muted).child(value))
    });
    let facts = v_flex().gap(px(6.)).children(facts).children(
        look.hint
            .map(|hint| div().text_size(px(12.)).text_color(palette.faint).child(hint)),
    );
    v_flex()
        .p(px(14.))
        .gap(px(14.))
        .child(
            h_flex()
                .gap(px(10.))
                .when_some(look.mark, |head, mark| {
                    head.child(
                        div()
                            .flex_none()
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.))
                            .bg(palette.raised)
                            .child(mark),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(look.name),
                )
                .children(look.pin),
        )
        .child(facts)
}
