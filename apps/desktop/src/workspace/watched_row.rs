//! A watched command's exit notice in a Code session (`nexus_desktop_transcript::watched_row` draws it): a click opens
//! the command in the Workbench's Commands list.

use gpui_kit::*;
use nexus_desktop_transcript::watched_row::watched_row;
use nexus_workbench::terminal::WatchNotice;

use super::Workspace;
use crate::palette::Palette;

impl Workspace {
    /// A watched command's row; a click opens the command when it can.
    pub(super) fn render_watched(
        &self,
        ix: usize,
        notice: &WatchNotice,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.command_opens(&notice.id, cx).then(|| {
            let id = notice.id.clone();
            cx.listener(move |this, _: &ClickEvent, window, cx| this.open_command(id.clone(), window, cx))
        });
        watched_row(ix, notice, palette, open)
    }
}
