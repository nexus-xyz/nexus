//! A cold start opens on New session from its first frame (design page "Cold start: the home builds itself"). A window
//! signed in at launch draws the home before its account is read; the home's mark spins in and turns while the window
//! still loads, then settles ([`motion::LaunchMark`]). When the account arrives, the home is opened for real
//! (`start_new_session`), which restores the organization's form, as a launch always did.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use crate::motion::{self, LaunchMark};
use crate::palette::Palette;
use gpui_kit::component::h_flex;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Styled, div, px, relative,
};

/// The home's mark at New session.
pub(super) const MARK: f32 = crate::ui::chat_message::MARK;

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
    /// The parts that wait on their own reads, each with its placeholder.
    pub(super) lanes: Lanes,
    /// An organization switch on its way: until the next organization's account is read, its lists wait as a cold
    /// start's do, under the organization picked.
    switch: Option<Switch>,
    /// How many times the home opened as a launch's (the launch, then each organization switch): its parts' motion ids.
    round: u64,
}

/// An organization switch on its way (`switch_org`): the organization picked, and the one left, whose late reads do not
/// end the wait.
pub(super) struct Switch {
    pub(super) to: super::org_menu::Org,
    from: Option<String>,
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
            lanes: Lanes::default(),
            switch: None,
            round: 0,
        }
    }

    /// The person picked organization `to`, leaving `from`: the sidebar and the home's recents wait for its lists as a
    /// cold start's do (a still placeholder, then breathing, then the list rises in), and the switcher names it. With
    /// `home` (a main window, not the panel), the main area opens as a launch's does too: New session ahead of the
    /// account, its mark spinning in and turning while the organization loads, the heading and composer rising after it.
    pub(super) fn switching<T: 'static>(
        &mut self,
        to: super::org_menu::Org,
        from: Option<String>,
        home: bool,
        cx: &mut Context<T>,
    ) {
        self.switch = Some(Switch { to, from });
        if !home {
            return;
        }
        self.early = true;
        self.busy.set(true);
        let busy = self.busy.clone();
        self.mark = Some(cx.new(|cx| LaunchMark::new(MARK, busy, cx)));
        self.opened = Some(Instant::now());
        // A home already on screen keeps its parts' finished motion by id: new ids play it again.
        self.round += 1;
    }

    /// The switch on its way, if any.
    pub(super) fn switch(&self) -> Option<&Switch> {
        self.switch.as_ref()
    }

    /// An account was read for `org`: unless it is the organization left (a late read), the switch is over and the
    /// organization's own reads take the wait over (`sidebar_loading`).
    pub(super) fn account_read(&mut self, org: &str) {
        if self
            .switch
            .as_ref()
            .is_some_and(|switch| switch.from.as_deref() != Some(org))
        {
            self.switch = None;
        }
    }

    /// The switch failed, or the window signed out: nothing waits on it any more.
    pub(super) fn switch_ended(&mut self) {
        self.switch = None;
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

/// One part of the window that loads on its own (the sidebar's projects, the home's recents): when it started to wait
/// and when its data landed, so its placeholder breathes from the start of the wait and its content rises in only just
/// after it landed. The draw reads it as it goes (`wait` while the placeholder shows, `arrived` once the content does):
/// nothing else keeps it.
#[derive(Default)]
pub(super) struct Lane {
    since: Cell<Option<Instant>>,
    landed: Cell<Option<Instant>>,
}

impl Lane {
    /// The part waits: since when. A wait after the part had landed (another organization's list) starts again.
    pub(super) fn wait(&self) -> Instant {
        if self.landed.take().is_some() {
            self.since.set(None);
        }
        let since = self.since.get().unwrap_or_else(Instant::now);
        self.since.set(Some(since));
        since
    }

    /// The part shows its content: when it landed, or None when it never waited (it shows in place).
    pub(super) fn arrived(&self) -> Option<Instant> {
        self.since.get()?;
        let landed = self.landed.get().unwrap_or_else(Instant::now);
        self.landed.set(Some(landed));
        Some(landed)
    }
}

/// The parts of the window that wait on their own reads.
#[derive(Default)]
pub(super) struct Lanes {
    /// The sidebar's sections and projects (`sidebar_loading`).
    pub(super) projects: Lane,
    /// The home's "Pick up where you left off" (`render_recents`).
    pub(super) recents: Lane,
}

/// The head of the home's recents, "Pick up where you left off"; the list adds "All sessions" at its end.
pub(super) fn recents_head(palette: Palette) -> Div {
    h_flex()
        .h(px(28.))
        .px(px(8.))
        .justify_between()
        .text_size(px(12.))
        .text_color(palette.faint)
        .child("Pick up where you left off")
}

/// A recent session's row before the sessions are read, at a row's size: the status mark, the title (`title` of the
/// width) and the age, as grey bars.
pub(super) fn recent_placeholder(title: f32, palette: Palette) -> Div {
    let bar = |width: gpui_kit::DefiniteLength, height: f32| {
        div()
            .flex_none()
            .w(width)
            .h(px(height))
            .rounded(px(4.))
            .bg(palette.selected)
    };
    h_flex()
        .h(px(32.))
        .px(px(8.))
        .gap(px(8.))
        .child(
            div()
                .flex_none()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(bar(px(10.).into(), 10.).rounded_full()),
        )
        .child(bar(relative(title), 10.))
        .child(div().flex_1())
        .child(bar(px(28.).into(), 8.))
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
        let id = gpui_kit::ElementId::NamedInteger(id.into(), self.round);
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
    fn a_part_that_never_waited_shows_in_place() {
        assert_eq!(Lane::default().arrived(), None);
    }

    #[test]
    fn a_part_waits_from_its_first_draw_and_lands_once() {
        let lane = Lane::default();
        let since = lane.wait();
        assert_eq!(lane.wait(), since, "drawn again, it keeps waiting from the start");
        let landed = lane.arrived().expect("it waited, so it lands");
        assert!(landed >= since);
        assert_eq!(lane.arrived(), Some(landed), "drawn again, it keeps the landing time");
    }

    #[test]
    fn a_new_wait_after_landing_starts_again() {
        let lane = Lane::default();
        let first = lane.wait();
        lane.arrived();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(lane.wait() > first);
        assert!(lane.landed.get().is_none());
    }

    fn org(id: &str) -> super::super::org_menu::Org {
        super::super::org_menu::Org {
            id: id.into(),
            slug: Some(id.into()),
            name: id.to_uppercase(),
            personal: false,
            current: false,
            logo: None,
            role: None,
            provider_org_id: None,
        }
    }

    #[gpui_kit::test]
    fn a_switch_waits_for_the_next_organizations_account_not_a_late_read_of_the_old(cx: &mut gpui_kit::TestAppContext) {
        let load = cx.update(|cx| cx.new(|cx| HomeLoad::new(false, cx)));
        load.update(cx, |load, cx| {
            assert!(load.switch().is_none());
            load.switching(org("beta"), Some("alpha".into()), false, cx);
            assert_eq!(load.switch().map(|switch| switch.to.name.as_str()), Some("BETA"));
            load.account_read("alpha");
            assert!(
                load.switch().is_some(),
                "the organization left answers late: still waiting"
            );
            load.account_read("beta");
            assert!(
                load.switch().is_none(),
                "the next organization's account ends the switch"
            );
            load.switching(org("beta"), Some("alpha".into()), false, cx);
            load.switch_ended();
            assert!(load.switch().is_none(), "a failed switch waits no more");
        });
    }

    #[gpui_kit::test]
    fn a_switch_in_a_main_window_opens_the_home_as_a_launch_does(cx: &mut gpui_kit::TestAppContext) {
        let load = cx.update(|cx| cx.new(|cx| HomeLoad::new(false, cx)));
        load.update(cx, |load, cx| {
            load.switching(org("beta"), None, false, cx);
            assert!(load.mark().is_none(), "the panel's switch draws no home");
            assert!(!load.take_early());
            load.switching(org("beta"), None, true, cx);
            assert!(load.mark().is_some(), "the mark spins in again");
            assert!(load.busy.get(), "and turns while the organization loads");
            assert_eq!(load.round, 1, "the heading and composer rise again");
            assert!(load.opened.is_some());
            assert!(load.take_early(), "the next account opens the home for real");
        });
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
