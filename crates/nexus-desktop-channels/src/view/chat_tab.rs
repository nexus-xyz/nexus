//! What the channel list adds in the new design's Chat tab: a line for a section with nothing in it, so a list that
//! is loading, failed or empty says which. The classic sidebar shares the actions and uses a shorter list.
use super::*;
use crate::i18n::tr;

/// The rail's list holds this many rows before it scrolls inside itself. The tab gives it a whole column, where the
/// classic sidebar has twelve rows to spare.
pub(super) const RAIL_ROWS: usize = 50;

/// Why a section of the list has no rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bare {
    Loading,
    Failed,
    NoChannels,
    NoDirect,
}

/// Why there are no channels. `listed`: the server answered with its direct messages, which come with the channels.
/// Without that, a read still out is the list's own.
pub(super) fn no_channels(listed: bool, loading: bool, failed: bool) -> Bare {
    if listed {
        Bare::NoChannels
    } else if failed {
        Bare::Failed
    } else if loading {
        Bare::Loading
    } else {
        Bare::NoChannels
    }
}

impl Channels {
    pub(super) fn why_no_channels(&self) -> Bare {
        no_channels(self.directory.rooms.is_some(), self.loading, self.problem.is_some())
    }

    pub(super) fn bare_row(&self, bare: Bare, p: Palette, cx: &Context<Self>) -> AnyElement {
        let text = match bare {
            Bare::Loading => tr("Loading channels…"),
            Bare::Failed => tr("Couldn't load."),
            Bare::NoChannels => tr("No channels yet."),
            Bare::NoDirect => tr("No direct messages yet."),
        };
        h_flex()
            .h(px(super::navigation::NAV_HEIGHT))
            .pl(px(30.))
            .pr(px(3.))
            .gap(px(6.))
            .child(label(text, p).flex_1().min_w_0())
            .when(bare == Bare::Failed, |row| {
                row.child(
                    action("board-list-retry", tr("Retry"), p)
                        .debug_selector(|| "board-list-retry".into())
                        .on_click(cx.listener(|this, _, w, cx| this.reload_directory(w, cx))),
                )
            })
            .into_any_element()
    }
}

/// The dot on a direct message that waits, as the rail's own.
pub(super) fn waiting_dot(p: Palette) -> Div {
    div()
        .size(px(6.))
        .mr(px(2.))
        .flex_none()
        .rounded_full()
        .bg(p.status_info)
}

#[cfg(test)]
mod tests {
    use super::{Bare, no_channels};

    #[test]
    fn a_message_read_after_the_list_never_reads_as_the_list_loading_or_failing() {
        assert_eq!(no_channels(false, true, false), Bare::Loading);
        assert_eq!(
            no_channels(false, true, true),
            Bare::Failed,
            "a retry is still a failure"
        );
        assert_eq!(no_channels(false, false, false), Bare::NoChannels);
        // The server has private conversations only, and one of them is loading or failed.
        assert_eq!(no_channels(true, true, false), Bare::NoChannels);
        assert_eq!(no_channels(true, false, true), Bare::NoChannels);
    }
}
