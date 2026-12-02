//! "Credit Nexus as co-author" (Settings › This computer › App): whether commits made in Nexus sessions end with a
//! `Co-authored-by` line for Nexus. On by default. It is the person's global git config
//! (`hook.nexus-commit-trailer.enabled`, `nexus_client::commit_trailer`), not a setting of the app, so the CLI, the
//! terminals and every agent follow it, and this build may change it while the other app owns the settings.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::commit_trailer;

use super::desktop_app::off_thread;
use super::{palette, ui};

/// What the switch says.
const DETAIL: &str = "Adds a Co-authored-by: Nexus line to commits made in Nexus sessions.";

pub(super) struct CoAuthor {
    /// The saved switch; None until git config is read.
    on: Option<bool>,
    saving: bool,
    error: Option<SharedString>,
}

impl CoAuthor {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        off_thread(cx, commit_trailer::enabled, |this: &mut CoAuthor, on, _| {
            this.on = Some(on);
        });
        CoAuthor {
            on: None,
            saving: false,
            error: None,
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        let Some(on) = self.on.map(|on| !on) else {
            return;
        };
        if self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        off_thread(
            cx,
            move || commit_trailer::set_enabled(on).map(|()| commit_trailer::enabled()),
            |this: &mut CoAuthor, saved, _| {
                this.saving = false;
                match saved {
                    Ok(on) => this.on = Some(on),
                    Err(error) => this.error = Some(format!("Could not change your git config: {error}").into()),
                }
            },
        );
        cx.notify();
    }
}

impl Render for CoAuthor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let locked = self.on.is_none() || self.saving;
        let switch = ui::switch("app-co-author", self.on.unwrap_or(true), locked, palette);
        let control = if locked {
            switch.into_any_element()
        } else {
            switch
                .on_click(cx.listener(|this, _, _, cx| this.toggle(cx)))
                .into_any_element()
        };
        v_flex()
            .child(ui::setting_row("Credit Nexus as co-author", DETAIL, control, palette))
            .children(
                self.error
                    .clone()
                    .map(|error| ui::error_line(error, palette).px(px(16.)).pb(px(10.))),
            )
    }
}
