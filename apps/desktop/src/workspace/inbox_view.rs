//! The Inbox (`ui/src/components/nexus-ui/inbox/`): what needs the person in this organization, in three tabs (All,
//! Needs you, Unread). Gateway's notifications (`/v1/notifications`) and this computer's Code sessions that wait for
//! the person or failed share one list. A row opens what it is about: an artifact in the Workbench's Artifacts tab, a
//! Code session in the main area. The Nexus UI pages this build does not draw (admin pages, approvals, another
//! organization's artifact) open in the Workbench's Browser tab. The page, its state and its rows' rules are in
//! `nexus-desktop-inbox`, which the browser app draws too.

use gpui_kit::*;
use nexus_desktop_inbox::state::InboxState;
use nexus_desktop_inbox::view::{self, InboxHost, InboxPage};

use super::{Place, View, Workspace};
use crate::code::Status;
use crate::inbox::{self, Entry, Filter, Item, Mark, Moment, Page, PageRequest, Target};
use crate::library::chrono_lite;
use crate::palette::Palette;
use crate::workspace::sidebar::waiting_messages_text;

/// The Inbox with nothing read yet. Its scope names the marks of a person Gateway did not name.
pub(super) fn new_state() -> InboxState {
    InboxState::new(uuid::Uuid::new_v4().to_string())
}

impl Workspace {
    pub(super) fn session_notice_scope(&self, cx: &App) -> Option<String> {
        let account = self.org_scope.account(cx)?;
        match &account.person_id {
            Some(person) => Some(serde_json::json!([self.gateway.url(), account.org, person]).to_string()),
            None => Some(format!(
                "volatile:{}",
                serde_json::json!([self.gateway.url(), account.org, self.inbox_state.scope])
            )),
        }
    }

    /// A loaded session reads its current completion, while pending requests still need an answer.
    pub(super) fn note_inbox_completion_seen(&self, cx: &mut App) {
        let View::Code(view) = &self.view else { return };
        if !view.loaded {
            return;
        }
        if let Some(entry) = self.inbox_entries(cx).into_iter().find(|entry| {
            entry.moment == Moment::Finished && !entry.read && entry.target == Some(Target::Code(view.id.clone()))
        }) {
            super::inbox_marks::mark(self.session_notice_scope(cx).as_deref(), &entry.id, false, cx);
        }
    }

    pub(super) fn open_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::inbox_marks::ensure(self.session_notice_scope(cx).as_deref(), cx);
        if !matches!(self.view, View::Inbox) {
            self.visit(Place::Inbox, cx);
        }
        self.reset_chat(cx);
        self.set_view(View::Inbox, cx);
        self.open_chat.edit_head(cx, |head| head.set_title("Inbox".into()));
        // The list takes the keys at once, so ↑ ↓ and Ctrl+K work without a click.
        self.focus_page(window, cx);
        self.inbox_state.note = None;
        self.reload_inbox();
        cx.notify();
    }

    /// Read the first page again; what was read stays on screen until the answer.
    pub(super) fn reload_inbox(&mut self) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let request = self.inbox_state.begin(None);
        account_gateway.load_notifications(request);
    }

    pub(super) fn inbox_loaded(&mut self, request: PageRequest, page: Result<Option<Page>, String>) {
        self.inbox_state.received(&request, page);
    }

    pub(super) fn notification_marked(&mut self, item: Result<Item, String>) {
        match item {
            Ok(item) => {
                if let Some(held) = self.inbox_state.items.iter_mut().find(|held| held.id == item.id) {
                    *held = item;
                }
            }
            Err(error) => {
                self.inbox_state.note = Some(format!("That didn't save: {error}").into());
                self.reload_inbox();
            }
        }
        if let Some(account) = self.account_gateway() {
            account.load_inbox();
        }
    }

    pub(super) fn notifications_read(&mut self, items: Vec<Result<Item, String>>) {
        let mut failed = 0;
        let mut first_error = None;
        for item in items {
            match item {
                Ok(item) => {
                    if let Some(held) = self.inbox_state.items.iter_mut().find(|held| held.id == item.id) {
                        *held = item;
                    }
                }
                Err(error) => {
                    failed += 1;
                    first_error.get_or_insert(error);
                }
            }
        }
        if let Some(error) = first_error {
            let what = if failed == 1 {
                "One item".to_string()
            } else {
                format!("{failed} items")
            };
            self.inbox_state.note = Some(format!("{what} didn't save: {error}").into());
        }
        // Pages not loaded yet changed too, and the Unread tab drops what is read.
        self.reload_inbox();
        if let Some(account) = self.account_gateway() {
            account.load_inbox();
        }
    }

    /// Read all: Gateway's notifications and this computer's session notices, in every tab.
    fn read_all_inbox(&mut self, cx: &mut Context<Self>) {
        let local: Vec<String> = self
            .inbox_entries_in(Filter::All, cx)
            .into_iter()
            .filter(|entry| !entry.remote && !entry.read)
            .map(|entry| entry.id)
            .collect();
        let local: Vec<&str> = local.iter().map(String::as_str).collect();
        super::inbox_marks::mark_each(self.session_notice_scope(cx).as_deref(), &local, false, cx);
        let known = self.inbox_state.read_all();
        if !self.inbox_state.unavailable
            && let Some(account) = self.account_gateway()
        {
            account.read_all_notifications(known);
        }
        self.inbox_state.unread = 0;
        cx.notify();
    }

    /// Mark a notification read, or put it away. The list changes at once; Gateway's answer follows.
    fn mark_notification(&mut self, id: &str, mark: Mark, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let state = &mut self.inbox_state;
        match mark {
            Mark::Read => {
                if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
                    item.read = true;
                }
            }
            Mark::Done => state.items.retain(|item| item.id != id),
        }
        state.note = None;
        account_gateway.mark_notification(id.to_string(), mark);
        cx.notify();
    }

    fn mark_inbox_entry(&mut self, id: &str, remote: bool, mark: Mark, cx: &mut Context<Self>) {
        if remote {
            self.mark_notification(id, mark, cx);
            return;
        }
        if !self
            .inbox_entries(cx)
            .iter()
            .any(|entry| entry.id == id && !entry.remote)
        {
            return;
        }
        super::inbox_marks::mark(self.session_notice_scope(cx).as_deref(), id, mark == Mark::Done, cx);
        cx.notify();
    }

    pub(super) fn set_inbox_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.inbox_state.filter == filter {
            return;
        }
        self.inbox_state.select_filter(filter);
        self.reload_inbox();
        cx.notify();
    }

    fn load_more_inbox(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let state = &mut self.inbox_state;
        let Some(cursor) = state.next_cursor.clone() else {
            return;
        };
        if state.loading_more {
            return;
        }
        let request = state.begin(Some(cursor));
        account_gateway.load_notifications(request);
        cx.notify();
    }

    /// The messages that wait in each session of this computer that has any.
    pub(super) fn waiting_message_counts(&self) -> std::collections::HashMap<String, usize> {
        self.runner
            .as_ref()
            .map(|runner| runner.waiting_message_counts())
            .unwrap_or_default()
    }

    /// The rows: Gateway's notifications and the local Code sessions that need the person, for the tab.
    fn inbox_entries(&self, cx: &App) -> Vec<Entry> {
        self.inbox_entries_in(self.inbox_state.filter, cx)
    }

    fn inbox_entries_in(&self, filter: Filter, cx: &App) -> Vec<Entry> {
        let marks = super::inbox_marks::read(self.session_notice_scope(cx).as_deref(), cx);
        let now = chrono::Local::now().timestamp_millis();
        let mut recent = Vec::new();
        let mut local = Vec::new();
        let waiting = self.waiting_message_counts();
        for project in &self.projects {
            for session in &project.sessions {
                if session.archived {
                    continue;
                }
                let machine_name = session
                    .machine
                    .as_deref()
                    .map(|id| {
                        self.servers
                            .iter()
                            .find(|server| server.id == id)
                            .map(|server| server.name.clone())
                            .or_else(|| {
                                self.cloud_ui
                                    .sessions
                                    .machines()
                                    .iter()
                                    .find(|machine| machine.id == id)
                                    .map(|machine| machine.label(crate::machines::Room::Compact))
                            })
                            .unwrap_or_else(|| "Remote machine".into())
                    })
                    .unwrap_or_else(|| "This computer".into());
                let context = format!("{} · {machine_name}", project.name);
                let status = self.session_status(session, cx);
                if matches!(status, Status::NeedsYou | Status::Failed) {
                    let mut entry = inbox::code_entry(
                        &session.id,
                        &session.title,
                        status == Status::Failed,
                        session.activity.listed_at.unwrap_or(session.updated_at),
                    );
                    entry.id = format!(
                        "code:{}:{}:{}:{}",
                        session.machine.as_deref().unwrap_or("local"),
                        session.id,
                        if status == Status::Failed { "error" } else { "waiting" },
                        entry.at_ms.unwrap_or(0)
                    );
                    entry.context = context;
                    entry.needs_you = true;
                    local.push(entry);
                } else if let Some(text) = kept_messages_text(status, waiting.get(&session.id)) {
                    let mut entry = inbox::kept_entry(
                        &session.id,
                        &session.title,
                        format!("{context} · {text}"),
                        session.activity.listed_at.unwrap_or(session.updated_at),
                    );
                    entry.needs_you = true;
                    local.push(entry);
                } else if let Some(at) = nexus_workbench::session_notices::completion(
                    session.activity.status,
                    session.archived,
                    session.created_at,
                    session.activity.listed_at,
                    now,
                ) {
                    recent.push(inbox::completion_entry(
                        &session.id,
                        &session.title,
                        session.machine.as_deref(),
                        context,
                        at,
                    ));
                }
            }
        }
        let apply = |entry: &mut Entry| {
            entry.read = marks.read(&entry.id, entry.needs_you, entry.at_ms.unwrap_or(0));
            marks.shown(&entry.id, entry.needs_you, entry.moment == Moment::Error)
        };
        local.retain_mut(apply);
        recent.retain_mut(apply);
        recent.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.id.cmp(&b.id)));
        recent.truncate(nexus_workbench::session_notices::MAX_RECENT);
        local.extend(recent);
        let remote = self.inbox_state.items.iter().map(inbox::entry);
        inbox::entries(local.into_iter().chain(remote).collect::<Vec<_>>(), filter)
    }

    /// Open what a row is about, and mark it read.
    fn open_inbox_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if !entry.read {
            self.mark_inbox_entry(&entry.id, entry.remote, Mark::Read, cx);
        }
        match &entry.target {
            Some(Target::Artifact(id)) => {
                let path = match self.org_scope.account(cx) {
                    Some(account) => format!("/app/{}/artifacts/{id}", account.org),
                    None => format!("/app?next=/artifacts/{id}"),
                };
                self.page_open.auto = false;
                // The engine starts while Gateway answers with the page's address.
                crate::web::warm();
                account_gateway.frame_artifact(id.clone(), path);
            }
            Some(Target::Code(id)) => self.open_code(id, window, cx),
            Some(Target::Org(path)) if crate::pages::skills::Target::parse(path).is_some() => {
                let skills = crate::pages::skills::Target::parse(path).expect("checked by the guard");
                self.open_skills_target(skills, window, cx);
            }
            Some(target @ (Target::Viewer(_) | Target::Org(_) | Target::Approval(_))) => {
                // A Nexus UI page shows in the Workbench's Browser tab, not in the person's own browser.
                let org = self
                    .org_scope
                    .account(cx)
                    .map(|account| account.org.clone())
                    .or_else(|| crate::desktop_settings::load().org);
                if let Some(url) = target.web_address(&self.gateway.site_url(), org.as_deref()) {
                    self.show_in_side_browser(&url, window, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    pub(super) fn render_inbox(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.inbox_state;
        let entries = self.inbox_entries(cx);
        // Read all covers every tab, so it shows while anything in the Inbox is unread.
        let any_unread = state.unread > 0
            || if state.filter == Filter::All {
                entries.iter().any(|entry| !entry.read)
            } else {
                self.inbox_entries_in(Filter::All, cx).iter().any(|entry| !entry.read)
            };
        let page = InboxPage {
            state,
            entries,
            any_unread,
            unavailable: "This Gateway doesn't keep an inbox for you. Your Code sessions that need you still show here.",
            now: chrono_lite::now(),
            narrow: false,
        };
        view::inbox(page, palette, cx)
    }
}

/// The line for messages a stopped session holds: they go only when the person goes on. None while a turn runs, as
/// they then follow it by themselves, and for a session listed already for an approval or a failure.
pub(super) fn kept_messages_text(status: Status, waiting: Option<&usize>) -> Option<SharedString> {
    match status {
        Status::Running | Status::NeedsYou | Status::Failed => None,
        _ => waiting_messages_text(waiting.copied().unwrap_or_default()),
    }
}

impl InboxHost for Workspace {
    fn inbox_state(&mut self) -> &mut InboxState {
        &mut self.inbox_state
    }

    fn show_inbox(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.set_inbox_filter(filter, cx);
    }

    fn retry_inbox(&mut self, cx: &mut Context<Self>) {
        self.inbox_state.error = None;
        self.reload_inbox();
        cx.notify();
    }

    fn more_inbox(&mut self, cx: &mut Context<Self>) {
        self.load_more_inbox(cx);
    }

    fn read_inbox(&mut self, cx: &mut Context<Self>) {
        self.read_all_inbox(cx);
    }

    fn mark_entry(&mut self, id: &str, remote: bool, mark: Mark, cx: &mut Context<Self>) {
        self.mark_inbox_entry(id, remote, mark, cx);
    }

    fn open_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.open_inbox_entry(entry, window, cx);
    }
}

#[cfg(test)]
mod kept_messages_tests {
    use super::{Status, kept_messages_text};

    #[test]
    fn only_a_stopped_session_with_kept_messages_is_listed() {
        assert!(kept_messages_text(Status::Idle, Some(&2)).is_some());
        assert!(kept_messages_text(Status::Idle, None).is_none());
        // A running turn takes them by itself, and the other two are listed already.
        for status in [Status::Running, Status::NeedsYou, Status::Failed] {
            assert!(kept_messages_text(status, Some(&2)).is_none());
        }
    }
}
