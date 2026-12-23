//! The Assistant's place in the window: its row over New session, its address, and its page where the chat is.
//!
//! nexus.inc's page names where it serves the Assistant (`route::Boot`). A page that names none has no row for it, and
//! an address of the Assistant opens a new chat there.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_assistant::pane::Asks;
use nexus_desktop_assistant::thread_brief::Briefed as _;
use nexus_desktop_sidebar::rows::place_row_with;
use nexus_desktop_sidebar::view::{Sidebar, SidebarEvent};
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::window_head::bar_button;

use crate::app::{NexusWeb, narrow};
use crate::assistant::AssistantPage;

/// Makes the calls for the organization with this slug.
pub(crate) type Server = Rc<dyn Fn(&str) -> Rc<dyn Asks>>;

/// What the window holds for the Assistant.
#[derive(Default)]
pub struct AssistantOpen {
    server: Option<Server>,
    /// Kept while the person is signed in, so an answer goes on while they are elsewhere.
    page: Option<(Entity<AssistantPage>, [Subscription; 2])>,
    shown: bool,
    wanted: Option<Want>,
    /// The open conversation, for the address.
    conversation: Option<String>,
}

/// What the next frame opens.
#[derive(Clone)]
enum Want {
    /// The conversation as it was left.
    Last,
    /// The one in the address. None in it: a new one.
    Conversation(Option<String>),
}

impl AssistantOpen {
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn served_by(server: Server) -> AssistantOpen {
        AssistantOpen {
            server: Some(server),
            ..AssistantOpen::default()
        }
    }

    /// The sign-in ended.
    pub(crate) fn sign_out(&mut self) {
        self.page = None;
        self.shown = false;
        self.wanted = None;
        self.conversation = None;
    }

    /// This page has an Assistant.
    pub(crate) fn offered(&self) -> bool {
        self.server.is_some()
    }

    /// Whether the Assistant has the main column.
    pub(crate) fn active(&self) -> bool {
        self.shown
    }

    pub(crate) fn page(&self) -> Option<&Entity<AssistantPage>> {
        self.page.as_ref().map(|(page, _)| page)
    }

    /// The conversation for the address, while the Assistant shows.
    pub(crate) fn place(&self) -> Option<Option<String>> {
        self.shown.then(|| self.conversation.clone())
    }

    pub(crate) fn element(&self) -> AnyElement {
        let slot = div().flex_1().min_w(px(0.)).h_full();
        slot.children(self.page().cloned()).into_any_element()
    }

    /// Its row, first in the sidebar as on Desktop.
    pub(crate) fn row(&self, sb: &Sidebar, palette: Palette, cx: &App) -> Option<AnyElement> {
        if !self.offered() {
            return None;
        }
        let busy = self.page().is_some_and(|page| page.read(cx).busy());
        let mark = div()
            .size(px(16.))
            .flex_none()
            .child(motion::breathing_mark("assistant-row-mark", 16., palette.icon).breathing(busy));
        let row = place_row_with("assistant", mark, "Nexus", self.shown, palette);
        Some(
            focusable(row, palette)
                .on_click(sb.ask(SidebarEvent::OpenAssistant))
                .into_any_element(),
        )
    }
}

impl NexusWeb {
    /// Opens the Assistant as it was left, and gives it the address.
    pub(crate) fn open_assistant(&mut self, cx: &mut Context<Self>) {
        let opens = !self.assistant.active();
        self.want(Want::Last, cx);
        if opens {
            self.set_address(true);
        }
    }

    /// Opens what an address of the Assistant names, with no change to the address.
    pub(crate) fn want_assistant(&mut self, conversation: Option<String>, cx: &mut Context<Self>) {
        self.assistant.conversation = conversation.clone();
        self.want(Want::Conversation(conversation), cx);
    }

    /// Shows the Assistant as it was left, with no change to the address.
    pub(crate) fn want_assistant_again(&mut self, cx: &mut Context<Self>) {
        self.want(Want::Last, cx);
    }

    fn want(&mut self, want: Want, cx: &mut Context<Self>) {
        self.leave_channels();
        self.leave_inbox();
        self.leave_settings();
        self.elsewhere = None;
        self.list_open = false;
        self.assistant.shown = true;
        self.assistant.wanted = Some(want);
        cx.notify();
    }

    /// Puts the chat back in the main column. False: it was there.
    pub(crate) fn leave_assistant(&mut self) -> bool {
        self.assistant.wanted = None;
        std::mem::take(&mut self.assistant.shown)
    }

    /// Puts the chat back, whatever covered it. False: nothing did.
    pub(crate) fn uncover_chat(&mut self) -> bool {
        self.leave_channels()
            | self.leave_inbox()
            | self.leave_assistant()
            | self.leave_settings()
            | self.elsewhere.take().is_some()
    }

    /// Opens what was asked for since the last frame.
    pub(crate) fn follow_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(want) = self.assistant.wanted.take() else {
            return;
        };
        let (scope, person) = self.assistant_person();
        let org = self.org.clone().unwrap_or_default();
        let page = match (&self.assistant.page, &self.assistant.server) {
            (Some((page, _)), _) => page.clone(),
            (None, Some(server)) => {
                let asks = server(&org);
                let page = cx.new(|cx| AssistantPage::new(asks, scope.clone(), person.clone(), window, cx));
                let follows = [
                    // The address follows the conversation, in place: one visit is one entry in the history.
                    cx.subscribe(&page, |this, page, _: &crate::assistant::Moved, cx| {
                        this.assistant.conversation = page.read(cx).conversation().map(String::from);
                        if this.assistant.active() {
                            this.set_address(false);
                        }
                    }),
                    // The row breathes while an answer is written, and the accessibility copy reads the thread.
                    cx.observe(&page, |_, _, cx| cx.notify()),
                ];
                self.assistant.page = Some((page.clone(), follows));
                page
            }
            (None, None) => {
                // No Assistant here.
                self.leave_assistant();
                self.set_address(false);
                return;
            }
        };
        let types = !narrow(window);
        page.update(cx, |page, cx| {
            page.set_person(scope, person);
            page.brief_on_return(window, cx);
            if let Want::Conversation(id) = &want {
                page.open(id.as_deref(), window, cx);
            }
            if types {
                page.focus(window, cx);
            }
        });
    }

    /// The scope under the Assistant's name, and whom the first open greets.
    fn assistant_person(&self) -> (SharedString, (Option<String>, bool)) {
        let names = crate::shell::names(self.session());
        let account = self.session().and_then(|session| session.account.as_ref());
        let first = account
            .and_then(|account| account.person())
            .and_then(|name| name.split_whitespace().next().map(String::from));
        (names.organization, (first, names.personal))
    }

    /// New conversation, in the head while there is one to leave.
    pub(crate) fn render_assistant_head(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.assistant.page().filter(|_| self.assistant.active())?.clone();
        let offers = page.read(cx).can_start_over();
        let button = offers.then(|| {
            focusable(bar_button("agent-new", Lucide::MessageSquare, palette), palette)
                .debug_selector(|| "agent-new".into())
                .aria_label("New conversation")
                .on_click(cx.listener(move |this, _, window, cx| {
                    page.update(cx, |page, cx| {
                        page.open(None, window, cx);
                        page.focus(window, cx);
                    });
                    // A new entry in the history, so Back opens the one before again.
                    this.assistant.conversation = None;
                    this.set_address(true);
                }))
        });
        Some(
            div()
                .flex_1()
                .flex()
                .justify_end()
                .pr(px(8.))
                .children(button)
                .into_any_element(),
        )
    }
}
