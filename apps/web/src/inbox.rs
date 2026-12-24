//! The Inbox in the browser: Desktop's own page (`nexus-desktop-inbox`) with Gateway's notifications for the person in
//! this organization. Its row in the sidebar counts the unread ones, and the page covers the chat at nexus.inc's own
//! address for it. A row opens nexus.inc's page about its subject, in this tab.
//!
//! Gateway pushes no notification to a browser that is open, so the app asks: for the count each minute, and for the
//! page each five seconds while the person reads it. It asks nothing while the tab is out of sight.

use std::time::Duration;

use futures::future::{Either, select};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::http::call;
use nexus_client_core::{Error, Method, notifications, url};
use nexus_desktop_inbox::rules::{self, Entry, Filter, Item, Mark, Page, PageRequest, Target};
use nexus_desktop_inbox::state::InboxState;
use nexus_desktop_inbox::view::{self, InboxHost, InboxPage};
use nexus_desktop_sidebar::rows::{count, place_row};
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use serde_json::Value;

use crate::app::{NexusWeb, Phase};
use crate::gateway::Caller;

/// The time between two reads of an open Inbox.
const OPEN: Duration = Duration::from_secs(5);
/// The count of a closed one is read each time this many of them have passed.
const CLOSED: u32 = 12;
/// A row's page opens after Gateway took its mark, or after this long.
const LONGEST_MARK: Duration = Duration::from_secs(1);
/// What Gateway's first unread page holds at most.
const FIRST_PAGE: usize = 50;

/// What the window holds for the Inbox.
pub struct Inbox {
    /// The way to Gateway. None: nobody signed in here, so there is no Inbox.
    caller: Option<Caller>,
    state: InboxState,
    /// Gateway has answered that it keeps an inbox for the person.
    kept: bool,
    pub(crate) open: bool,
    /// Marks on their way. A page that was read before them would undo them on screen.
    marking: usize,
    watch: Option<Task<()>>,
}

impl Default for Inbox {
    fn default() -> Inbox {
        Inbox {
            caller: None,
            state: InboxState::new(String::new()),
            kept: false,
            open: false,
            marking: 0,
            watch: None,
        }
    }
}

impl Inbox {
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn served_by(caller: Caller) -> Inbox {
        Inbox {
            caller: Some(caller),
            ..Inbox::default()
        }
    }

    /// The sign-in ended. The next one reads everything again.
    pub(crate) fn sign_out(&mut self) {
        *self = Inbox {
            caller: self.caller.take(),
            ..Inbox::default()
        };
    }

    /// Whether the sidebar has its row: once Gateway said that it keeps an inbox for the person. Where it keeps none,
    /// only an address opens the page, which says so.
    pub(crate) fn offered(&self) -> bool {
        self.caller.is_some() && (self.open || self.kept)
    }

    fn entries(&self, filter: Filter) -> Vec<Entry> {
        rules::entries(self.state.items.iter().map(rules::entry), filter)
    }

    /// The rows on screen, for the page's accessibility copy: what each is about, and its words.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn spoken(&self) -> Vec<(String, String)> {
        let entries = self.entries(self.state.filter).into_iter();
        entries.map(|entry| (entry.context, entry.title)).collect()
    }

    /// Desktop's Inbox row.
    pub(crate) fn row(&self, palette: Palette) -> Option<Stateful<Div>> {
        let unread = self.state.unread;
        self.offered().then(|| {
            let row = place_row("inbox", Lucide::Inbox, tr("Inbox"), self.open, palette);
            focusable(row.when(unread > 0, |row| row.child(count(unread, palette))), palette)
        })
    }
}

/// How many of `page`, the first unread one, are unread. A full page may have more after it.
fn unread(page: &Page) -> usize {
    let unread = page.items.iter().filter(|item| !item.read).count();
    if page.next_cursor.is_some() {
        unread.max(FIRST_PAGE)
    } else {
        unread
    }
}

fn item(answer: Result<Value, Error>) -> Result<Item, String> {
    let answer = answer.map_err(|error| error.to_string())?;
    Item::from_json(&answer).ok_or_else(|| "Gateway sent no item.".to_string())
}

/// A page of the Inbox. `None`: Gateway keeps none for the person.
fn page(answer: Result<Value, Error>) -> Result<Option<Page>, String> {
    match answer {
        Ok(page) => Ok(Some(Page::from_json(&page))),
        Err(Error::Core(error)) if matches!(error.status, 403 | 404) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

impl NexusWeb {
    /// Opens the Inbox and gives it the address.
    pub(crate) fn open_inbox(&mut self, cx: &mut Context<Self>) {
        let opens = !self.inbox.open;
        self.show_inbox_page(cx);
        if opens {
            self.set_address(true);
        }
    }

    /// Opens the Inbox with no change to the address.
    pub(crate) fn show_inbox_page(&mut self, cx: &mut Context<Self>) {
        self.leave_channels();
        self.leave_assistant();
        self.leave_settings();
        self.leave_elsewhere();
        self.list_open = false;
        self.inbox.open = true;
        self.inbox.state.note = None;
        self.refresh_inbox(cx);
        cx.notify();
    }

    /// Puts the chat back in the main column. False: it was there.
    pub(crate) fn leave_inbox(&mut self) -> bool {
        std::mem::take(&mut self.inbox.open)
    }

    /// Reads the Inbox now and then, from the sign-in on.
    pub(crate) fn watch_inbox(&mut self, cx: &mut Context<Self>) {
        if self.inbox.caller.is_none() || self.inbox.watch.is_some() {
            return;
        }
        self.inbox.watch = Some(cx.spawn(async move |this, cx| {
            for turn in 0_u32.. {
                let read = this.update(cx, |this, cx| {
                    if out_of_sight() || this.inbox.state.unavailable {
                        return;
                    }
                    if this.inbox.open {
                        this.read_inbox_page(None, cx);
                    }
                    if turn % CLOSED == 0 {
                        this.count_inbox(cx);
                    }
                });
                if read.is_err() {
                    return;
                }
                cx.background_executor().timer(OPEN).await;
            }
        }));
    }

    /// Reads what the person can see of the Inbox now.
    pub(crate) fn refresh_inbox(&mut self, cx: &mut Context<Self>) {
        if self.inbox.open {
            self.read_inbox_page(None, cx);
        }
        self.count_inbox(cx);
    }

    /// Reads the first page again, or the one after `cursor`. What is on screen stays until the answer.
    fn read_inbox_page(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        let Some(caller) = self.inbox.caller.clone().filter(|_| *self.phase() == Phase::Ready) else {
            return;
        };
        let request = self.inbox.state.begin(cursor);
        cx.spawn(async move |this, cx| {
            let path = notifications::page(request.cursor.as_deref(), request.unread);
            let page = page(call(&caller, Method::GET, &path, None).await);
            this.update(cx, |this, cx| this.inbox_page_read(&request, page, cx))
                .ok();
        })
        .detach();
    }

    fn inbox_page_read(&mut self, request: &PageRequest, page: Result<Option<Page>, String>, cx: &mut Context<Self>) {
        // The last mark reads the first page again.
        if self.inbox.marking > 0 && request.cursor.is_none() {
            return;
        }
        self.inbox.state.received(request, page);
        cx.notify();
    }

    fn count_inbox(&self, cx: &mut Context<Self>) {
        let Some(caller) = self.inbox.caller.clone().filter(|_| *self.phase() == Phase::Ready) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let first = page(call(&caller, Method::GET, notifications::UNREAD, None).await);
            this.update(cx, |this, cx| {
                match first {
                    _ if this.inbox.marking > 0 => return,
                    Ok(Some(page)) => {
                        this.inbox.kept = true;
                        this.inbox.state.unread = unread(&page);
                    }
                    Ok(None) => {
                        this.inbox.kept = false;
                        this.inbox.state.unavailable = true;
                        this.inbox.state.unread = 0;
                    }
                    // The next read may get through. The chat says it when the network is gone.
                    Err(error) => return log::warn!("inbox: {error}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Gateway answered marks of the person's.
    fn inbox_marked(&mut self, answers: Vec<Result<Item, String>>, cx: &mut Context<Self>) {
        self.inbox.marking = self.inbox.marking.saturating_sub(1);
        let state = &mut self.inbox.state;
        let mut failed = Vec::new();
        for answer in answers {
            match answer {
                Ok(item) => {
                    if let Some(held) = state.items.iter_mut().find(|held| held.id == item.id) {
                        *held = item;
                    }
                }
                Err(error) => failed.push(error),
            }
        }
        if let Some(error) = failed.first() {
            state.note = Some(match failed.len() {
                1 => format!("One item didn't save: {error}").into(),
                many => format!("{many} items didn't save: {error}").into(),
            });
        }
        self.refresh_inbox(cx);
        cx.notify();
    }

    /// Marks an item: at once on screen, then on Gateway. The task ends when Gateway answered.
    fn mark_inbox(&mut self, id: &str, mark: Mark, cx: &mut Context<Self>) -> Option<Task<()>> {
        let caller = self.inbox.caller.clone()?;
        let state = &mut self.inbox.state;
        let held = state.items.iter_mut().find(|item| item.id == id)?;
        if !std::mem::replace(&mut held.read, true) {
            state.unread = state.unread.saturating_sub(1);
        }
        if mark == Mark::Done {
            state.items.retain(|item| item.id != id);
        }
        state.note = None;
        self.inbox.marking += 1;
        cx.notify();
        let id = id.to_string();
        Some(cx.spawn(async move |this, cx| {
            let answer = item(notifications::send_mark(&caller, &id, mark.path()).await);
            this.update(cx, |this, cx| this.inbox_marked(vec![answer], cx)).ok();
        }))
    }

    /// The page of nexus.inc that `target` names.
    fn inbox_target(&self, target: &Target) -> Option<String> {
        let org = self.org()?;
        let path = match target {
            Target::Artifact(id) => format!("/app/{}/artifacts/{}", url::enc(org), url::enc(id)),
            other => other.web_address("", Some(org))?,
        };
        Some(self.links().page(&path))
    }

    pub(crate) fn render_inbox(&self, narrow: bool, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.inbox.state;
        let page = InboxPage {
            state,
            entries: self.inbox.entries(state.filter),
            any_unread: state.unread > 0 || state.items.iter().any(|item| !item.read),
            unavailable: "Nexus keeps no inbox for you in this organization.",
            now: web_time::SystemTime::now()
                .duration_since(web_time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs() as _),
            narrow,
        };
        let page = view::inbox(page, palette, cx);
        div().flex_1().min_w(px(0.)).h_full().child(page).into_any_element()
    }
}

/// Whether the person looks at another tab.
fn out_of_sight() -> bool {
    #[cfg(target_family = "wasm")]
    return crate::browser::hidden();
    #[cfg(not(target_family = "wasm"))]
    false
}

impl InboxHost for NexusWeb {
    fn inbox_state(&mut self) -> &mut InboxState {
        &mut self.inbox.state
    }

    fn show_inbox(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.inbox.state.filter == filter {
            return;
        }
        self.inbox.state.select_filter(filter);
        self.read_inbox_page(None, cx);
        cx.notify();
    }

    fn retry_inbox(&mut self, cx: &mut Context<Self>) {
        self.inbox.state.error = None;
        self.refresh_inbox(cx);
        cx.notify();
    }

    fn more_inbox(&mut self, cx: &mut Context<Self>) {
        let state = &self.inbox.state;
        if let Some(cursor) = state.next_cursor.clone().filter(|_| !state.loading_more) {
            self.read_inbox_page(Some(cursor), cx);
            cx.notify();
        }
    }

    fn read_inbox(&mut self, cx: &mut Context<Self>) {
        let Some(caller) = self.inbox.caller.clone() else {
            return;
        };
        let known = self.inbox.state.read_all();
        self.inbox.state.unread = 0;
        self.inbox.marking += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let marks = notifications::mark_all_read(&caller, known).await;
            let answers = marks.into_iter().map(item).collect();
            this.update(cx, |this, cx| this.inbox_marked(answers, cx)).ok();
        })
        .detach();
    }

    fn mark_entry(&mut self, id: &str, _: bool, mark: Mark, cx: &mut Context<Self>) {
        if let Some(marked) = self.mark_inbox(id, mark, cx) {
            marked.detach();
        }
    }

    fn open_entry(&mut self, entry: &Entry, _: &mut Window, cx: &mut Context<Self>) {
        let marked = (!entry.read)
            .then(|| self.mark_inbox(&entry.id, Mark::Read, cx))
            .flatten();
        let target = entry.target.as_ref().and_then(|target| self.inbox_target(target));
        let Some(target) = target else {
            if let Some(marked) = marked {
                marked.detach();
            }
            return;
        };
        // A page that goes away takes its requests with it, so the mark goes first.
        cx.spawn(async move |this, cx| {
            if let Some(marked) = marked {
                let late = cx.background_executor().timer(LONGEST_MARK);
                if let Either::Right((_, marked)) = select(marked, late).await {
                    marked.detach();
                }
            }
            this.update(cx, |this, cx| this.leave_for(target, cx)).ok();
        })
        .detach();
    }
}
