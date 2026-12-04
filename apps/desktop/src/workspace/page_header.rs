//! The open page's header in the Workbench's Artifacts tab, as Claude Desktop's side panel: on the left the title,
//! which opens the session's artifacts to switch to (`artifact_switcher.rs`), and the version stepper; on the right
//! Share, Comments, ⋯ (the page's actions: Reload, Open in browser, Copy link, Version history, Download, Delete…) and
//! Full view. The header has no Close: the Artifacts tab closes from the Workbench strip, as its other tools do.
//! Comments shows how many threads are open and shows or hides the page's comments rail (`page_comments.rs`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::share_ui::{share_face, share_tip};
use super::{View, Workspace, bar_button};
use crate::library::Action;
use crate::palette::Palette;

/// Below this Workbench width, Share shows its icon only, so the title keeps room before anything else gives way.
pub(super) const SHARE_LABEL_MIN_WIDTH: f32 = 400.;

impl Workspace {
    /// The header, `height` tall: the title and its switcher, the version stepper, Share, Comments, the actions and
    /// Full view. `narrow` drops Share's label and the stepper's.
    pub(super) fn render_page_header(
        &self,
        title: SharedString,
        height: f32,
        narrow: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let full = self.side.page_full();
        // Read from the Library, the page fills the main view: ‹ Artifacts leads, Open in session joins Share, and Full
        // view has nothing to add.
        let reading = self.library_reading();
        let media = self.artifact_media().is_some();
        // On media, Full view needs the file read; in a narrow Workbench it moves into ⋯ (`ArtifactMedia::menu`).
        let full_button = !reading && (!media || (self.artifact_media_ready() && !narrow));
        h_flex()
            .h(px(height))
            .flex_none()
            .pl(px(crate::side::INSET - 8.))
            .pr(px(8.))
            .gap(px(4.))
            .border_b_1()
            .border_color(palette.border)
            .when(reading, |header| header.child(self.render_library_back(narrow, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(self.render_page_title(title, palette, cx))
                    .children(match self.artifact_media() {
                        Some(shown) => shown.render_stepper(narrow, palette, cx.entity().downgrade()),
                        None => self.render_version_stepper(narrow, palette, cx),
                    }),
            )
            .children(self.render_open_in_session(reading && !narrow, cx))
            .children(self.render_page_share(narrow, cx))
            .children(self.render_page_comments_button(palette, cx))
            .child(self.render_page_actions(reading && narrow, narrow && !reading, cx))
            .when(full_button, |header| {
                header.child(
                    bar_button(
                        "page-full-view",
                        if full { Lucide::Minimize2 } else { Lucide::Maximize2 },
                        palette,
                    )
                    .debug_selector(|| "page-full-view".into())
                    .tooltip(move |window, cx| {
                        Tooltip::new(if full { "Leave full view (Esc)" } else { "Full view" }).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if media && !full {
                            this.artifact_media_full_view(window, cx);
                        } else {
                            this.toggle_page_full_view(window, cx);
                        }
                    })),
                )
            })
    }

    /// Open in session, when `shown` and the app knows the session the page came from.
    fn render_open_in_session(&self, shown: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !shown || self.page_origin().is_none() {
            return None;
        }
        Some(
            Button::new("page-open-in-session")
                .label("Open in session")
                .ghost()
                .flex_none()
                .tooltip("Go to the session that made this page")
                .debug_selector(|| "page-open-in-session".into())
                .on_click(cx.listener(|this, _, window, cx| this.open_page_in_session(window, cx)))
                .into_any_element(),
        )
    }

    /// The title, with a caret that opens the session's artifacts (`artifact_switcher.rs`): in a chat or a Code session.
    /// Elsewhere (the Library, Home) it shows its title only. A title too long for the header fades out at its right
    /// edge, as a sidebar session's does (`title_fade.rs`), and hovering it shows the whole title.
    fn render_page_title(&self, title: SharedString, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if !matches!(self.view, View::Code(_) | View::Chat) {
            let tip = title.clone();
            return div()
                .id("page-title")
                .px(px(8.))
                .min_w(px(0.))
                .flex()
                .overflow_hidden()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.strong)
                .debug_selector(|| "page-title".into())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(super::title_fade::fitted_fading_title(title))
                .into_any_element();
        }
        let workspace = cx.entity().downgrade();
        Button::new("page-title")
            .child(super::title_fade::fitted_fading_title(title.clone()))
            .dropdown_caret(true)
            .ghost()
            // A button does not shrink by default, so a long title would push past Share and Full view.
            .flex_shrink(1.)
            .min_w(px(0.))
            .max_w_full()
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .tooltip(format!("{title} · Switch artifact"))
            .accessibility_label(format!("{title}. Switch to another artifact of this session"))
            .debug_selector(|| "page-title".into())
            // The list is read when the menu opens, not on every frame: it walks the session's blocks.
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let Some(workspace) = workspace.upgrade() else {
                    return menu;
                };
                workspace.update(cx, |this, cx| {
                    let artifacts = this.session_artifacts();
                    this.artifact_switcher_menu(menu, artifacts, palette, cx)
                })
            })
            .into_any_element()
    }

    /// ‹ v2 of 3 ›: the open page's versions, when it has more than one. `narrow` keeps the arrows only.
    fn render_version_stepper(&self, narrow: bool, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (shown, newest) = self.page_version_steps().filter(|(_, newest)| *newest > 1)?;
        let (back, forward) = super::artifact_switcher::steps(shown, newest);
        let arrow = |id: &'static str, icon: Lucide, to: Option<u32>, forward: bool, cx: &mut Context<Self>| {
            let tip: SharedString = match to {
                Some(version) => format!("Version {version}").into(),
                None if forward => "This is the newest version".into(),
                None => "This is the first version".into(),
            };
            bar_button(id, icon, palette)
                .debug_selector(move || id.into())
                .when(to.is_none(), |button| button.opacity(0.4).cursor_default())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.step_page_version(forward, cx)))
        };
        Some(
            h_flex()
                .flex_none()
                .items_center()
                .child(arrow("page-version-back", Lucide::ChevronLeft, back, false, cx))
                .when(!narrow, |stepper| {
                    stepper.child(
                        div()
                            .px(px(2.))
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .debug_selector(|| "page-version".into())
                            .child(format!("v{shown} of {newest}")),
                    )
                })
                .child(arrow("page-version-forward", Lucide::ChevronRight, forward, true, cx))
                .into_any_element(),
        )
    }

    /// ⋯: the open page's actions. Reload first, then the Library's actions for its item (`page_menu`). `session_first`:
    /// the header had no room for Open in session, so it leads the menu. On an image or a video: Open with default app
    /// and Download… (`ArtifactMedia::menu`), with Full view first when `narrow`.
    fn render_page_actions(&self, session_first: bool, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let workspace = cx.entity().downgrade();
        Button::new("page-actions")
            .icon(Lucide::Ellipsis)
            .ghost()
            .flex_none()
            .w(px(28.))
            .h(px(28.))
            .accessibility_label("Artifact actions")
            .tooltip("Artifact actions")
            .debug_selector(|| "page-actions".into())
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, cx| {
                let Some(workspace) = workspace.upgrade() else {
                    return menu;
                };
                if session_first && workspace.read(cx).page_origin().is_some() {
                    let open = workspace.downgrade();
                    menu = menu
                        .item(PopupMenuItem::new("Open in session").on_click(move |_, window, cx| {
                            if let Some(workspace) = open.upgrade() {
                                workspace.update(cx, |this, cx| this.open_page_in_session(window, cx));
                            }
                        }))
                        .separator();
                }
                if let Some(shown) = workspace.read(cx).artifact_media() {
                    return shown.menu(menu, narrow, workspace.downgrade());
                }
                let (reloads, more) = {
                    let this = workspace.read(cx);
                    (
                        this.page_reloads(),
                        this.page_item().is_some() || this.page_link().is_some(),
                    )
                };
                if reloads {
                    let reload = workspace.downgrade();
                    menu = menu.item(PopupMenuItem::new("Reload").on_click(move |_, window, cx| {
                        if let Some(workspace) = reload.upgrade() {
                            workspace.update(cx, |this, cx| this.reload_page(window, cx));
                        }
                    }));
                    if more {
                        menu = menu.separator();
                    }
                }
                workspace.update(cx, |this, cx| this.page_menu(menu, cx))
            })
            .into_any_element()
    }

    /// Comments, with the open threads' count: it shows or hides the comments rail. None for a page without comments
    /// for you (a shared chat, a page Gateway did not name, or one Gateway refuses comments on).
    fn render_page_comments_button(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, shown) = self.page_comments_state(cx)?;
        let tip: SharedString = if shown {
            "Hide comments".into()
        } else {
            comments_label(open).into()
        };
        Some(
            div()
                .id("page-comments")
                .h(px(28.))
                .min_w(px(28.))
                .px(px(6.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .rounded(px(crate::tokens::radius::CONTROL))
                .cursor_pointer()
                .when(shown, |button| button.bg(palette.selected))
                .hover(|style| style.bg(palette.hover))
                .active(|style| style.opacity(0.8))
                .child(super::glyph(Lucide::MessageSquare, palette.icon).size(px(16.)))
                .when_some(open.filter(|open| *open > 0), |button, open| {
                    button.child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.foreground)
                            .child(open.to_string()),
                    )
                })
                .debug_selector(|| "page-comments".into())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_page_comments(cx)))
                .into_any_element(),
        )
    }

    /// Share, for a page of yours the Library lists: it opens the Share dialog. None for anything you cannot share.
    fn render_page_share(&self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let admin = self
            .org_scope
            .account
            .as_ref()
            .is_some_and(|a| matches!(a.role.as_str(), "owner" | "admin"));
        let item = self.page_item()?;
        if !item.actions(admin).contains(&Action::Share) {
            return None;
        }
        let (icon, label) = share_face(self.page_shared());
        Some(
            Button::new("page-share")
                .icon(icon)
                .ghost()
                .when(!narrow, |button| button.label(label))
                .flex_none()
                .accessibility_label(label)
                .tooltip(share_tip(self.page_shared()))
                .debug_selector(|| "page-share".into())
                .on_click(cx.listener(|this, _, window, cx| this.share_page(window, cx)))
                .into_any_element(),
        )
    }
}

/// What the Comments button says to a screen reader and in its tooltip.
fn comments_label(open: Option<usize>) -> String {
    match open {
        Some(1) => "Comments, 1 open".into(),
        Some(open) if open > 0 => format!("Comments, {open} open"),
        _ => "Comments".into(),
    }
}

#[cfg(test)]
#[path = "page_header_tests.rs"]
mod view_tests;

#[cfg(test)]
mod label_tests {
    #[test]
    fn the_comments_label_counts_open_threads() {
        assert_eq!(super::comments_label(None), "Comments");
        assert_eq!(super::comments_label(Some(0)), "Comments");
        assert_eq!(super::comments_label(Some(1)), "Comments, 1 open");
        assert_eq!(super::comments_label(Some(3)), "Comments, 3 open");
    }
}
