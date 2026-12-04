//! The missing-folder dialog's own view: it owns the repository picked to run where it has no copy, and the place it
//! was picked for, and draws the dialog's first step (clone it there, or run in the cloud). The window answers its
//! `MissingEvent`s; the second step is the clone form, which the window draws inside the dialog.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{glyph, menu_item_hover};
use crate::cloud::CloudRepo;
use crate::palette::Palette;

/// What the person picked in the dialog's first step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MissingEvent {
    /// Clone to <place>: open the second step.
    Clone,
    /// Run in the cloud, with nothing downloaded.
    Cloud,
    /// No repository picked.
    Cancel,
}

pub(super) struct MissingDialog {
    repo: CloudRepo,
    /// The server the repository was picked for; None for this computer.
    on: Option<String>,
    /// Where it is missing, as the dialog names it: "this computer" or the server's name.
    place: SharedString,
}

impl EventEmitter<MissingEvent> for MissingDialog {}

impl MissingDialog {
    pub(super) fn new(repo: CloudRepo, on: Option<String>, place: SharedString) -> Self {
        Self { repo, on, place }
    }

    pub(super) fn repo(&self) -> &CloudRepo {
        &self.repo
    }

    pub(super) fn on(&self) -> Option<&str> {
        self.on.as_deref()
    }

    pub(super) fn place(&self) -> &SharedString {
        &self.place
    }
}

impl Render for MissingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let place = self.place.clone();
        v_flex()
            .gap(px(14.))
            .child(
                v_flex()
                    .gap(px(4.))
                    .px(px(4.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{} isn't on {place}", self.repo.name)),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(palette.muted)
                            .child("Clone it here, or run the session in the cloud with nothing downloaded."),
                    ),
            )
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        choice(
                            "missing-clone",
                            Lucide::Download,
                            format!("Clone to {place}"),
                            "Pick a folder, then the session starts there",
                            true,
                            palette,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Clone))),
                    )
                    .child(
                        choice(
                            "missing-cloud",
                            Lucide::Cloud,
                            "Run in the cloud".into(),
                            "Nothing downloads to this computer",
                            false,
                            palette,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Cloud))),
                    ),
            )
            .child(
                h_flex().justify_end().child(
                    h_flex()
                        .id("missing-cancel")
                        .gap(px(6.))
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .cursor_pointer()
                        .hover(|style| menu_item_hover(style, palette).text_color(palette.foreground))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Cancel)))
                        .child("Cancel")
                        .child(key_hint("esc", palette)),
                ),
            )
    }
}

/// One of the dialog's two choices: an icon, the action and what it means; the default one carries Enter's mark.
fn choice(
    id: &'static str,
    icon: Lucide,
    title: String,
    hint: &'static str,
    default: bool,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .gap(px(12.))
        .p(px(10.))
        .rounded(px(10.))
        .cursor_pointer()
        .when(default, |row| row.bg(palette.menu_hover))
        .hover(|style| menu_item_hover(style, palette))
        .child(
            div()
                .flex_none()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(palette.raised)
                .child(glyph(icon, palette.icon).size(px(15.))),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(1.))
                .child(div().text_size(px(13.5)).child(title))
                .child(div().text_size(px(12.)).text_color(palette.faint).child(hint)),
        )
        .when(default, |row| row.child(key_hint("↵", palette)))
}

fn key_hint(key: &'static str, palette: Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(palette.raised)
        .text_size(px(11.))
        .text_color(palette.muted)
        .child(key)
}
