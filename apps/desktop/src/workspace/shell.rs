//! What the app around the window asks of the workspace (`windows.rs`, `tray.rs`): the tray's rows, the menu's state,
//! and an agent's window commands (`windows/agent.rs`).
//!
//! Every tray row but Ask Nexus acts on an app window, never on the quick panel: New Chat starts a chat, Settings…
//! opens Settings › This computer, and Check for Updates… opens it at Desktop updates. A window opened for the row
//! waits for its sign-in (a recent chat) or its account (the others) and does the row then, in place of its landing.

use gpui_kit::*;
use nexus_workbench::app_actions::WindowCommand;
use nexus_workbench::linked::OrchError;
use serde_json::{Value, json};

use super::{Auth, SettingsSection, View, Workspace};
use crate::model::SessionSummary;
use crate::pages::PageId;
use crate::tray::{Command, MenuState};

/// The Settings field Check for Updates… opens at (`settings_registry.rs`).
const UPDATES_FIELD: &str = "desktop-updates";

/// A tray row a window does, kept while the window waits for it (`Workspace::tray_pending`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TrayPlace {
    /// A recent chat, or the chat the panel left: opened once signed in.
    Session(SessionSummary),
    /// New Chat: a new chat, the composer focused.
    NewChat,
    /// Settings…: Settings › This computer.
    Settings,
    /// Check for Updates…, or a refused Restart to Update: Settings › This computer at Desktop updates.
    Updates,
}

impl TrayPlace {
    /// The place a tray row asks of a window. None for the rows the app does (`windows.rs`).
    pub(crate) fn of(command: Command) -> Option<TrayPlace> {
        match command {
            Command::Session { id, title } => Some(TrayPlace::Session(SessionSummary {
                id,
                title,
                day: None,
                at_ms: None,
            })),
            Command::NewChat => Some(TrayPlace::NewChat),
            Command::Settings => Some(TrayPlace::Settings),
            Command::CheckForUpdates | Command::RestartToUpdate => Some(TrayPlace::Updates),
            Command::Feedback
            | Command::Open
            | Command::NewWindow
            | Command::Panel
            | Command::TogglePanel
            | Command::Record
            | Command::RecordCancel
            | Command::Quit => None,
        }
    }

    /// Whether the window can go there now. A chat needs the sign-in. The others wait for the account too, so the
    /// window's landing (`last_place.rs`) does not replace them.
    pub(crate) fn ready(&self, signed_in: bool, account: bool) -> bool {
        match self {
            TrayPlace::Session(_) => signed_in,
            TrayPlace::NewChat | TrayPlace::Settings | TrayPlace::Updates => signed_in && account,
        }
    }
}

impl Workspace {
    /// A tray row that works in the window.
    pub(crate) fn on_tray(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        // The window's feedback dialog.
        if command == Command::Feedback {
            if self.account_gateway().is_some() {
                self.open_feedback(window, cx);
            } else {
                self.show_notice("Sign in to send feedback.", None, std::time::Duration::from_secs(8), cx);
            }
            return;
        }
        if let Some(place) = TrayPlace::of(command) {
            self.go_tray(place, window, cx);
        }
    }

    /// Go to `place` now, or once the window is ready for it ([`Workspace::tray_ready`]).
    pub(crate) fn go_tray(&mut self, place: TrayPlace, window: &mut Window, cx: &mut Context<Self>) {
        if self.tray_place_ready(&place, cx) {
            self.tray_go_now(place, window, cx);
        } else {
            self.tray_pending = Some(place);
        }
    }

    /// The sign-in or the account came back: the row kept for it goes now. Answers whether one went.
    pub(super) fn tray_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.tray_pending.take() {
            Some(place) if self.tray_place_ready(&place, cx) => {
                self.tray_go_now(place, window, cx);
                true
            }
            kept => {
                self.tray_pending = kept;
                false
            }
        }
    }

    fn tray_place_ready(&self, place: &TrayPlace, cx: &App) -> bool {
        (self.is_local() && !matches!(place, TrayPlace::Session(_)))
            || place.ready(
                matches!(self.auth, Auth::SignedIn),
                self.org_scope.account(cx).is_some(),
            )
    }

    fn tray_go_now(&mut self, place: TrayPlace, window: &mut Window, cx: &mut Context<Self>) {
        let computer = SettingsSection::Page(PageId::DesktopApp);
        match place {
            TrayPlace::Session(session) => self.open(&session, window, cx),
            TrayPlace::NewChat if self.is_local() => self.start_new_session(window, cx),
            TrayPlace::NewChat => self.start_new_session(window, cx),
            TrayPlace::Settings => self.open_settings(computer, window, cx),
            TrayPlace::Updates => self.open_settings_field(computer, UPDATES_FIELD, window, cx),
        }
    }

    /// Whether this window shows session `thread`: an agent's window command for it comes here first.
    pub(crate) fn shows_session(&self, thread: &str) -> bool {
        matches!(&self.view, View::Code(view) if view.id == thread)
    }

    /// An agent's window command, which the store's owner already checked (`windows/agent.rs`).
    pub(crate) fn on_window_command(
        &mut self,
        command: &WindowCommand,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Result<Value, OrchError> {
        match command {
            WindowCommand::Read => Ok(json!({
                "view": view_state(&self.view),
                "side_pane": self.workbench_visible(),
                "sidebar": self.sidebar.open,
            })),
        }
    }

    /// Show who is signed in and the recent chats in the tray's menu.
    pub(super) fn sync_tray(&self, cx: &mut App) {
        let signed_in = matches!(self.auth, Auth::SignedIn);
        let shortcut = crate::prefs::shortcut(cx).1.active;
        let record_shortcut = crate::prefs::shortcut_of(cx, nexus_desktop_core::prefs::Slot::Record)
            .1
            .active;
        crate::tray::sync(
            cx,
            MenuState::new(signed_in, self.chat_sessions.state(cx).list())
                .with_shortcut(shortcut)
                .with_record(crate::record::available(), record_shortcut),
        );
    }
}

/// What the main area shows, as `window.read` tells an agent: `{"kind"}`, with the session's id, the Settings section
/// (`<page>#<section>`, as a `nexus://settings/` link names it) or the page.
pub(super) fn view_state(view: &View) -> Value {
    let kind = |kind: &str| json!({ "kind": kind });
    match view {
        View::Chat => kind("chat"),
        View::Code(view) if view.is_draft() => kind("new_session"),
        View::Code(view) => json!({"kind": "session", "id": view.id}),
        View::NewCode => kind("new_session"),
        View::Library => kind("library"),
        View::Inbox => kind("inbox"),
        View::TeamSessions => kind("team_sessions"),
        View::Docs => kind("docs"),
        View::Issues => kind("issues"),
        View::Models => kind("models"),
        View::Settings(section) => json!({"kind": "settings", "section": settings_address(*section)}),
        View::Page(page) => json!({"kind": "page", "page": page.web_path()}),
        View::Pull(_) => kind("pull_request"),
    }
}

/// A Settings section's address: its page's slug, then its anchor when it has one (`computer#servers`).
fn settings_address(section: SettingsSection) -> String {
    match (section.dest().slug(), section.anchor()) {
        (page, "") => page.to_string(),
        (page, anchor) => format!("{page}#{anchor}"),
    }
}
