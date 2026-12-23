//! Settings › Repositories: `nexus-desktop-account`'s page, with this app's sign-in.

use std::rc::Rc;

use gpui_kit::*;
use nexus_desktop_account::repositories;

use super::{Ctx, ui};

/// Whether the settings nav opens this page here (true) or in the browser.
pub const NATIVE: bool = true;

pub fn build(ctx: Ctx, _window: &mut Window, cx: &mut App) -> Option<AnyView> {
    Some(repositories::build(Rc::new(ctx), cx))
}

pub(super) fn build_locked(cx: &mut App) -> AnyView {
    ui::locked_page(cx, repositories::locked)
}
