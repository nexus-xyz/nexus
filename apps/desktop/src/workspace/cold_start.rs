//! A cold start opens on New session from its first frame (design page "Cold start: the home builds itself"). A window
//! signed in at launch draws the home before its account is read; the home's mark spins in and turns while the window
//! still loads, then settles ([`motion::LaunchMark`]). When the account arrives, the home is opened for real
//! (`start_new_session`), which restores the organization's form, as a launch always did.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use crate::motion::{self, LaunchMark};
use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement, Styled};

/// The home's mark at New session.
pub(super) const MARK: f32 = 32.;

/// Whether a window opens on New session before its account: a main window (not the panel, Ask Nexus) signed in at
/// launch. Signed out, it shows the sign-in; restoring, the startup shell.
pub(super) fn opens_home(panel: bool, signed_in: bool) -> bool {
    !panel && signed_in
}

/// New session while what it shows still loads: whether it opened before the projects were read, whether the launch
/// drew it before its account, and the mark it turns meanwhile.
pub(super) struct HomeLoad {
    /// New session opened before the projects were read: it picks Code or a chat again once they are (`new_code.rs`,
    /// `settle_new_session`).
    pub(super) unsettled: bool,
    /// The window shows New session ahead of its account: the account's arrival opens it for real.
    early: bool,
    /// Something the home shows still loads. The mark turns while it holds.
    busy: Rc<Cell<bool>>,
    /// The home's mark for this launch; None in a window that did not open on the home (the mark is then drawn still).
    mark: Option<Entity<LaunchMark>>,
    /// When the window opened on the home, for the parts that rise in after the mark.
    opened: Option<Instant>,
}

impl HomeLoad {
    /// A window that opens on the home (`home`: signed in at launch, not the panel) gets a turning mark.
    pub(super) fn new<T: 'static>(home: bool, cx: &mut Context<T>) -> HomeLoad {
        let busy = Rc::new(Cell::new(home));
        let mark = home.then(|| {
            let busy = busy.clone();
            cx.new(|cx| LaunchMark::new(MARK, busy, cx))
        });
        HomeLoad {
            unsettled: false,
            early: home,
            busy,
            mark,
            opened: home.then(Instant::now),
        }
    }

    /// Whether the home was drawn before the account; true once, at the account's arrival.
    pub(super) fn take_early(&mut self) -> bool {
        std::mem::take(&mut self.early)
    }

    /// Nothing the home shows waits any more: the mark settles.
    pub(super) fn loaded(&self) {
        self.busy.set(false);
    }

    pub(super) fn mark(&self) -> Option<&Entity<LaunchMark>> {
        self.mark.as_ref()
    }
}

/// The home's parts in the order they rise in after the mark: each is a row of [`motion::land`]'s stagger.
#[derive(Clone, Copy)]
pub(super) enum Rise {
    Heading = 2,
    Composer = 4,
}

impl HomeLoad {
    /// `content`, one of the home's parts: it rises in after the mark in the window's first moments, else it shows in
    /// place.
    pub(super) fn rise<E: IntoElement + Styled + 'static>(&self, content: E, part: Rise) -> AnyElement {
        let id = match part {
            Rise::Heading => "cold-start-heading",
            Rise::Composer => "cold-start-composer",
        };
        motion::land(content, id, self.opened, part as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_main_window_signed_in_at_launch_opens_on_the_home() {
        assert!(opens_home(false, true));
        assert!(!opens_home(true, true), "the panel stays on its chat");
        assert!(!opens_home(false, false), "signed out shows the sign-in");
    }

    #[test]
    fn the_heading_and_then_the_composer_follow_the_mark() {
        assert!(motion::row_delay(Rise::Heading as usize) > std::time::Duration::ZERO);
        assert!(motion::row_delay(Rise::Composer as usize) > motion::row_delay(Rise::Heading as usize));
    }

    #[gpui_kit::test]
    fn only_a_window_that_opens_on_the_home_gets_a_turning_mark(cx: &mut gpui_kit::TestAppContext) {
        let (home, other) = cx.update(|cx| {
            let home = cx.new(|cx| HomeLoad::new(true, cx));
            let other = cx.new(|cx| HomeLoad::new(false, cx));
            (home, other)
        });
        cx.update(|cx| {
            assert!(home.read(cx).mark().is_some());
            assert!(other.read(cx).mark().is_none());
        });
        home.update(cx, |start, _| {
            assert!(start.take_early());
            assert!(!start.take_early(), "the account's arrival opens the home once");
        });
    }
}
