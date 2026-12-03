//! The Assistant in the window (brand v5 A21): its page kept while the person is elsewhere, and what its sidebar row
//! says. The page (`pages/agent.rs`) lives as long as the account: leaving it does not stop an answer, and coming back
//! (the row, Cmd+J, Back) shows the same thread. Another account, a sign-out or another Gateway drops it.
//!
//! The row's states (A21·c), by shape: an unread count of Nexus's replies the person has not seen, the mark breathing
//! while an answer streams, and a filled dot with "Needs you" while the latest reply waits for an approval. "Paused"
//! wins over both while the person paused the Assistant (A11·b): the row reads `GET /agent/pause` once the account is
//! known, and the Privacy view tells it at once when the person pauses or resumes.
//!
//! The count, the conversation and the tapbacks are kept per account in a small file beside `seen.json`, so a restart
//! shows the same count, opens the same thread and keeps its reactions. Nothing of the conversation's words is kept.
//! With the policy's `AllowLocalCache` off, nothing is written.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use super::settings_assistant::{AWAY_TITLE, Away};
use super::settings_registry::Dest;
use super::settings_results::{NARROW_WIDTH, settings_gutter};
use super::{SettingsSection, View, Workspace, glyph};
use crate::pages::agent::{AgentPage, Reactions, RowState};
use crate::pages::assistant_views::ErrandsPage;
use crate::pages::assistant_views::{self as views, Part};
use crate::pages::{PageId, ui};
use crate::palette::Palette;
use nexus_desktop_core::agent_conversations::Seen;

/// The page while it lives, and the account it belongs to.
struct Kept {
    scope: String,
    page: Entity<AgentPage>,
    _changed: Subscription,
}

/// What the workspace holds for the Assistant.
#[derive(Default)]
pub(super) struct Assistant {
    kept: Option<Kept>,
    /// What the sidebar row shows.
    pub(super) row: RowState,
    /// The account whose marks `row` and `marks` hold.
    scope: Option<String>,
    pub(super) marks: Marks,
    /// The errands as the agent API listed them last (A12), for the sidebar's rows and the chat's card
    /// (`assistant_errands.rs`).
    pub(super) errands: Vec<nexus_desktop_core::agent_errands::Errand>,
    /// The closed and archived errands of the same read: an errand card in the chat shows a failed one as failed.
    pub(super) errand_history: Vec<nexus_desktop_core::agent_errands::Errand>,
    /// The rows under the sidebar's Assistant row, computed when the list changed: the loose errands (A14).
    pub(super) errand_rows: Vec<nexus_desktop_core::agent_errands::Errand>,
    /// "2 in projects" under them, and the Projects group: each project with its errands (A14·a).
    pub(super) in_projects: Option<String>,
    pub(super) errand_projects: Vec<(String, Vec<nexus_desktop_core::agent_errands::Errand>)>,
    /// The errand open in Errands now: its row is the current one.
    pub(super) open_errand: Option<String>,
    /// The errand the title bar's crumb names while Errands shows it alone (A24·b), and the watch that keeps it.
    crumb: Option<String>,
    _crumb_watch: Option<Subscription>,
    /// The project whose page Errands shows now, and the one the next Errands view opens on.
    pub(super) open_project: Option<String>,
    pub(super) project_next: Option<String>,
    /// The New errand box's text for the Errands view that opens next (⇧⌘J).
    pub(super) new_errand: Option<String>,
    pub(super) _errands_read: Option<Task<()>>,
    /// The routines as the agent API listed them last, for the conversation list's rows (`assistant_conversations.rs`).
    /// Empty with routines off.
    pub(super) routines: Vec<nexus_desktop_core::agent_routines::Routine>,
    /// The routine open in Routines now: its row in the conversation list is the current one.
    pub(super) open_routine: Option<String>,
    pub(super) _routines_read: Option<Task<()>>,
    /// The read a minute after the soonest next run.
    pub(super) _routines_next: Option<Task<()>>,
    /// The person paused the Assistant (A11·b): the row says Paused.
    pub(super) paused: bool,
    _pause: Option<Task<()>>,
    /// The conversations list under the title over the thread (`assistant_conversations.rs`).
    pub(super) conversations: super::assistant_conversations::Conversations,
}

/// What is kept on disk for an account: the thread's conversation, the replies not seen yet, the tapbacks on each
/// conversation's bubbles (`pages/agent/reactions.rs`), which name a bubble by its place, never by its words, and when
/// each listed conversation was last seen here, by id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Marks {
    #[serde(default)]
    pub conversation: Option<String>,
    #[serde(default)]
    pub unread: u32,
    #[serde(default, skip_serializing_if = "Reactions::is_empty")]
    pub reactions: Reactions,
    #[serde(default, skip_serializing_if = "Seen::is_empty")]
    pub seen: Seen,
}

impl Marks {
    /// The page's marks, with the seen marks the workspace keeps.
    fn of(page: &AgentPage, seen: Seen) -> Marks {
        Marks {
            conversation: page.conversation().map(String::from),
            unread: page.row().unread,
            reactions: page.reactions().clone(),
            seen,
        }
    }
}

fn file(scope: &str) -> Option<PathBuf> {
    if cfg!(test) || !crate::managed::local_cache(crate::managed::policy()) {
        return None;
    }
    let digest: String = sha2::Sha256::digest(scope.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    crate::paths::seen_file().map(|file| file.with_file_name(format!("assistant-{digest}.json")))
}

fn load(scope: &str) -> Marks {
    file(scope)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(scope: &str, marks: &Marks) {
    let Some(file) = file(scope) else { return };
    let Ok(text) = serde_json::to_string(marks) else { return };
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, text));
    if let Err(error) = written {
        eprintln!("nexus-desktop-gpui: the Assistant's marks could not be saved: {error}");
    }
}

impl Workspace {
    /// The account the Assistant belongs to: this Gateway, the organization and the person.
    pub(super) fn assistant_scope(&self) -> Option<String> {
        self.assistant_scope_of(&self.org_scope.account.as_ref()?.org)
    }

    /// The scope of the same person's Assistant at another organization (`org` is its `Account::org`).
    fn assistant_scope_of(&self, org: &str) -> Option<String> {
        let account = self.org_scope.account.as_ref()?;
        let person = account
            .person_id
            .as_deref()
            .or(account.user_id.as_deref())
            .unwrap_or(&account.email);
        Some(format!("{}|{}|{}", self.gateway.url(), org, person))
    }

    /// The count of replies not seen that another account's chat kept, for the switcher.
    pub(super) fn unread_of(&self, org: &str) -> u32 {
        self.assistant_scope_of(org).map_or(0, |scope| load(&scope).unread)
    }

    /// The account is known or changed: the row reads that account's marks, and another account's page goes.
    pub(super) fn assistant_account(&mut self, cx: &mut Context<Self>) {
        let scope = self.assistant_scope();
        if self.assistant.scope == scope {
            return;
        }
        self.assistant = Assistant::default();
        if let Some(scope) = scope {
            self.assistant.marks = load(&scope);
            self.accounts.off = false;
            self.assistant.row = RowState {
                unread: self.assistant.marks.unread,
                ..RowState::default()
            };
            self.assistant.scope = Some(scope);
            self.refresh_routines(cx);
            self.refresh_errands(cx);
            self.read_conversations(None, cx);
            self.read_pause(cx);
        }
        cx.notify();
    }

    /// Read whether the person paused the Assistant, for the row. An agent API without the pause (404) leaves it off.
    fn read_pause(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if !self.assistant_available() {
            return;
        }
        let base = nexus_desktop_core::agent::base_url(
            crate::desktop_settings::load().agents_api_url.as_deref(),
            &crate::gateway::app_gateway_url(),
        );
        let call = crate::agent::Call::Privacy(nexus_desktop_core::agent_privacy::Request::Pause);
        let crate::agent::Stream { mut chunks, _stop } = account_gateway.agent(base, call);
        let scope = self.assistant.scope.clone();
        self.assistant._pause = Some(cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            let _stop = _stop;
            let mut gather = crate::pages::assistant_views::Gather::default();
            let mut reply = None;
            while let Some(chunk) = chunks.next().await {
                if let Some(done) = gather.push(chunk) {
                    reply = Some(done);
                    break;
                }
            }
            let paused = reply
                .filter(crate::pages::assistant_views::Reply::ok)
                .and_then(|reply| reply.body)
                .and_then(|body| nexus_desktop_core::agent_privacy::pause_view_of(&body))
                .map(|view| view.paused);
            this.update(cx, |workspace, cx| {
                if workspace.assistant.scope == scope
                    && let Some(paused) = paused
                {
                    workspace.assistant_paused(paused, cx);
                }
            })
            .ok();
        }));
    }

    /// The Assistant thread's conversation: the page's while it lives, else the one kept for the account.
    pub fn assistant_conversation(&self, cx: &App) -> Option<String> {
        match &self.assistant.kept {
            Some(kept) => kept.page.read(cx).conversation().map(String::from),
            None => self.assistant.marks.conversation.clone(),
        }
    }

    /// The Mac chat bar's Open in Nexus (A24·h): the thread opens on `conversation`, read again so the bar's question and
    /// answer are in it, and scrolled to the answer.
    pub fn open_chat_bar_answer(&mut self, conversation: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_agent(Some(conversation.clone()), window, cx);
        if let Some(kept) = &self.assistant.kept {
            kept.page
                .update(cx, |page, cx| page.read_again(&conversation, window, cx));
        }
    }

    /// The chat while it lives.
    pub(super) fn assistant_kept_page(&self) -> Option<Entity<AgentPage>> {
        self.assistant.kept.as_ref().map(|kept| kept.page.clone())
    }

    /// The person paused or resumed the Assistant: the row follows.
    pub(super) fn assistant_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.assistant.paused != paused {
            self.assistant.paused = paused;
            self.note_account_state();
            cx.notify();
        }
    }

    /// Signed out, or on another Gateway: nothing of the Assistant stays.
    pub(super) fn forget_assistant(&mut self) {
        self.assistant = Assistant::default();
    }

    /// The page to show, kept or built now. A notification's click on another conversation builds it anew.
    pub(super) fn assistant_page(
        &mut self,
        conversation: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<AgentPage>> {
        let scope = self.assistant_scope()?;
        if self.assistant.scope.as_deref() != Some(scope.as_str()) {
            self.assistant_account(cx);
        }
        if let Some(kept) = &self.assistant.kept
            && kept.scope == scope
            && (conversation.is_none() || conversation.as_deref() == kept.page.read(cx).conversation())
        {
            return Some(kept.page.clone());
        }
        let ctx = self.page_ctx(cx)?;
        let label: SharedString = match &self.org_scope.account {
            Some(account) if account.personal => "Personal".into(),
            Some(account) => account.org_name.clone().into(),
            None => "Personal".into(),
        };
        // The thread kept for this account opens again, unless a notification names another one.
        let conversation = conversation.or_else(|| self.assistant.marks.conversation.clone());
        let person = crate::pages::agent::Person {
            first_name: self
                .org_scope
                .account
                .as_ref()
                .and_then(|account| nexus_desktop_core::agent_cards::first_name_of(&account.name)),
            personal: self.org_scope.account.as_ref().is_none_or(|account| account.personal),
        };
        let reactions = self.assistant.marks.reactions.clone();
        let page = crate::pages::agent::build(ctx, conversation, label, person, reactions, window, cx);
        self.give_errands(&page, cx);
        let changed = cx.observe(&page, |this, page, cx| this.assistant_changed(&page, cx));
        self.assistant.kept = Some(Kept {
            scope,
            page: page.clone(),
            _changed: changed,
        });
        self.assistant_changed(&page, cx);
        Some(page)
    }

    /// The page changed: the row follows it, and the marks are kept when they changed.
    fn assistant_changed(&mut self, page: &Entity<AgentPage>, cx: &mut Context<Self>) {
        let (row, marks) = {
            let page = page.read(cx);
            (page.row(), Marks::of(page, self.assistant.marks.seen.clone()))
        };
        self.keep_marks(marks);
        if row != self.assistant.row {
            // An answer ended: it may have opened or changed an errand ("On it. New errand: …").
            if self.assistant.row.thinking && !row.thinking {
                self.refresh_routines(cx);
                self.refresh_errands(cx);
            }
            self.assistant.row = row;
            self.note_account_state();
            cx.notify();
        }
    }

    /// Keep `marks` for the account, on disk too, when they changed.
    fn keep_marks(&mut self, marks: Marks) {
        if marks != self.assistant.marks {
            if let Some(scope) = &self.assistant.scope {
                save(scope, &marks);
            }
            self.assistant.marks = marks;
        }
    }

    /// Change the marks of what was seen in the conversations list, and keep them.
    pub(super) fn keep_seen(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Seen)) {
        let mut marks = self.assistant.marks.clone();
        change(&mut marks.seen);
        self.keep_marks(marks);
        cx.notify();
    }

    /// Tell the kept page whether the person looks at it, at each frame of the window: looking reads its replies.
    pub(super) fn sync_assistant(&mut self, cx: &mut Context<Self>) {
        let viewing = matches!(self.view, View::Page(PageId::Agent));
        if let Some(kept) = &self.assistant.kept {
            kept.page.update(cx, |page, cx| page.set_viewing(viewing, cx));
        }
    }

    /// The palette's Delegate (A21·e), or Cmd+J over typed text: the Assistant opens and sends `text`.
    pub(super) fn hand_off(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_agent(None, window, cx);
        if !matches!(self.view, View::Page(PageId::Agent)) {
            return;
        }
        if let Some(kept) = &self.assistant.kept {
            kept.page.update(cx, |page, cx| page.hand_off(&text, window, cx));
        }
    }

    /// Whether the Assistant can open here: an agent API, signed in, and the main window, not the panel.
    pub(super) fn assistant_available(&self) -> bool {
        !self.panel && self.agent && self.account_gateway().is_some()
    }

    /// One of the Assistant's views beside its chat (`pages/assistant_views.rs`), on `errand` for Errands. Each opens
    /// fresh, so it reads the agent API again. Without an agent API it is not there, as the chat.
    pub(super) fn open_assistant_view(
        &mut self,
        id: PageId,
        errand: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ctx = match self.page_ctx(cx) {
            Some(ctx) if self.agent => ctx,
            _ => {
                self.start_new_session(window, cx);
                return;
            }
        };
        let mut moves = self.assistant_moves(cx);
        if id == PageId::AgentErrands {
            moves.new_errand = self.assistant.new_errand.take();
            moves.project = self.assistant.project_next.take();
        }
        // Routines opens on a routine, not an errand.
        if id == PageId::AgentRoutines {
            self.assistant.open_routine = errand.clone();
            self.assistant.open_errand = None;
        } else {
            self.assistant.open_errand = errand.clone();
        }
        self.assistant.open_project = moves.project.clone();
        let view = crate::pages::assistant_views::build_on(id, ctx, moves, errand, window, cx);
        // The title bar names an errand opened alone once it is read (A24·b): it redraws when that name changes only.
        self.assistant.crumb = None;
        self.assistant._crumb_watch = view.clone().downcast::<ErrandsPage>().ok().map(|page| {
            cx.observe(&page, |this, page, cx| {
                let crumb = page.read(cx).crumb();
                if this.assistant.crumb != crumb {
                    this.assistant.crumb = crumb;
                    cx.notify();
                }
            })
        });
        self.show_page(id, view, cx);
    }

    /// What a view of the Assistant may do in this window: hand a line to the chat, open another view, tell the
    /// sidebar about errands and the pause. Errands' New errand text and project are the caller's.
    pub(super) fn assistant_moves(&self, cx: &mut Context<Self>) -> crate::pages::assistant_views::Moves {
        let this = cx.entity().downgrade();
        crate::pages::assistant_views::Moves {
            personal: self.org_scope.account.as_ref().is_none_or(|account| account.personal),
            person: self
                .org_scope
                .account
                .as_ref()
                .map(|account| account.name.trim().to_string())
                .filter(|name| !name.is_empty()),
            hand_off: Some(std::rc::Rc::new({
                let this = this.clone();
                move |line, window, cx| {
                    this.update(cx, |workspace, cx| workspace.hand_off(line, window, cx))
                        .ok();
                }
            })),
            open: Some(std::rc::Rc::new({
                let this = this.clone();
                move |id, errand, window, cx| {
                    this.update(cx, |workspace, cx| workspace.open_assistant(id, errand, window, cx))
                        .ok();
                }
            })),
            errands: Some(std::rc::Rc::new({
                let this = this.clone();
                move |noted, window, cx| {
                    this.update(cx, |workspace, cx| workspace.errands_noted(noted, window, cx))
                        .ok();
                }
            })),
            routines: Some(std::rc::Rc::new({
                let this = this.clone();
                move |noted, _, cx| {
                    this.update(cx, |workspace, cx| workspace.routines_noted(noted, cx))
                        .ok();
                }
            })),
            open_draft: Some(std::rc::Rc::new({
                let this = this.clone();
                move |url, window, cx| {
                    this.update(cx, |workspace, cx| workspace.open_prompt_link(&url, window, cx))
                        .ok();
                }
            })),
            paused: Some(std::rc::Rc::new(move |paused, _, cx| {
                this.update(cx, |workspace, cx| workspace.assistant_paused(paused, cx))
                    .ok();
            })),
            new_errand: None,
            project: None,
            organization: self.org_scope.account.as_ref().map(|account| {
                if account.personal {
                    "Personal".to_string()
                } else {
                    account.org_name.clone()
                }
            }),
        }
    }

    /// The strip's pick, or a view's link: the chat, or another view.
    pub(super) fn open_assistant(
        &mut self,
        id: PageId,
        errand: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.navigation_allowed() {
            return;
        }
        if id == PageId::Agent {
            self.open_agent(None, window, cx);
        } else if id.is_assistant_view() {
            self.open_assistant_view(id, errand, window, cx);
        }
    }

    /// Whether the main area draws the strip over `id`: over the Assistant's views, while the Assistant is here. A24
    /// draws no strip over the thread (c), whose header, ⌘I, ⌘K and ⋯ reach the views, nor over an errand opened alone
    /// (b), as the web has it.
    pub(super) fn assistant_strip(&self, id: PageId, cx: &App) -> bool {
        id.is_assistant_view() && self.assistant_available() && !self.assistant_alone(cx)
    }

    /// The Errands view on screen, if it is.
    pub(super) fn assistant_errands_page(&self) -> Option<Entity<ErrandsPage>> {
        if !matches!(self.view, View::Page(PageId::AgentErrands)) {
            return None;
        }
        let (_, view) = self.native_page.as_ref()?;
        view.clone().downcast::<ErrandsPage>().ok()
    }

    /// The errand shown alone in the main column (A24·b), by its name, for the title bar's crumb.
    pub(super) fn assistant_crumb(&self) -> Option<&str> {
        self.assistant_errands_page()?;
        self.assistant.crumb.as_deref()
    }

    /// A view under the strip that moves between the views.
    pub(super) fn render_assistant(
        &self,
        id: PageId,
        view: AnyView,
        palette: crate::palette::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let pick = std::rc::Rc::new(move |id: PageId, window: &mut Window, cx: &mut App| {
            this.update(cx, |workspace, cx| workspace.open_assistant(id, None, window, cx))
                .ok();
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(crate::pages::assistant_views::strip(id, pick, palette))
            .child(div().flex_1().min_h(px(0.)).child(view))
            .into_any_element()
    }
}

/// Settings › Assistant, inside the settings shell: the Assistant's page (`pages/assistant_views/overview.rs`), and each
/// of its views under "Assistant › <view>". The views are the same entities the Assistant draws beside its chat
/// (`assistant_views::build_part`); a link in one that opens another of them stays in Settings. Without the Assistant
/// here, the page says why (`settings_assistant.rs`).
impl Workspace {
    pub(super) fn assistant_away(&self) -> Option<Away> {
        Away::of(
            self.is_local(),
            self.panel,
            self.account_gateway().is_some(),
            self.agent,
        )
    }

    /// The view of an Assistant section of Settings: its page, or one of its views. None without the Assistant here.
    pub(super) fn build_assistant_section(
        &self,
        section: SettingsSection,
        ctx: Option<crate::pages::Ctx>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyView> {
        if self.assistant_away().is_some() {
            return None;
        }
        let ctx = ctx?;
        let this = cx.entity().downgrade();
        let mut moves = self.assistant_moves(cx);
        moves.open = Some(Rc::new({
            let this = this.clone();
            move |id, errand, window, cx| {
                this.update(cx, |workspace, cx| {
                    workspace.open_assistant_from_settings(id, errand, window, cx)
                })
                .ok();
            }
        }));
        match section {
            SettingsSection::Assistant => {
                let open_part: views::OpenPart = Rc::new({
                    let this = this.clone();
                    move |part, window, cx| {
                        this.update(cx, |workspace, cx| {
                            workspace.open_settings(SettingsSection::AssistantView(part), window, cx)
                        })
                        .ok();
                    }
                });
                let open_chat: views::OpenChat = Rc::new(move |window, cx| {
                    this.update(cx, |workspace, cx| {
                        workspace.open_assistant(PageId::Agent, None, window, cx)
                    })
                    .ok();
                });
                Some(views::build_overview(ctx, moves, open_part, open_chat, window, cx).into())
            }
            SettingsSection::AssistantView(part) => Some(views::build_part(part, ctx, moves, window, cx)),
            _ => None,
        }
    }

    /// A view's link from inside Settings: another view that Settings lists stays here; an errand, Discover or the
    /// chat opens beside the Assistant.
    pub(super) fn open_assistant_from_settings(
        &mut self,
        id: PageId,
        errand: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (Part::of_page(id), &errand) {
            (Some(part), None) => self.open_settings(SettingsSection::AssistantView(part), window, cx),
            _ => self.open_assistant(id, errand, window, cx),
        }
    }

    /// Esc on an Assistant section: an open dialog closes, and while the keys are inside a view (its sheet, a field),
    /// Esc is the view's. True when Settings must not take it.
    pub(super) fn assistant_settings_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let View::Settings(section @ (SettingsSection::Assistant | SettingsSection::AssistantView(_))) = self.view
        else {
            return false;
        };
        let Some(view) = self
            .settings
            .shell
            .views
            .iter()
            .find(|(each, _)| *each == section)
            .and_then(|(_, view)| view.clone())
        else {
            return false;
        };
        let privacy = match view.clone().downcast::<views::OverviewPage>() {
            Ok(page) => Some(page.read(cx).privacy()),
            Err(_) => view.downcast::<views::PrivacyPage>().ok(),
        };
        if privacy.is_some_and(|page| page.update(cx, |page, cx| page.dismiss(cx))) {
            cx.stop_propagation();
            return true;
        }
        let focus = &self.settings.shell.assistant_focus;
        focus.contains_focused(window, cx) && !focus.is_focused(window)
    }

    /// An Assistant view inside Settings: "← Assistant › <view>", then the view in the rest of the pane.
    pub(super) fn render_assistant_part(
        &self,
        part: Part,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let narrow = window.viewport_size().width / px(1.) < NARROW_WIDTH;
        let gutter = settings_gutter(narrow);
        let view = self
            .settings
            .shell
            .views
            .iter()
            .find(|(each, _)| *each == SettingsSection::AssistantView(part))
            .and_then(|(_, view)| view.clone());
        let back = h_flex()
            .id("settings-assistant-back")
            .h(px(28.))
            .gap(px(4.))
            .px(px(8.))
            .ml(px(-8.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .text_size(px(13.))
            .text_color(palette.muted)
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover).text_color(palette.strong))
            .child(glyph(Lucide::ArrowLeft, palette.icon))
            .child(Dest::Assistant.title())
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(SettingsSection::Assistant, window, cx)));
        let crumb = h_flex()
            .flex_none()
            .w_full()
            .px(gutter)
            .gap(px(4.))
            .child(back)
            .child(glyph(Lucide::ChevronRight, palette.faint))
            .child(div().text_size(px(13.)).text_color(palette.strong).child(part.title()));
        // Proactivity is a panel, not a page with its own frame: it scrolls here, in the form's column.
        let body = match view {
            Some(view) if part == Part::Proactivity => div()
                .id("settings-assistant-proactivity")
                .size_full()
                .overflow_y_scroll()
                .px(gutter)
                .pb(px(64.))
                .child(
                    div()
                        .w_full()
                        .max_w(px(SettingsSection::AssistantView(part).content_width()))
                        .child(view),
                )
                .into_any_element(),
            Some(view) => div().size_full().child(view).into_any_element(),
            None => div().px(gutter).child(ui::skeleton(3, palette)).into_any_element(),
        };
        v_flex()
            .id("settings-assistant-part")
            .size_full()
            .track_focus(&self.settings.shell.assistant_focus)
            .child(crumb)
            .child(div().flex_1().min_h(px(0.)).child(body))
            .into_any_element()
    }

    /// Settings › Assistant's page: the Assistant's own while it is here, else why it is not and where it is.
    pub(super) fn render_assistant_settings(
        &self,
        view: Option<&AnyView>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(away) = self.assistant_away() else {
            return match view {
                Some(view) => div()
                    .track_focus(&self.settings.shell.assistant_focus)
                    .child(view.clone())
                    .into_any_element(),
                // The account is still arriving.
                None => ui::skeleton(3, palette).into_any_element(),
            };
        };
        let sign_in = (away == Away::Local).then(|| {
            ui::primary_button("settings-assistant-sign-in", "Sign in", palette)
                .on_click(cx.listener(|this, _, window, cx| this.sign_in_from_local(window, cx)))
        });
        // The browser opens Nexus UI only for a signed-in account.
        let browser = self.account_gateway().is_some().then(|| {
            ui::button("settings-assistant-browser", "Open in the browser ↗", palette)
                .on_click(cx.listener(|this, _, _, cx| this.open_in_browser(&Dest::Assistant.web_path(), cx)))
        });
        v_flex()
            .id("settings-assistant-away")
            .w_full()
            .child(ui::lead(views::OVERVIEW_LEDE, palette))
            .child(
                ui::settings_notice(AWAY_TITLE, away.reason(), palette)
                    .when(sign_in.is_some() || browser.is_some(), |notice| {
                        notice.child(h_flex().pt(px(6.)).gap(px(8.)).children(sign_in).children(browser))
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "assistant_errands_tests.rs"]
mod errands_tests;

#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "assistant_views_tests.rs"]
mod views_tests;

#[cfg(test)]
#[path = "settings_assistant_tests.rs"]
mod settings_tests;

#[cfg(test)]
#[path = "assistant_proactivity_tests.rs"]
mod proactivity_tests;

#[cfg(test)]
#[path = "assistant_thread_tests.rs"]
mod thread_tests;

#[cfg(test)]
#[path = "assistant_routines_tests.rs"]
mod routines_tests;
