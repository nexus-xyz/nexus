//! The kit's controls (`kit/`): Button, IconButton, Row, the dialog frame and the text field's frame.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::kit::{self, Button, IconButton, IconSize, Row, Variant};
use nexus_desktop_ui::palette::Palette;

use crate::sheet::{Sheet, cell};
use crate::stage::Stage;

const LONG: &str = "Continue with the whole migration plan, then open a pull request";

pub fn buttons(s: &mut Sheet, _: &mut Window, _: &mut Context<Stage>) {
    let p = s.palette();
    // A dialog's `pop` ground is lighter than the window in dark, so a fill tuned on the window can read differently.
    for (name, variant, label) in [
        ("on a dialog's ground: Primary", Variant::Primary, "Send"),
        ("on a dialog's ground: Secondary", Variant::Secondary, "Cancel"),
    ] {
        s.states(name, |id| {
            div()
                .p(px(12.))
                .rounded(px(12.))
                .bg(p.pop)
                .child(Button::new(id, variant, label).render(p))
                .into_any_element()
        });
    }
    for (name, variant, label) in [
        ("Button: Primary", Variant::Primary, "Save"),
        ("Button: Secondary", Variant::Secondary, "Cancel"),
        ("Button: Ghost", Variant::Ghost, "Remove"),
    ] {
        s.states(name, |id| Button::new(id, variant, label).render(p).into_any_element());
    }
    s.row(
        "disabled and long text",
        [
            cell(
                "Primary off",
                Button::new("primary-off", Variant::Primary, "Save")
                    .disabled(true)
                    .render(p),
            ),
            cell(
                "Secondary off",
                Button::new("secondary-off", Variant::Secondary, "Cancel")
                    .disabled(true)
                    .render(p),
            ),
            cell(
                "Ghost off, with a reason",
                Button::new("ghost-off", Variant::Ghost, "Remove")
                    .disabled_because(Some("Nothing to remove"))
                    .render(p),
            ),
            cell(
                "long label, 220 px",
                div()
                    .w(px(220.))
                    .child(Button::new("long", Variant::Secondary, LONG).render(p)),
            ),
        ],
    );
}

pub fn icon_buttons(s: &mut Sheet, _: &mut Window, _: &mut Context<Stage>) {
    let p = s.palette();
    s.states("IconButton: Small", |id| {
        IconButton::new(id, Lucide::Close, IconSize::Small)
            .name("Remove from queue")
            .render(p)
            .into_any_element()
    });
    s.states("IconButton: Medium (a dialog's close)", |id| {
        IconButton::new(id, Lucide::Close, IconSize::Medium)
            .name("Close")
            .render(p)
            .into_any_element()
    });
    s.row(
        "tint and disabled",
        [
            cell(
                "tint: destructive",
                IconButton::new("tinted", Lucide::CircleX, IconSize::Medium)
                    .tint(p.destructive)
                    .name("Delete")
                    .render(p),
            ),
            cell(
                "disabled",
                IconButton::new("icon-off", Lucide::Close, IconSize::Medium)
                    .disabled(true)
                    .render(p),
            ),
        ],
    );
}

/// A row's icon and label, as the sidebar's places draw them.
fn place(row: Stateful<Div>, icon: Lucide, label: &'static str, p: Palette) -> Stateful<Div> {
    row.child(Icon::new(icon).size(px(14.)).text_color(p.icon)).child(label)
}

pub fn rows(s: &mut Sheet, _: &mut Window, _: &mut Context<Stage>) {
    let p = s.palette();
    s.states("Row (tab_stop: the focused cell)", |id| {
        div()
            .w(px(200.))
            .child(place(
                Row::new(id).tab_stop(true).render(p),
                Lucide::Folder,
                "Projects",
                p,
            ))
            .into_any_element()
    });
    s.row(
        "selected and disabled",
        [
            cell(
                "selected",
                div().w(px(200.)).child(place(
                    Row::new("selected").selected(true).render(p),
                    Lucide::Folder,
                    "Projects",
                    p,
                )),
            ),
            cell(
                "disabled",
                div().w(px(200.)).child(place(
                    Row::new("off").disabled(true).render(p),
                    Lucide::GitBranch,
                    "Branches",
                    p,
                )),
            ),
        ],
    );
    let list = [
        (Lucide::Folder, "Projects", false),
        (Lucide::GitBranch, "Branches", true),
        (Lucide::CircleCheck, "Checks", false),
        (Lucide::LoaderCircle, "Running", false),
    ];
    s.block(
        "a list on the sidebar's ground (point down it: each fill fades)",
        v_flex()
            .w(px(240.))
            .p(px(8.))
            .gap(px(1.))
            .rounded(px(10.))
            .bg(p.sidebar)
            .children(list.into_iter().enumerate().map(|(ix, (icon, label, selected))| {
                place(Row::new(("list-row", ix)).selected(selected).render(p), icon, label, p)
            })),
    );
}

pub fn dialog(s: &mut Sheet, window: &mut Window, cx: &mut Context<Stage>) {
    let p = s.palette();
    let text = s.keep("feedback", || {
        cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Tell us what went wrong")
                .rows(4)
        })
    });
    let close = IconButton::new("dialog-close", Lucide::Close, IconSize::Medium)
        .name("Close")
        .render(p);
    s.block(
        "dialog, dialog_head and field (the feedback dialog's parts)",
        div().p(px(16.)).child(
            kit::dialog("kit-dialog", p)
                .child(kit::dialog_head("Send feedback", close, p))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("What happened, and what did you expect?"),
                )
                .child(kit::field(p).child(Textarea::new(&text).appearance(false)))
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(Button::new("dialog-cancel", Variant::Ghost, "Cancel").render(p))
                        .child(Button::new("dialog-send", Variant::Primary, "Send").render(p)),
                ),
        ),
    );
    s.states("dialog's close button", |id| {
        IconButton::new(id, Lucide::Close, IconSize::Medium)
            .name("Close")
            .render(p)
            .into_any_element()
    });
}
