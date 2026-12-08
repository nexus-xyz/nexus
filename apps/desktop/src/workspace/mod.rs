//! The main window: the sessions on the left, the open chat on the right, the composer under it. Signed out, the
//! window shows the device sign-in instead.
//!
//! The parts draw in their own files: [`sidebar`], [`transcript`] (the messages), [`composer`] (the prompt box
//! and its model menu) and [`code_view`] (a Code session). This file holds the state they share and what changes it.

mod account_chip;
mod account_states;
mod agent_setup;
mod agents_tool;
mod answer_footer;
mod answer_links;
mod api_keys_view;
mod approval_keys;
mod archive;
mod artifact_picker;
mod assistant;
mod assistant_conversations;
mod assistant_errands;
mod assistant_title;
mod backdrop;
mod backdrop_live;
mod blocked_models;
mod chat_attachments;
mod chat_choices;
mod chat_column;
mod chat_menu;
mod chat_queue;
mod chat_rewind;
mod chat_rows;
mod chat_sessions;
mod chat_share;
mod chat_skills;
mod cite_selection;
mod claude_trust;
mod clone_form;
mod clones;
mod cloud_default;
#[cfg(test)]
#[path = "cloud_default_view_tests.rs"]
mod cloud_default_view_tests;
mod cloud_view;
pub(crate) mod code_block;
mod code_dock;
mod code_find;
mod code_folds;
mod code_jump;
mod code_list;
mod code_media;
mod code_nav;
mod code_pages;
mod code_recovery;
mod code_scrollback;
pub(crate) mod compaction;
mod controlled_from;
mod diff_fold;
mod gateway_chat;
mod gateway_groups;
mod gateway_rows;
mod ide;
mod kept_chats;
pub(crate) mod key_bindings;
mod launch_motion;
mod live_chat;
#[cfg(test)]
mod local_mode_tests;
mod missing_dialog;
mod missing_view;
mod new_project;
mod new_project_clone;
#[cfg(test)]
mod new_project_clone_tests;
mod new_project_clone_view;
mod new_project_people;
mod new_project_people_view;
#[cfg(test)]
mod new_project_tests;
mod new_project_view;
mod permission_queue;
mod plan_probe;
#[cfg(test)]
mod plan_probe_tests;
pub(crate) mod project_commands;
mod project_dialog;
mod project_drag;
pub(crate) mod project_groups;
mod project_import_run;
#[cfg(test)]
mod project_import_tests;
mod project_import_view;
mod project_page;
#[cfg(test)]
mod project_page_tests;
mod project_ui;
mod projects_mode;
mod rename_form;
mod render_sync;
mod setup_fix;
mod share_ui;
mod warm_chat;
/// Build the new session's background before the first window (`backdrop.rs`).
pub(crate) use backdrop::prewarm as prewarm_backdrop;
/// The permission modes with their names, for Settings › Projects' defaults.
pub(crate) use code_dock::MODES as PERMISSION_MODES;
pub(crate) use code_dock::MenuTrigger;
pub(crate) use code_dock::menu_item_hover;
mod auto_preview;
mod auto_route_preview;
pub(crate) mod browser_detach;
mod code_session;
#[cfg(test)]
mod code_start_tests;
mod code_title;
mod code_view;
pub(crate) mod commands_detach;
mod composer;
mod composer_indent;
#[cfg(test)]
mod composer_switch_tests;
#[cfg(test)]
mod composer_view_tests;
mod crash_prompt;
mod crew_line;
mod cross_project;
mod diff_comments;
mod drafts;
pub(crate) mod files_detach;
#[cfg(test)]
mod frame_cost_tests;
#[cfg(test)]
mod model_picker_cost_tests;
mod send_now;
/// Write every window's composer drafts now (`drafts.rs`): the app is quitting.
pub(crate) use drafts::flush as flush_composer_drafts;
mod agent_switch;
mod base_pick;
mod code_picker;
pub(crate) use code_picker::takes_auto;
mod attached_files;
mod docs_view;
mod feedback_dialog;
mod file_card;
mod file_chips;
mod file_open;
mod file_peek;
mod file_picker;
pub(crate) mod find_bar;
pub(crate) mod find_query;
mod find_reveal;
mod floating_dock;
mod folder_motion;
mod fork_points;
#[cfg(test)]
mod fork_tests;
pub(crate) mod gateway_access;
pub(crate) mod glass;
mod harness;
mod image_viewer;
mod inbox_marks;
mod inbox_view;
mod interrupt_bars;
mod issues_connect;
mod issues_view;
mod language_picker;
mod last_place;
mod library_view;
mod limit_line;
mod link_menu;
mod logo;
mod machine_retry;
mod machine_source;
mod measure_send;
mod menu_side;
mod message_actions;
mod message_editor;
pub(crate) mod message_text;
mod message_versions;
mod mic;
mod mic_actions;
mod mic_view;
mod minimap;
mod missing_agents;
mod model_menu;
mod models_providers;
mod models_view;
mod move_worktree;
mod navigation;
mod new_code;
pub(crate) mod nexus_sign_in;
mod no_key;
#[cfg(test)]
mod notify_allow_tests;
mod sent_files;
mod session_picker;
pub(crate) use new_code::{local_plan_agent, mode_for_agent};
mod artifact_chip_menu;
mod artifact_list;
mod artifact_media;
mod artifact_slots;
#[cfg(test)]
mod artifact_slots_tests;
mod artifact_switcher;
mod notice_host;
mod open_chat;
mod opencode_rows;
mod org_menu;
mod org_scope;
#[cfg(test)]
mod org_scope_tests;
mod outside_prompt;
mod overlay;
mod page_canvas;
mod page_card;
mod page_card_menu;
mod page_comment_anchors;
mod page_comment_card;
mod page_comment_composer;
mod page_comment_rules;
mod page_comments;
mod page_header;
mod page_loading;
mod page_panel;
mod palette_view;
mod pane;
mod pane_motion;
mod panel_view;
mod pay_bar;
mod picker_navigation;
mod place_links;
mod plans_off;
mod project_delete;
mod project_files;
mod project_list;
mod project_match;
mod project_memory_menu;
mod project_menu;
mod project_menu_github;
mod project_trust_menu;
mod prompt_history;
mod pull_card;
mod pull_stack;
mod pull_view;
mod read_only;
mod repo_groups;
mod review_pick;
mod row_exit;
mod runs;
mod search;
mod secret_card;
mod seen;
mod send_back;
mod server_folder;
mod session_export;
pub(crate) mod session_keys;
mod session_menu;
#[cfg(test)]
mod shell_tests;
pub(crate) use session_menu::pull_color;
#[cfg(test)]
mod browser_origin_tests;
mod first_connection;
mod handoff_card;
#[cfg(test)]
pub(crate) use first_connection::tests as first_connection_tests;
#[cfg(test)]
mod live_fields_tests;
mod local_mode;
mod offline_strip;
mod onboarding;
mod queue_drag;
mod queue_hold;
const REQUIRES_SIGN_IN: &str = "Requires sign-in";
mod restart_prompt;
mod revoked_notice;
mod section_pick;
mod session_drag;
mod session_drag_edge;
mod session_drag_machine;
mod session_drop;
mod session_drop_undo;
mod session_message;
mod session_order;
mod session_peek;
mod session_peek_background;
mod session_peek_pull;
mod session_peek_wake;
mod session_sections;
mod session_share;
mod session_snooze_drops;
mod session_start;
mod session_tree;
mod session_voice;
mod sessions_list;
mod settings_access;
mod settings_assistant;
mod settings_registry;
mod settings_results;
mod settings_search;
mod settings_shell;
mod settings_view;
mod setup_row;
mod shell;
mod shortcuts_page;
mod side_chat;
mod side_chat_status;
mod side_pane;
mod sidebar;
mod sidebar_awake;
mod sidebar_budget;
mod sidebar_edge_cue;
mod sidebar_filter;
mod sidebar_groups;
mod sidebar_history;
mod sidebar_hold;
mod sidebar_machines;
mod sidebar_marks;
mod sidebar_more;
mod sidebar_resize;
mod sidebar_sections;
mod sidebar_select;
mod sign_in;
mod sign_in_parts;
mod sign_in_view;
mod slash;
mod stacked_replies;
mod start_blockers;
mod start_hints;
mod start_readiness;
mod started_from;
mod startup;
mod stash;
mod team_following;
mod team_presence;
mod team_sessions;
mod text_paste;
mod title_bar;
mod title_fade;
mod tool_body;
mod transcript;
mod update_restart;
mod update_toast;
mod uploads;
mod write_it;
pub(crate) use write_it::write_button;
mod usage;
mod usage_meter;
mod usage_prompt;
mod usage_warning;
mod watched_row;
mod web_sources;
mod working_times;

use crate::workspace::overlay::{Overlay, OverlaySlot};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc::UnboundedReceiver;
use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Theme, ThemeMode, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::backend::Backend;
use crate::code::{CodeProject, CodeStore};
use crate::code_run::{CodeEvent, CodeRunner};
use crate::gateway::Event;
use crate::model::{Message, ModelChoice, SessionSummary};
use crate::owner::Owner;
use crate::palette::{Palette, ThemeChoice};
/// The permission modes with their names, for the schedules form in Settings.
pub(crate) use code_dock::MODES;
/// A mode's name as the composer's picker says it, for the transcript's mode marker (`code::mode_marker`).
pub(crate) use code_dock::mode_words;
pub(crate) use code_dock::{menu_box, menu_label, menu_row};
use code_view::CodeView;
use mic::MicState;
use settings_view::SettingsSection;
use transcript::Entry;
/// The chat's Markdown style, for the Assistant's answers (`pages/agent.rs`).
pub(crate) use transcript::prose;

actions!(workspace, [NewChat, ToggleSidebar, FindChat, FindInChat]);
// The next and the previous match, find reopened with its last query when closed (F3, Shift+F3, Mod+G, Mod+Shift+G).
actions!(workspace, [FindNext, FindPrevious]);
// Back and forward in the window's history, as the title bar's arrows (`BACK_HINT`, `FORWARD_HINT`). Over the session
// browser, the page's history. Named actions, so a changed shortcut can bind them.
actions!(workspace, [GoBack, GoForward]);
// Settings › Preferences from anywhere in the window: Ctrl+, (⌘, on macOS).
actions!(workspace, [OpenSettings]);
// The Assistant from anywhere in the window (Cmd+J, or Ctrl+J), as its sidebar row's hint shows.
actions!(workspace, [OpenAssistant, AskAboutNexus]);
// A new errand from anywhere in the window (Cmd+Shift+J, or Ctrl+Shift+J): Errands with its New errand box.
actions!(workspace, [NewErrand]);
/// ⌃⌘O: the account switcher.
actions!(workspace, [SwitchAccount]);
pub use page_panel::TogglePageCommentMode;
pub(crate) use side_pane::ide_selection::AddSelectionToChat;
pub use side_pane::{
    MaximizeTerminal, NewTerminal, ResetLayout, SideTool1, SideTool2, SideTool3, SideTool4, SideTool5, SideTool6,
    SideTool7, ToggleChatBrowser, ToggleMaximizeWorkbench, ToggleSidePane, ToggleTerminal,
};
pub use stash::StashPrompt;

/// How often the Code sessions are read again from the Nexus app's store.
const CODE_POLL: Duration = Duration::from_secs(2);
/// With the store watched: the timer that only catches a missed event, and how long a burst of writes settles.
const CODE_NET: Duration = Duration::from_secs(30);
const CODE_SETTLE: Duration = Duration::from_millis(150);
/// How often the unread count is read again, and the Inbox's list while it is open.
const INBOX_COUNT_POLL: Duration = Duration::from_secs(60);
const INBOX_LIST_POLL: Duration = Duration::from_secs(8);
/// The interface font, bundled with the app (main.rs).
const FONT: &str = "DM Sans";
const PLACEHOLDER: &str = "Build anything, / for skills, @ for context";
const FIND_HINT: &str = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" };
const BACK_HINT: &str = if cfg!(target_os = "macos") { "⌘[" } else { "Alt ←" };
const FORWARD_HINT: &str = if cfg!(target_os = "macos") { "⌘]" } else { "Alt →" };
/// How long the copy button shows its check.
const COPIED_FOR: Duration = Duration::from_millis(1400);

/// Where a step back (`-1`) or forward (`1`) from `at` lands in a history of `len` places: none past either end.
fn history_step(at: usize, len: usize, step: isize) -> Option<usize> {
    at.checked_add_signed(step).filter(|at| *at < len)
}

/// A place in the back and forward history.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    /// A Gateway chat, or a new one (`None`).
    Chat(Option<SessionSummary>),
    Code(String),
    /// The form for a new Code session.
    NewCode,
    /// The Artifacts library.
    Library,
    Inbox,
    /// A docs page, by its path under `/docs`.
    Docs(String),
    /// The person's Linear issues.
    Issues,
    Settings(SettingsSection),
    SettingsField(SettingsSection, &'static str),
    Models,
    /// A page drawn by `pages/`: a place of its own (Overview, Usage).
    Page(crate::pages::PageId),
    /// A Code session's pull request page, by the session's id.
    Pull(String),
}

/// Resources retained from the primary window; no Workspace or window-bound entities.
pub(crate) struct RetainedPrimary {
    pub(crate) identity: crate::windows::retention::Identity,
    navigation: navigation::Retained,
    new_code: Option<RetainedNewCode>,
    terminals: side_pane::RetainedPrivateTerminals,
    execution: Option<gateway_chat::Retained>,
}

impl RetainedPrimary {
    pub(crate) fn browser_copy(&self, key: &browser_detach::Key) -> bool {
        if self.identity != key.identity {
            return false;
        }
        let runs::Source::Local { data, scope } = &key.source else {
            return false;
        };
        self.terminals.has_browser_origin(
            &key.session,
            &crate::side::browser::agent::LocalOrigin {
                data: data.clone(),
                scope: scope.clone(),
                machine: None,
            },
        )
    }

    pub(crate) fn discard_stale_browsers(&mut self) {
        self.terminals.discard_stale_browsers();
    }

    pub(crate) fn browser_output_conflict(&self, key: &browser_detach::Key) -> bool {
        self.identity == key.identity && self.terminals.browser_output_conflict(key)
    }
    pub(crate) fn has_browser_origin(&self, thread: &str, origin: &crate::side::browser::agent::LocalOrigin) -> bool {
        self.terminals.has_browser_origin(thread, origin)
    }
}

struct RetainedNewCode {
    project: Option<String>,
    source: Option<runs::Source>,
    plain: bool,
    cloud: bool,
}

/// What the main area shows.
enum View {
    /// A Gateway chat: the open one (`current`), or a new one.
    Chat,
    /// A Code session of this computer, read from the Nexus app's store.
    Code(CodeView),
    /// A new Code session: its project, agent, model and permissions, then the first message (`new_code.rs`).
    NewCode,
    /// The Artifacts library: what was shared with the person, by them, and their pages.
    Library,
    /// The Inbox: notifications and the Code sessions that need the person.
    Inbox,
    /// Read-only team-visible Code sessions, through the shared session-sync reader.
    TeamSessions,
    /// Nexus UI's docs.
    Docs,
    /// The person's Linear issues, to triage one into a session (`issues_view.rs`).
    Issues,
    /// Settings, at one section.
    Settings(SettingsSection),
    /// The Models catalog.
    Models,
    /// A place drawn by `pages/` (Overview, Usage).
    Page(crate::pages::PageId),
    /// A Code session's pull request page (`pull_view.rs`).
    Pull(Entity<crate::pages::pull_request::PullRequestPage>),
}

/// The same resolver used by settings navigation also determines account links' action labels.
pub(crate) fn settings_path_is_native(path: &str) -> bool {
    settings_registry::resolve(path).is_some()
}

#[derive(Clone)]
pub(super) enum Auth {
    /// The saved sign-in is not read yet (a slow keychain at startup, or another Gateway): the startup shell
    /// (`startup.rs`), never the sign-in card.
    Restoring,
    /// A sign-in the person started is being checked: the sign-in card, busy.
    Checking,
    SignedOut {
        error: Option<SharedString>,
    },
    Waiting {
        user_code: SharedString,
        link: SharedString,
        deadline: std::time::Instant,
    },
    SignedIn,
    Local,
}

pub struct Workspace {
    #[cfg(test)]
    browser_detach_runs: Option<runs::Runs>,
    browser_return: Option<browser_detach::Ticket>,
    #[cfg(test)]
    files_fixture_runs: Option<runs::Runs>,
    files_return: Option<files_detach::Ticket>,
    commands_return: Option<commands_detach::Ticket>,

    /// Whether this is the panel's (`panel.rs`): only the chat, under its own head (`panel_view.rs`).
    panel: bool,
    /// Nexus, as the UI asks it things (`backend.rs`); the answers come in on `events`.
    gateway: gateway_access::GatewayAccess,
    auth: Auth,
    local_mode: local_mode::LocalMode,
    #[cfg(test)]
    account_view_fixture: bool,
    view: View,
    /// The organization this window shows and what belongs to it alone (`org_scope.rs`).
    org_scope: org_scope::OrgWindow,
    terminal_identity: Option<crate::windows::retention::Identity>,
    /// The session's title in the window head, drawn cached (`title_bar.rs`).
    title_bar: Entity<title_bar::TitleBar>,
    /// Whether this app has an agent API to ask (`nexus_desktop_core::agent::configured`): the sidebar shows the
    /// Assistant, and its page opens, only then. Read at start and when the settings are saved here, as the Nexus app
    /// reads it at boot.
    agent: bool,
    /// The Assistant's page while the account lasts, and its sidebar row's state (`assistant.rs`).
    assistant: assistant::Assistant,
    /// Each account's Assistant for the switcher, and the switch with the Assistant open (`account_states.rs`).
    accounts: account_states::AccountStates,
    theme: ThemeChoice,
    /// The one menu, popover or dialog open over the window (`overlay.rs`).
    overlay: Option<Overlay>,
    /// A Code session's pull request form (`pr_form.rs`). Not an overlay: it holds a typed title and description and
    /// a create in flight, so a popup opened over it leaves it. Opening a top bar panel replaces it.
    pr_form: Option<code_title::PrForm>,
    /// The sidebar: its layout, and its view with what is folded, hovered, dragged or filtered in it (`sidebar.rs`).
    sidebar: sidebar::SidebarFrame,
    /// The panel's Settings, while open: the App choices (`pages/desktop_app.rs`, compact), or none signed out.
    panel_settings: Option<panel_view::PanelSettings>,
    /// The panel's Move here: the chat the app window shows, and the watch on the app windows that keeps it current.
    main_chat: Option<SessionSummary>,
    /// One watch per app window, by its workspace: a window opened while the panel is open is watched as it opens.
    main_watch: Vec<(EntityId, Subscription)>,
    /// The chat Move here is opening.
    moving: Option<String>,
    /// The chat composer's team and web search (`chat_choices.rs`).
    choices: chat_choices::ChoicesState,
    chat_skills: chat_skills::SkillsState,
    /// The Nexus app's Code sessions store, for this Gateway and organization; `None` when there is none.
    code: Option<CodeStore>,
    /// The session list as last read: the read in flight, its error, the archived rows (`code_list.rs`).
    code_list: code_list::CodeList,
    projects: Vec<CodeProject>,
    /// What the window keeps for Code sessions apart from the open one's view: running clocks, shares, forks, diff
    /// comments, the top bar's fit and the Artifacts tab's page (`code_session.rs`).
    code_state: code_session::CodeSessionState,
    /// The Code session row under the pointer: its actions, and its card once the pointer rests.
    peek: session_peek::Peek,
    /// New session opened before the projects were read: it picks Code or a chat again once they are
    /// (`new_code.rs`, `settle_new_session`).
    new_session_unsettled: bool,
    /// This build's hold on the Code sessions (`code_run.rs`), shared by every window (`windows.rs`): `None` while the
    /// Nexus app owns them, and then the sessions are read-only here and `owner` says why.
    runner: Option<Rc<CodeRunner>>,
    /// The servers and the cloud machines (`machines.rs`), as the sidebar groups them.
    machine_source: Arc<crate::machines::Machines>,
    servers: Vec<crate::machines::ServerView>,
    cloud_machines: Vec<crate::machines::CloudView>,
    /// Cloud on the Code screen: the new session's choice, its setup and repository, a machine's end (`cloud_view.rs`).
    cloud_ui: cloud_view::CloudUi,
    /// A server's commands report here, as the runner's do (`runs.rs`).
    relay: futures::channel::mpsc::UnboundedSender<CodeEvent>,
    _relay: Task<()>,
    /// Hears the servers change, and reads them again.
    _machines: Task<()>,
    /// Who owns the Code sessions store (`owner.rs`), and the scope its lock was last tried for.
    owner: Owner,
    code_scope: Option<String>,
    /// Tries the store's lock while the person takes over from the Nexus app.
    _take_over: Option<Task<()>>,
    /// The clone form and the "A folder on <server>" field, one owner (`clones.rs`).
    clones: clones::Clones,
    /// The agents on this computer, with their models, for the new-session form.
    code_agents: Vec<nexus_workbench::api::AgentInfo>,
    code_form: new_code::CodeForm,
    launch_motion: launch_motion::LaunchMotion,
    readiness: start_readiness::Readiness,
    /// The New session question about a project's own Claude settings (`claude_trust.rs`).
    claude_trust: claude_trust::Asks,
    /// The height of the area Code sessions draw in, kept across sessions (`command_tray::Pane`).
    code_pane: crate::command_tray::Pane,
    /// The floating composer's height, for the room under the transcript's end (`floating_dock.rs`).
    dock_height: floating_dock::DockHeight,
    /// The notice at the foot of the window, a view of its own (`notice_host.rs`).
    notices: Entity<notice_host::NoticeHost>,
    /// The other prompts over the window's content (`notice_host.rs`).
    prompts: notice_host::Prompts,
    /// The person's own projects and where each chat is filed (`sidebar_groups.rs`).
    groups: sidebar_groups::GroupsState,
    /// Where a closed Code session menu returns the focus, and its custom snooze field.
    session_anchor: Option<session_menu::SessionAnchor>,
    custom_snooze: Option<session_menu::CustomSnooze>,
    /// The open chat's share sheet.
    chat_share: Option<Entity<chat_share::ChatShare>>,
    /// The one title being renamed in place: a session's or chat's row, a session's title or the open chat's
    /// (`rename_form.rs`).
    rename: Option<rename_form::RenameSlot>,
    project_dialog: Option<project_dialog::ProjectDialogSlot>,
    /// Add artifacts, or Add to a session (`artifact_picker.rs`), while open or leaving.
    artifact_picker: Option<artifact_picker::ArtifactPicker>,
    /// Which side of its chip the where line's open menu takes (`menu_side.rs`).
    menu_side: menu_side::MenuSide,
    /// The new session's background, as picked on this computer (`backdrop.rs`).
    backdrop: backdrop::Choice,
    /// The moving background's clock and latest frame (`backdrop.rs`).
    backdrop_motion: backdrop::Motion,
    /// The chat list and the archived chats (`chat_sessions.rs`).
    chat_sessions: chat_sessions::ChatSessions,
    /// The open chat's id and the title over the main area, its entries, the next entry's id and whether it is
    /// archived (`open_chat.rs`).
    open_chat: open_chat::OpenChat,
    /// How the open chat's messages load: the loading flag, the warm read and the chats kept built (`warm_chat.rs`).
    chat_open: warm_chat::ChatOpening,
    notice: Option<SharedString>,
    /// The next turn id, the visible answer and the chats kept running off screen (`live_chat.rs`).
    chat_turns: live_chat::ChatTurns,
    gateway_account_authority: Option<crate::backend::ExecutionAuthority>,
    pending_account_authority: Option<crate::backend::ExecutionAuthority>,
    /// The open chat's Gateway run (`gateway_chat`).
    chat_run: gateway_chat::ChatRun,
    /// The window this workspace draws in, for work that starts where no `Window` is at hand (`gateway_chat`).
    window_handle: AnyWindowHandle,
    /// Rewind and editing a sent message (`chat_rewind.rs`).
    chat_edits: chat_rewind::ChatEdits,
    /// Follow-ups queued while a chat answers (`chat_queue.rs`).
    chat_queue: chat_queue::ChatQueue,
    /// The composer: its text, the notes and layout it shows and the model panel it opens (`composer.rs`).
    composer: composer::ComposerFrame,
    /// The composer's slash menu (`slash.rs`).
    slash: slash::SlashState,
    /// A line over the composer's text: dictation's notice or problem, or a note on what this build lacks.
    mic_note: Option<SharedString>,
    /// The images and files attached in the composer (`attachments.rs`), how many attaches are still being read, and
    /// whether files from outside are being dragged over the window.
    draft: crate::attachments::Draft,
    /// The owner of the draft the composer holds (`drafts.rs`), and its text and files as last stored.
    draft_slot: drafts::DraftSlot,
    /// Passages of answers and their replies waiting over a Code session's composer (`stacked_replies.rs`).
    replies: stacked_replies::Replies,
    /// A sent message's files while they go up in pieces (`uploads.rs`).
    uploading: Option<uploads::Uploading>,
    file_drag: bool,
    dictation: MicState,
    /// A next prompt Gateway suggested after the last answer: the composer's placeholder, and Tab takes it.
    suggestion: Option<SharedString>,
    models: Vec<ModelChoice>,
    /// The free start's price cap per million output tokens, for an owner: the model menu marks what it pays for.
    free_start_max: Option<f64>,
    /// `None` is Auto.
    model: Option<ModelChoice>,
    /// The search palette's state ([`search`]).
    /// The artifact or page open in the Workbench's Artifacts tab (`page_panel.rs`).
    page: Option<page_panel::PagePanel>,
    /// Pages it showed lately, loaded but hidden, so going back to one is at once (`page_panel.rs`).
    kept_pages: Vec<page_panel::KeptPage>,
    /// A Code session's tools on the right (`side_pane.rs`).
    side: side_pane::SidePane,
    file_picker: file_picker::PickerState,
    /// The Agents tab's pull request section (`pull_card.rs`).
    pull_card: pull_card::PullCard,
    /// The main area as a cached view (`pane.rs`). The sidebar is a view of its own (`sidebar.view`).
    panes: Option<Entity<pane::Pane>>,
    /// The chat's and a Code session's transcripts as cached views, so a caret blink does not draw them (`pane.rs`).
    transcripts: pane::Transcripts,
    library: library_view::LibraryState,
    settings: settings_view::SettingsState,
    /// Setup lines' fixes run from this window: the way back from Settings and the terminal steps (`setup_fix.rs`).
    setup: setup_fix::FixState,
    /// The open page of `pages/`, as a place or a section of Settings.
    native_page: Option<(crate::pages::PageId, AnyView)>,
    models_page: models_view::ModelsState,
    library_search: Entity<InputState>,
    /// The library row being opened, until its page or text arrives.
    library_opening: Option<String>,
    /// A chat answer's page (id, version) being opened, until its frame arrives.
    page_opening: Option<(String, u32)>,
    /// The newest version seen of each page, for the Artifacts header's version stepper (`artifact_switcher.rs`).
    page_versions: artifact_switcher::PageVersions,
    /// Whether that page opens on its own, beside a running chat: it does not start in full view.
    page_opening_auto: bool,
    inbox_state: inbox_view::InboxState,
    docs: docs_view::DocsState,
    issues: issues_view::IssuesState,
    /// Where the person has been, and where in that list they are (Back and Forward).
    journal: navigation::Journal,
    /// The entry whose copy button shows its check.
    copied: Option<usize>,
    _copied_reset: Option<Task<()>>,
    scroll: ScrollHandle,
    /// The open chat's messages as a list that lays out only the ones on screen (`transcript.rs`).
    chat_list: transcript::ChatList,
    /// Find in the open chat (`find_bar.rs`).
    find: find_bar::Find,
    /// Whether `render` brings what it derives up to date this frame, and the Workbench's layout at the last frame
    /// (`render_sync.rs`).
    render_sync: render_sync::RenderSync,
    /// The chat column's width at the last frame (`chat_column.rs`).
    chat_column: chat_column::ChatColumn,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _events: Task<()>,
    _arrivals: Task<()>,
    /// Prompt links waiting for the account (`links.rs`), oldest first.
    pending_links: Vec<String>,
    /// A tray row asked of a window still signing in: done once it is ready (`shell.rs`).
    tray_pending: Option<shell::TrayPlace>,
    /// The launch's last place, a Code session of this computer, waiting for the store's first read in its scope
    /// (`last_place.rs`).
    last_place_waiting: Option<last_place::Waiting>,
    /// The sign-in page's view: its form and the sidebar's collapse onto it (`sign_in_view.rs`).
    sign_in: sign_in::SignInSlot,
    /// First-run onboarding: its saved state, the flow on screen and the welcome mark (`onboarding.rs`).
    onboarding: onboarding::Onboarding,
    /// What a prompt link asked for that could not be used, under the New session composer.
    link_note: Option<place_links::LinkNote>,
    /// The prompt stash's menu (`stash.rs`).
    stash_menu: stash::StashMenu,
    /// The selected host's plans as the usage line under the New session composer reads them (`plan_probe.rs`).
    plan_probe: plan_probe::PlanProbe,
    /// What Auto would run for the new session ([`auto_route_preview`]).
    auto_route: auto_route_preview::AutoRoutePreview,
    _code_poll: Task<()>,
    /// Moves the working line's elapsed time while a session starts or works.
    _working_tick: Task<()>,
    _inbox_polls: [Task<()>; 2],
    /// The measured send (`measure_send.rs`), while measuring.
    measure: measure_send::MeasureStep,
}

impl Workspace {
    pub fn new(
        gateway: Arc<dyn Backend>,
        events: UnboundedReceiver<Event>,
        arrivals: UnboundedReceiver<crate::links::Arrival>,
        panel: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_machine_source(
            gateway,
            events,
            arrivals,
            panel,
            machine_source::MachineSource::configured(),
            window,
            cx,
        )
    }

    fn with_machine_source(
        gateway: Arc<dyn Backend>,
        events: UnboundedReceiver<Event>,
        arrivals: UnboundedReceiver<crate::links::Arrival>,
        panel: bool,
        source: machine_source::MachineSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let machines = source.machines;
        // The system's light or dark, kept for the next launch's first frame (`appearance.rs`).
        crate::appearance::seen(window.appearance());
        // The saved choice, not the system's appearance, from the first frame: a text view lays out with the kit's colours.
        apply_kit_theme(
            Palette::is_dark(settings_view::saved_theme(), window.appearance()),
            window,
            cx,
        );
        let sign_in_url = gateway.url().to_string();
        let update_toast = update_toast::UpdateToast::new(panel, cx);
        let revoked_notice = revoked_notice::RevokedNotice::new(panel, gateway.revoked(), cx);
        let offline_strip = offline_strip::OfflineStrip::new(panel, cx);
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(PLACEHOLDER)
                .submit_on_enter(true)
                .auto_grow(1, 10)
        });
        let model_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        let library_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search titles and people"));
        let projects_mode = cx.new(|_| crate::models::projects_mode::ProjectsMode::default());
        let org = cx.new(|_| org_scope::OrgScope::default());
        let composer = composer::ComposerFrame::new(cx.weak_entity(), composer, model_search.clone(), window, cx);
        let mut subscriptions = vec![
            // What the composer asks for: send, stop, a model (`composer.rs`).
            cx.subscribe_in(&composer.model, window, |this, _, event, window, cx| {
                // The composer holds the draft of what is on screen (`drafts.rs`): keep it as it is typed.
                if *event == composer::ComposerEvent::Edited {
                    this.sync_draft(window, cx);
                }
                this.on_composer_event(event, window, cx)
            }),
            cx.subscribe_in(&model_search, window, |this, state, event: &InputEvent, _, cx| {
                let InputEvent::Change = event else { return };
                let query = state.read(cx).value().to_string();
                let changed = this.composer.edit(cx, |composer, _| {
                    let changed = picker_navigation::query_changed(&mut composer.picker.query, &query);
                    if changed {
                        composer.picker.cursor = 0;
                        composer.picker.cursor_on_open = false;
                        composer.picker.visible_rows.clear();
                        composer.picker.to_top();
                    }
                    changed
                });
                if changed {
                    this.reveal_model_cursor(cx);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&library_search, window, |this, state, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    this.library.query = state.read(cx).value().to_string();
                    cx.notify();
                }
            }),
            // Focus in or out changes what the person looks at (`notify.rs`): draw again. A window that takes the focus
            // is where the tray, notifications and links go next (`windows.rs`).
            cx.observe_window_activation(window, |this, window, cx| {
                // The activity heartbeat goes only while a window has the focus (`usage.rs`).
                nexus_desktop_core::signals::focus(&usage::window_key(window), window.is_window_active());
                if this.panel {
                    // The panel closes when it loses the focus (`panel.rs`).
                    crate::panel::focus_changed(window.is_window_active(), cx);
                } else if window.is_window_active() {
                    crate::windows::focused(cx, window.window_handle().window_id());
                    this.activated(cx);
                }
                if !window.is_window_active() {
                    this.dismiss_cite(cx);
                }
                crate::motion::caret_follows_focus(window, cx);
                crate::web::app_focused(window.is_window_active() || cx.active_window().is_some());
                cx.notify()
            }),
            cx.observe_window_visibility(window, |this, _, window, cx| {
                this.sync_team_presence(window, cx);
                cx.notify();
            }),
            // The system went light or dark: the kit follows the choice, which may be System (`apply_kit_theme`).
            cx.observe_window_appearance(window, |this, window, cx| {
                crate::appearance::seen(window.appearance());
                apply_kit_theme(Palette::is_dark(this.theme, window.appearance()), window, cx);
                cx.notify();
            }),
        ];
        // Projects on or off, and the Gateway's projects (`models/projects_mode.rs`, `org_scope.rs`).
        subscriptions.extend(Self::follow_projects(&projects_mode, cx));
        // The organization shown, and what leaves with it (`org_scope.rs`).
        subscriptions.extend(Self::follow_org(&org, cx));
        // New session in a Gateway project follows its cloud default as statuses arrive (`cloud_default.rs`).
        subscriptions.push(cx.observe_in(&projects_mode, window, |this, _, window, cx| {
            this.follow_cloud_default(window, cx)
        }));
        // A window that opens without the focus starts with a still caret.
        crate::motion::caret_follows_focus(window, cx);
        // Esc and Tab are read before any keybinding: the composer binds both for itself, and bindings run before
        // key listeners.
        // The prompt stash is every window's: a change in one shows in the others (`stash.rs`).
        stash::init(cx);
        drafts::init(cx);
        subscriptions.push(cx.observe_global::<drafts::ComposerDrafts>(|_, cx| cx.notify()));
        // A caret moved onto a `/skill` token, with no list read yet, reads it. Typing reads it as it types
        // (`chat_skills_typed`); a blink or any other change finds the list read, or no token, and does nothing.
        subscriptions.push(cx.observe(&composer.text, |this, _, cx| this.chat_skills_caret(cx)));
        subscriptions.push(cx.observe_global::<stash::PromptStash>(|_, cx| cx.notify()));
        // A notify on the Workspace is what makes `render` bring its derived state up to date (`render_sync.rs`).
        let render_sync_observer = cx.observe_self(|this, _| this.render_sync.changed());
        let notices = notice_host::NoticeHost::mount(&mut subscriptions, panel, window, cx);
        let crash_prompt = crash_prompt::CrashPrompt::mount(&mut subscriptions, window, cx);
        let usage_prompt = usage_prompt::UsagePrompt::mount(cx);
        let outside_prompt = outside_prompt::OutsidePrompt::mount(cx);
        let restart_prompt = restart_prompt::RestartPrompt::mount(&mut subscriptions, window, cx);
        let this = cx.entity().downgrade();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            nexus_desktop_core::signals::input(&usage::window_key(window));
            let _ = this.update(cx, |this, cx| this.on_keystroke(&event.keystroke, window, cx));
        }));
        let events_task = Self::listen(events, window, cx);
        // A later launch, with or without prompt links (`links.rs`).
        let arrivals_task = cx.spawn_in(window, async move |this, cx| {
            let mut arrivals = arrivals;
            while let Some(arrival) = arrivals.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.arrived(arrival, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // While the Nexus app runs the Code sessions, it writes them as they run: read them again every few seconds.
        // When this build runs them, its own events say when to read (`on_code_events`).
        let code_poll = cx.spawn(async move |this, cx| {
            // The store's files say when to read; the timer is the net under it (and the only source when the folder
            // can't be watched).
            // Native watcher callbacks wake from OS threads. Headless tests use the deterministic polling fallback.
            let watch = if cfg!(test) {
                None
            } else {
                crate::wakeups::store_changes()
            };
            let (_watcher, mut changes) = match watch {
                Some((watcher, changes)) => (Some(watcher), Some(changes)),
                None => (None, None),
            };
            loop {
                let net = if changes.is_some() { CODE_NET } else { CODE_POLL };
                let timer = cx.background_executor().timer(crate::wakeups::pace(net, cx));
                match &mut changes {
                    Some(changes) => {
                        futures::select_biased! {
                            changed = changes.next().fuse() => {
                                if changed.is_none() {
                                    break;
                                }
                                // A write comes as several events: take them as one.
                                cx.background_executor().timer(CODE_SETTLE).await;
                                while changes.try_recv().is_ok() {}
                            }
                            _ = timer.fuse() => {}
                        }
                    }
                    None => timer.await,
                }
                let read = this.update(cx, |this, cx| {
                    if this.runner.is_none() && !this.connection_open() {
                        this.refresh_code(cx)
                    }
                });
                if read.is_err() {
                    break;
                }
            }
        });
        let working_tick = cx.spawn(async move |this, cx| {
            // The sidebar's Keep awake card follows the worker: redraw when what holds the computer changed.
            let mut awake_seen = crate::keep_awake::version();
            loop {
                cx.background_executor()
                    .timer(crate::wakeups::pace(code_view::WORKING_TICK, cx))
                    .await;
                let awake = crate::keep_awake::version();
                let awake_changed = std::mem::replace(&mut awake_seen, awake) != awake;
                let ticked = this.update(cx, |this, cx| {
                    if this.connection_open() {
                        return;
                    }
                    if matches!(this.view, View::Code(_) | View::NewCode | View::Chat) {
                        this.probe_readiness(cx);
                    }
                    let machine_waits =
                        matches!(this.view, View::Code(_) | View::NewCode) && this.retry_waiting_machine();
                    if machine_waits
                        || matches!(&this.view, View::Code(view) if view.working_since.is_some())
                        || (matches!(&this.view, View::Code(_) | View::NewCode)
                            && this.plan_probe.stale(crate::plan_book::changes()))
                        || this.crew_clock_shown()
                        || this.cache_clock_ticking()
                        || awake_changed
                    {
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        });
        // The unread count while signed in, and the Inbox's list while it is open.
        let count_poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::wakeups::pace(INBOX_COUNT_POLL, cx))
                    .await;
                let alive = this.update(cx, |this, _| {
                    if let Some(account) = this.account_gateway() {
                        account.load_inbox();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        let list_poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::wakeups::pace(INBOX_LIST_POLL, cx))
                    .await;
                let alive = this.update(cx, |this, _| {
                    if matches!(this.view, View::Inbox) && matches!(this.auth, Auth::SignedIn) {
                        this.reload_inbox();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        // The servers: every window shows them, and the first one connects them (`machines.rs`).
        machines.set_gateway(&sign_in_url);
        let local_providers_opt_in = crate::local_providers_opt_in::get(cx).clone();
        if !local_providers_opt_in.enabled() && source.restore_sign_in {
            machines.sync(&crate::desktop_settings::load());
        }
        let watched_machines = machines.clone();
        let machines_task = cx.spawn(async move |this, cx| {
            let mut changes = watched_machines.subscribe();
            while let Some(change) = changes.next().await {
                // A burst of pushes is read once; streamed text alone only draws the open view again.
                let mut streamed = change.streamed;
                while let Ok(change) = changes.try_recv() {
                    streamed &= change.streamed;
                }
                let changed = this.update(cx, |this, cx| {
                    if streamed {
                        this.sync_stream(cx);
                    } else {
                        this.machines_changed(cx);
                    }
                });
                if changed.is_err() {
                    break;
                }
            }
        });
        let (relay, relayed) = futures::channel::mpsc::unbounded::<CodeEvent>();
        let relay_task = cx.spawn_in(window, async move |this, cx| {
            let mut relayed = relayed;
            while let Some(event) = relayed.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.on_code_events(vec![event], window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // Who is signed in, when `main.rs` already read it: the first frame is the workspace or the sign-in card.
        let remembered_local = !panel && local_providers_opt_in.enabled() && crate::paths::local_workspace_remembered();
        let first_auth = startup::first_auth(
            if source.restore_sign_in {
                gateway.saved_sign_in()
            } else {
                None
            },
            remembered_local,
        );
        if source.restore_sign_in {
            gateway.restore();
        }
        let this = cx.entity();
        let center_pane = cx.new(|cx| pane::Pane::new(&this, pane::Region::Center, cx));
        let sidebar_filter = sidebar_filter::SidebarFilter::default();
        let sidebar_marks = sidebar_marks::Marks::new(&sidebar_filter.scroll, cx);
        let sidebar_edge_cue = sidebar_edge_cue::EdgeCue::new(&this, &sidebar_marks, &sidebar_filter.scroll, cx);
        let sidebar = cx.new(|cx| sidebar::Sidebar::new(&this, sidebar_filter, sidebar_marks, sidebar_edge_cue, cx));
        subscriptions.push(cx.subscribe_in(
            &sidebar,
            window,
            |this, _, event: &sidebar::SidebarEvent, window, cx| this.on_sidebar_event(event, window, cx),
        ));
        let transcripts = pane::Transcripts::new(&this, &center_pane, cx);
        let title_bar = cx.new(|cx| title_bar::TitleBar::new(&this, cx));
        let code_transcript = cx.new(|cx| code_view::CodeTranscript::new(&this, cx));
        subscriptions.push(
            cx.subscribe(&code_transcript, |this, _, event: &code_view::CodeViewEvent, cx| {
                this.on_code_view_event(event, cx)
            }),
        );
        let mut workspace = Workspace {
            #[cfg(test)]
            browser_detach_runs: None,
            browser_return: None,
            #[cfg(test)]
            files_fixture_runs: None,
            files_return: None,
            commands_return: None,

            panel,
            gateway: gateway_access::GatewayAccess::new(gateway),
            auth: if matches!(first_auth, Auth::Local) {
                Auth::Restoring
            } else {
                first_auth
            },
            local_mode: local_mode::LocalMode {
                #[cfg(test)]
                isolated: !source.restore_sign_in,
                opt_in: local_providers_opt_in,
                remembered: remembered_local,
                ..Default::default()
            },
            #[cfg(test)]
            account_view_fixture: false,
            view: View::Chat,
            org_scope: org_scope::OrgWindow::new(org, projects_mode),
            terminal_identity: None,
            title_bar,
            agent: agent_configured(),
            theme: settings_view::saved_theme(),
            overlay: None,
            pr_form: None,
            panel_settings: None,
            main_chat: None,
            main_watch: Vec::new(),
            moving: None,
            choices: Default::default(),
            chat_skills: Default::default(),
            code: None,
            code_list: Default::default(),
            projects: Vec::new(),
            code_state: code_session::CodeSessionState::new(code_transcript),
            peek: session_peek::Peek::default(),
            new_session_unsettled: false,
            runner: None,
            machine_source: machines.clone(),
            servers: machines.servers(),
            cloud_machines: machines.cloud(),
            cloud_ui: cloud_view::CloudUi::new(window, cx),
            relay,
            _relay: relay_task,
            _machines: machines_task,
            owner: Owner::Unknown,
            code_scope: None,
            _take_over: None,
            clones: Default::default(),
            code_agents: Vec::new(),
            code_form: new_code::CodeForm::default(),
            launch_motion: Default::default(),
            readiness: Default::default(),
            claude_trust: Default::default(),
            code_pane: Default::default(),
            dock_height: Default::default(),
            notices,
            prompts: notice_host::Prompts::new(
                update_toast,
                revoked_notice,
                offline_strip,
                crash_prompt,
                usage_prompt,
                outside_prompt,
                restart_prompt,
            ),
            groups: Default::default(),
            session_anchor: None,
            custom_snooze: None,
            chat_share: None,
            rename: None,
            project_dialog: None,
            artifact_picker: None,
            menu_side: Default::default(),
            backdrop: backdrop::Choice::load(),
            backdrop_motion: Default::default(),
            chat_sessions: chat_sessions::ChatSessions::default(),
            open_chat: open_chat::OpenChat::new("New chat".into()),
            chat_open: warm_chat::ChatOpening::default(),
            notice: None,
            chat_turns: live_chat::ChatTurns::default(),
            gateway_account_authority: None,
            pending_account_authority: None,
            chat_run: gateway_chat::ChatRun::default(),
            window_handle: window.window_handle(),
            chat_edits: chat_rewind::ChatEdits::default(),
            chat_queue: chat_queue::ChatQueue::new(window, cx),
            composer,
            slash: Default::default(),
            mic_note: None,
            draft: Default::default(),
            draft_slot: Default::default(),
            replies: stacked_replies::Replies::new(window, cx),
            uploading: None,
            file_drag: false,
            dictation: MicState::new(),
            suggestion: None,
            models: Vec::new(),
            free_start_max: None,
            model: None,
            sidebar: sidebar::SidebarFrame {
                view: sidebar,
                open: !panel,
                size: sidebar_resize::SidebarSize::new(cx),
                toggles: 0,
            },
            page: None,
            kept_pages: Vec::new(),
            side: side_pane::SidePane::new(),
            file_picker: file_picker::PickerState::default(),
            pull_card: pull_card::PullCard::new(cx),
            panes: Some(center_pane),
            transcripts,
            library: library_view::LibraryState::new(),
            settings: settings_view::SettingsState::new(window, cx),
            setup: Default::default(),
            native_page: None,
            assistant: Default::default(),
            accounts: Default::default(),
            models_page: models_view::ModelsState::new(window, cx),
            library_search,
            library_opening: None,
            page_opening: None,
            page_versions: Default::default(),
            page_opening_auto: false,
            inbox_state: inbox_view::InboxState::new(),
            docs: docs_view::DocsState::new(),
            issues: issues_view::IssuesState::new(),
            journal: navigation::Journal::default(),
            copied: None,
            _copied_reset: None,
            scroll: ScrollHandle::new(),
            chat_list: transcript::ChatList::new(),
            find: Default::default(),
            render_sync: render_sync::RenderSync::new().observed_by(render_sync_observer),
            chat_column: Default::default(),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
            _events: events_task,
            _arrivals: arrivals_task,
            // The launch's links are an app window's.
            pending_links: if panel {
                Vec::new()
            } else {
                crate::links::launch_links()
            },
            tray_pending: None,
            last_place_waiting: None,
            link_note: None,
            stash_menu: Default::default(),
            sign_in: sign_in::SignInSlot::new(&sign_in_url, window, cx),
            plan_probe: Default::default(),
            auto_route: Default::default(),
            _code_poll: code_poll,
            _working_tick: working_tick,
            _inbox_polls: [count_poll, list_poll],
            measure: if panel {
                measure_send::MeasureStep::Done
            } else {
                Default::default()
            },
            onboarding: onboarding::Onboarding::new(cx),
        };
        workspace.side.side_chat_arc = Some(cx.new(|_| side_chat_status::TurningMark));
        if remembered_local
            && matches!(workspace.auth, Auth::Restoring)
            && workspace.gateway.saved_sign_in() == Some(false)
        {
            workspace.enter_local(local_mode::Entry::Launch, window, cx);
        }
        // Signed out at launch: the workspace's sidebar collapses onto the sign-in card (`startup.rs`).
        if matches!(workspace.auth, Auth::SignedOut { .. }) {
            workspace.collapse_to_sign_in(cx);
        }
        // Signed in at launch: a first-run flow left half way resumes (`onboarding.rs`).
        if matches!(workspace.auth, Auth::SignedIn) {
            workspace.onboarding_at_launch();
        }
        // For trying the Artifacts tab on any address: `NEXUS_WEB_URL=https://... nexus-desktop-gpui`.
        if let Some(url) = crate::services::config::web_url()
            && !panel
            && workspace.account_gateway().is_some()
        {
            let frame = crate::gateway::PageFrame {
                url,
                title: None,
                path: String::new(),
                version_key: None,
                mint: None,
            };
            workspace.open_page(frame, window, cx);
        }
        workspace
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering::SeqCst;
        let event = match event {
            Event::SignInCode { ref cancelled, .. }
                if cancelled.load(SeqCst) || !matches!(self.auth, Auth::Checking) =>
            {
                return;
            }
            Event::DeviceSignInFailed { cancelled, error } => {
                if cancelled.load(SeqCst) || !matches!(self.auth, Auth::Checking | Auth::Waiting { .. }) {
                    return;
                }
                Event::SignInFailed(error)
            }
            event => event,
        };
        if self.is_local() && matches!(event, Event::SignInCode { .. } | Event::SignInFailed(_)) {
            return;
        }
        if self.handle_detached_chat(&event, cx) {
            return;
        }
        if live_chat::event_turn(&event) == self.chat_turns.asking && self.chat_turns.asking.is_some() {
            live_chat::update_entries(self.open_chat.entries_mut(), &event, cx);
        }
        // A delta changes only the answer's text: the sidebar and the tray menu stay as they are.
        let streamed = matches!(event, Event::Delta { .. });
        match event {
            Event::ReadSnapshot {
                epoch,
                expected,
                event,
                revision,
            } => {
                if epoch.load(std::sync::atomic::Ordering::SeqCst) == expected {
                    if revision.as_ref().is_none_or(|(version, expected)| {
                        version.load(std::sync::atomic::Ordering::SeqCst) == *expected
                    }) {
                        if matches!(&*event, Event::Account(_)) {
                            self.pending_account_authority =
                                Some(crate::backend::ExecutionAuthority::from_read(epoch.clone(), expected));
                        }
                        self.handle(*event, window, cx);
                    } else {
                        // A read can wait in the UI queue after a local write completes.
                        // Reload the active dataset rather than replaying its old snapshot.
                        let Some(account_gateway) = self.account_gateway() else {
                            return;
                        };
                        match *event {
                            Event::Account(_) => account_gateway.load_account(),
                            Event::Models(_) | Event::Catalog(_) => account_gateway.list_models(),
                            Event::Spend(_) | Event::OwnBudget(_) | Event::FreeStartMax(_) => {
                                account_gateway.load_pays()
                            }
                            Event::Providers(_) => account_gateway.list_providers(),
                            Event::Sessions(_) => account_gateway.list_sessions(),
                            Event::OrgSettings(_) => account_gateway.load_org_settings(),
                            Event::Inbox(_) => account_gateway.load_inbox(),
                            Event::NotificationSettings(_) => account_gateway.load_notification_settings(),
                            Event::MonthReport(_) => account_gateway.load_month_report(),
                            Event::Tokens(_) => account_gateway.list_tokens(),
                            Event::Notifications { .. } if matches!(self.view, View::Inbox) => self.reload_inbox(),
                            Event::Library(_) if matches!(self.view, View::Library) => account_gateway
                                .load_library(self.org_scope.account(cx).map(|account| account.org.clone())),
                            // The open page's ⋯ waits on the lists too.
                            Event::Library(_) if self.page.is_some() => self.reload_library(cx),
                            Event::ChatRead { id, .. }
                                if self.open_chat.is(&id) && self.chat_turns.asking.is_none() =>
                            {
                                self.read_chat(id)
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::ChatRead { read, id, cached, chat } => {
                if self.chat_run.at.is_some() && self.chat_binding_current(cx) {
                    let apply = self.chat_open.read.receive(&id, read, cached);
                    if !cached && !matches!(apply, warm_chat::Apply::Ignore) {
                        if let Ok(chat) = &chat {
                            self.gateway_chat_metadata(&id, chat, cx);
                        }
                    }
                    return;
                }
                if self.open_chat.is(&id) && self.chat_turns.asking.is_none() {
                    match self.chat_open.read.receive(&id, read, cached) {
                        warm_chat::Apply::Replace => {
                            self.chat_open.loading = true;
                            self.handle(Event::Opened(chat), window, cx);
                        }
                        warm_chat::Apply::Metadata => {
                            if let Ok(chat) = chat {
                                transcript::fill_meta(self.open_chat.entries_mut(), &chat.messages);
                            }
                        }
                        warm_chat::Apply::Ignore => {}
                    }
                }
            }
            Event::SignedIn => {
                self.gateway.accept_sign_in();
                let came_from_local = self.is_local() || self.local_mode.signing_in;
                self.discard_private_terminals(cx);
                // Another sign-in or organization: the pages kept loaded are the last one's.
                self.drop_kept_pages();
                // A new sign-in over an account, as another window's organization switch: nothing of the old one stays.
                if self.org_scope.account(cx).is_some() {
                    self.leave_org(cx);
                }
                if came_from_local {
                    self.leave_local(Auth::SignedIn, window, cx);
                    self.onboarding_after_sign_in();
                } else {
                    let before = std::mem::replace(&mut self.auth, Auth::SignedIn);
                    self.auth_moved(&before, cx);
                }
                // What waited on a Nexus sign-in goes on once this sign-in's account is read (`nexus_sign_in.rs`).
                self.setup.signed_in = true;
                if let Some(account) = self.account_gateway() {
                    account.update_release_access();
                    account.update_workspace_services(self.runner.is_some() && self.byo_entry());
                    #[cfg(test)]
                    let isolated = self.local_mode.isolated;
                    #[cfg(not(test))]
                    let isolated = false;
                    if !isolated && (!self.panel || !self.local_mode.opt_in.enabled()) {
                        account.sync_machines(&self.machine_source, &crate::desktop_settings::load());
                    }
                }
                // A page built for an older credential must be rebuilt when the new account arrives.
                if self.byo_entry() {
                    self.settings.shell.views.clear();
                    self.native_page = None;
                    if let View::Settings(section) = self.view {
                        self.open_settings(section, window, cx);
                    }
                }
                self.move_to_pinned_org(cx);
                // The last run's crash waits for a sign-in that can send it, in an app window.
                if !self.panel {
                    self.take_crash(window, cx);
                }
                if let Some(account) = self.account_gateway() {
                    account.list_sessions();
                    account.list_models();
                    account.load_pays();
                    account.load_account();
                    account.load_inbox();
                }
                // When Gateway vouches for the person's devices, this computer registers itself now, with no visit to
                // Settings › Devices. Tests' fake backends do not serve the device directory.
                #[cfg(not(test))]
                if !self.panel
                    && let Some(account) = self.account_gateway()
                {
                    let key_changed = self.runner.as_ref().map(|runner| runner.device_key_changed());
                    crate::pages::register_this_computer(account, key_changed, cx);
                }
                // A recent chat goes now; the other rows wait for the account.
                self.tray_ready(window, cx);
                // Until the account says which organization, use the one the Nexus app was last in.
                if self.code.is_none()
                    && !came_from_local
                    && self
                        .runner
                        .as_ref()
                        .is_none_or(|runner| runner.service_handoff() == crate::code_run::ServiceHandoff::Ready)
                    && let Some(org) = crate::desktop_settings::load().org
                {
                    self.open_code_store(&org, window, cx);
                }
                // The projects of the account this sign-in was last in, before (or, offline, without) its account read.
                self.projects_signed_in(cx);
            }
            Event::Account(account) => {
                let authority = self.pending_account_authority.take();
                self.accept_navigation_identity(&account, cx);
                self.gateway_account_authority = authority.filter(|authority| authority.current());
                // Another organization with no `SignedIn` before it: leave the old one here, and read the new one's.
                if self
                    .org_scope
                    .account(cx)
                    .is_some_and(|before| before.org != account.org)
                {
                    self.leave_org(cx);
                    self.org_pays_changed(cx);
                    if let Some(account) = self.account_gateway() {
                        account.list_sessions();
                        account.load_inbox();
                    }
                } else if self
                    .org_scope
                    .account(cx)
                    .is_some_and(|before| before.user_id != account.user_id || before.person_id != account.person_id)
                {
                    self.onboarding.forget_plans();
                }
                // A view fixture still accepts the real read envelope and Account identity above.
                // It does not start local Code resources or background account datasets.
                #[cfg(test)]
                if self.account_view_fixture {
                    self.org_scope.entity.update(cx, |scope, cx| {
                        scope.enter(account, cx);
                        scope.mark_had_account();
                    });
                    return;
                }
                // Another organization, or the first account after a sign-out or a Gateway switch (`clear_session`).
                let new_owner = cloud_view::new_owner(
                    self.org_scope.account(cx).map(|before| before.org.as_str()),
                    &account.org,
                );
                // An organization switch is another sign-in for the cloud machines.
                if let Some(account) = self.account_gateway() {
                    account.update_workspace_services(false);
                }
                self.open_code_store(&account.org.clone(), window, cx);
                let before = self.org_scope.account(cx).map(|account| account.org.clone());
                self.account_read(before.as_deref(), &account.org);
                // Projects on or off for this organization: its saved mode now, the probe's answer later.
                self.projects_account_read(&account, cx);
                // A chat of the organization left behind is not this one's: sent in, it would go to the old session.
                // The window lands as an idle one does (`last_place::landing`).
                if self.org_scope.had_account(cx)
                    && before.as_deref() != Some(account.org.as_str())
                    && matches!(self.view, View::Chat)
                    && self.open_chat.id().is_some()
                {
                    self.reset_chat(cx);
                }
                let idle = matches!(self.view, View::Chat) && self.open_chat.id().is_none();
                // The first account of the launch, which the dev hook below is for.
                static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                let launch = !OPENED.swap(true, std::sync::atomic::Ordering::Relaxed);
                let land = last_place::landing(
                    before.as_deref(),
                    &account.org,
                    idle,
                    !self.panel && (launch || self.org_scope.had_account(cx)),
                );
                self.load_groups(&account.org);
                if before.as_deref() != Some(account.org.as_str()) {
                    self.enter_org_accounts(&account.org, cx);
                }
                self.org_scope.entity.update(cx, |scope, cx| scope.enter(account, cx));
                // Who may fix what, for the setup lines (`setup_fix.rs`).
                self.read_setup_access(cx);
                self.open_onboarding_plan(window, cx);
                // The Assistant is the account's own: its row reads this account's marks.
                self.assistant_account(cx);
                // The switcher's rows and the other accounts' Assistants (`account_states.rs`).
                self.read_account_orgs(cx);
                self.start_account_polls(cx);
                // After the account is the new organization's: the reload asks for its repositories and its answer is
                // kept (`load_cloud_repos` guards on the account that is current when it answers).
                if new_owner {
                    self.reset_cloud_repos(window, cx);
                }
                // Not at a window's first account: its view reads what it needs as it opens.
                if self.org_scope.had_account(cx)
                    && before.as_deref() != self.org_scope.account(cx).map(|account| account.org.as_str())
                {
                    self.org_entered(cx);
                }
                self.org_scope.entity.update(cx, |scope, _| scope.mark_had_account());
                match self.view {
                    View::Settings(section) => self.rebind_navigation_settings(section, window, cx),
                    View::Page(id) if self.native_page.is_none() => self.open_native(id, window, cx),
                    _ => {}
                }
                self.load_diff_comments(cx);
                // For checking a page without clicking to it: `NEXUS_OPEN_PAGE=settings/members nexus-desktop-gpui`,
                // `code/new` for a new Code session, `code/<id>` for one session, `inbox`, `artifacts`,
                // `setup[/plan|/project]` for Set up Nexus at a step, or `agent?c=<id>` for the Assistant on a
                // conversation. Read once.
                let restored_primary = self.restore_primary_terminals(window, cx);
                let page = launch.then(crate::services::config::open_page).flatten();
                match page {
                    Some(path) if path == "code/new" => self.open_new_code(window, cx),
                    // `code/<session id>`: a Code session's transcript.
                    Some(path) if path.starts_with("code/") => self.open_code(&path["code/".len()..], window, cx),
                    Some(path) if path == "inbox" => self.open_inbox(window, cx),
                    Some(path) if path == "artifacts" => self.open_library(window, cx),
                    // Set up Nexus, as the person menu starts it, at a step: `setup`, `setup/plan`, `setup/project`.
                    Some(path) if path == "setup" || path.starts_with("setup/") => {
                        self.open_setup_at(&path, window, cx)
                    }
                    // `pull/<session id>`: a Code session's pull request page.
                    Some(path) if path.starts_with("pull/") => self.open_pull(&path["pull/".len()..], window, cx),
                    // The Workbench's Browser with a tab per address: `browser?url=<a>&url=<b>`.
                    Some(path) if path.starts_with("browser?") => self.open_side_browser(&path, window, cx),
                    // The Models view on a tab: `models` or `models/providers`.
                    Some(path) if path == "models" || path == "models/providers" => {
                        if path.ends_with("/providers") {
                            self.models_page.tab = models_view::ModelsTab::Providers;
                        }
                        self.open_models(window, cx)
                    }
                    // The Assistant on a conversation, as a notification's click opens it: `agent?c=<id>`.
                    Some(path) if path.starts_with("agent?c=") => {
                        let id = path.trim_start_matches("agent?c=").to_string();
                        self.open_agent(Some(id), window, cx)
                    }
                    // The search palette with a query typed: `palette?q=dark mode`.
                    Some(path) if path.starts_with("palette?q=") => {
                        let query = path["palette?q=".len()..].to_string();
                        self.open_palette_with(&query, window, cx);
                    }
                    Some(path) if path.starts_with("settings?q=") => {
                        let query = path["settings?q=".len()..].to_string();
                        self.open_settings(SettingsSection::Appearance, window, cx);
                        self.settings
                            .shell
                            .query
                            .update(cx, |state, cx| state.set_value(query.clone(), window, cx));
                        self.settings.shell.query_text = query;
                        self.settings.shell.searching = true;
                        self.settings.shell.results_selected.set(Some(0));
                    }
                    Some(path) if crate::pages::skills::Target::parse(&path).is_some() => {
                        if let Some(target) = crate::pages::skills::Target::parse(&path) {
                            self.open_skills_target(target, window, cx);
                        }
                    }
                    Some(path) if settings_registry::resolve_field(&path).is_some() => {
                        if let Some((section, anchor)) = settings_registry::resolve_field(&path) {
                            self.open_settings_field(section, anchor, window, cx);
                        }
                    }
                    Some(path) if settings_registry::resolve(&path).is_some() => {
                        if let Some(section) = settings_registry::resolve(&path) {
                            self.open_settings(section, window, cx);
                        }
                    }
                    Some(path) if crate::pages::PageId::from_web_path(&path).is_some() => {
                        if let Some(id) = crate::pages::PageId::from_web_path(&path) {
                            self.open_native(id, window, cx);
                        }
                    }
                    _ if !self.pending_links.is_empty() => {
                        for url in std::mem::take(&mut self.pending_links) {
                            self.open_launch_link(&url, window, cx);
                        }
                    }
                    // A tray row asked of the window while it signed in (`shell.rs`), in place of its landing.
                    _ if self.tray_ready(window, cx) => {}
                    // After a sign-in to another Gateway or organization, the window opens on its last place
                    // there (`last_place.rs`), else on New session, which takes the remembered project.
                    // A switch with the Assistant open lands on the same view of this account.
                    _ if self.land_after_switch(window, cx) => {}
                    _ if restored_primary => {}
                    _ => match land {
                        Some(last_place::Landing::LastPlace) => {
                            if !self.open_last_place(window, cx) {
                                self.start_new_session(window, cx)
                            }
                        }
                        Some(last_place::Landing::NewSession) => self.start_new_session(window, cx),
                        None => {}
                    },
                }
                // Links that came to a window opened later (`windows.rs`), once its account is known.
                for url in std::mem::take(&mut self.pending_links) {
                    self.open_launch_link(&url, window, cx);
                }
                self.account_after_sign_in(window, cx);
                // The audience labels name the organization.
                if matches!(self.view, View::Library) {
                    self.reload_library(cx);
                }
                self.measure_ready(cx);
            }
            Event::Inbox(count) => self.inbox_state.unread = count,
            Event::Notifications { request, page } => self.inbox_loaded(request, page),
            Event::NotificationMarked(item) => self.notification_marked(item),
            Event::NotificationsRead(items) => self.notifications_read(items),
            Event::DocsIndex(sections) => self.docs_index_loaded(sections),
            Event::Docs(page) => self.docs_page_loaded(page, cx),
            Event::SignedOut => {
                crate::updates::session(self.gateway.url(), None);
                if self.is_local() {
                    return;
                }
                if self.local_mode.signing_in {
                    self.finish_sign_in_attempt(None, window, cx);
                    return;
                }
                self.discard_private_terminals(cx);
                self.side.side_chats.clear();
                self.side.side_chat_for.clear();
                self.side.side_chat_visible = false;
                // The pictures of this sign-in's pages go with it, and the pages kept loaded.
                crate::web::WebView::clear_snapshots();
                self.drop_kept_pages();
                self.chat_skills = Default::default();
                self.chat_share = None;
                let before = std::mem::replace(&mut self.auth, Auth::SignedOut { error: None });
                self.refresh_local_choice();
                if !self.local_mode.remembered {
                    self.auth_moved(&before, cx);
                }
                // The next sign-in opens the home, as the Nexus app's does.
                crate::paths::forget_last_place();
                if !self.local_mode.opt_in.enabled()
                    && let Some(runner) = &self.runner
                {
                    runner.signed_out();
                }
                self.clear_account_services();
                self.leave_draft_identity(window, cx);
                self.clear_session(cx);
                if self.byo_entry() {
                    self.local_mode.signing_in = false;
                    self.enter_local(local_mode::Entry::SignedOut, window, cx);
                }
                // Started again on a Gateway picked at sign-in (`sign_in.rs`): go on signing in there.
                static RESUMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if std::env::args().any(|arg| arg == "--sign-in")
                    && !RESUMED.swap(true, std::sync::atomic::Ordering::Relaxed)
                {
                    if self.is_local() {
                        self.sign_in_from_local(window, cx);
                    } else {
                        self.auth = Auth::Checking;
                        self.gateway.begin_device_sign_in();
                    }
                }
            }
            Event::SignInCode {
                user_code,
                link,
                expires_in,
                ..
            } => self.sign_in_code(user_code, link, expires_in, window, cx),
            Event::DeviceSignInFailed { .. } => unreachable!("device failures were checked before dispatch"),
            Event::SwitchFailed(error) => {
                self.notice = Some(format!("Couldn't switch: {error}").into());
                self.switch_failed();
                if let Some(account) = self.account_gateway() {
                    account.load_account();
                    account.list_sessions();
                }
            }
            Event::SignInFailed(error) => {
                if !self.local_mode.signing_in {
                    self.discard_private_terminals(cx);
                }
                self.finish_sign_in_attempt(Some(error), window, cx);
            }
            Event::Sessions(answer) => {
                let read = answer.is_ok();
                self.chat_sessions.load_result(answer);
                if read {
                    self.measure_ready(cx);
                    self.preload_chats();
                }
            }
            Event::Models(models) => {
                // Refresh the selected entry too, so a removed or disabled choice falls back to Auto.
                self.model = self
                    .model
                    .as_ref()
                    .and_then(|picked| session_picker::pickable(&models, &picked.id))
                    .cloned();
                self.models = models;
                self.capture_gateway_choices(cx);
            }
            // The chat is already open: Gateway's copy after a stream ended, for the answer's quiet line.
            Event::Opened(Ok(chat))
                if self.open_chat.is(&chat.id) && !self.chat_open.loading && !self.open_chat.entries().is_empty() =>
            {
                if self.chat_turns.asking.is_none()
                    && transcript::fill_meta(self.open_chat.entries_mut(), &chat.messages)
                {
                    cx.notify();
                }
            }
            Event::Opened(Ok(chat)) if self.open_chat.is(&chat.id) => {
                self.chat_opened(&chat);
                self.moved(&chat);
                self.open_chat.set_archived(chat.archived);
                // Back to a chat whose messages are as they were: its built entries again, not a new build.
                if !self
                    .chat_open
                    .kept
                    .matches(&chat.id, &chat.messages, self.open_chat.entries())
                {
                    let entries = match self.chat_open.kept.take(&chat.id, &chat.messages) {
                        Some(entries) => entries,
                        None => self.entries_from(chat.messages.clone(), cx),
                    };
                    self.open_chat.set_entries(entries);
                }
                self.chat_open
                    .kept
                    .shown(&chat.id, chat.messages, self.open_chat.entries());
                self.chat_open.loading = false;
                self.scroll.scroll_to_bottom();
                self.measure_opened(&chat.id, window, cx);
            }
            Event::Opened(Ok(_)) => {}
            Event::Opened(Err(error)) => {
                self.chat_open.loading = false;
                self.notice = Some(error.into());
            }
            Event::Created { turn, id, title } if self.chat_turns.asking == Some(turn) => {
                let draft_owner = self.draft_owner(cx);
                self.chat_queue_named(&id);
                self.open_chat.made(id.clone());
                self.file_new_chat(&id);
                self.promote_chat_draft(draft_owner, cx);
                self.open_chat.set_title(title.clone().into());
                self.chat_sessions.add_first(SessionSummary {
                    id,
                    title,
                    day: Some(crate::model::today()),
                    at_ms: Some(crate::code::now_ms()),
                });
            }
            Event::Asked { turn, .. } if self.chat_turns.asking == Some(turn) => {
                self.chat_edits.edit_sent.take_if(|sent| sent.turn == turn);
                self.chat_question_stored(turn);
            }
            Event::Rewound { ask, outcome } => self.chat_rewound(ask, outcome, window, cx),
            Event::Delta { turn, .. } if self.chat_turns.asking == Some(turn) => {
                self.measure_delta(turn);
                // Follow the answer only while the reader is at the bottom; scrolling up to read stays put.
                let follow = transcript::near_bottom(&self.scroll);
                if follow {
                    self.scroll.scroll_to_bottom();
                }
            }
            Event::WritingPage { turn } if self.chat_turns.asking == Some(turn) => {
                // The page opens on its own when the answer ends: start the web engine meanwhile.
                crate::web::warm();
            }
            Event::SearchingWeb { turn } if self.chat_turns.asking == Some(turn) => {}
            Event::OrgSettings(settings) => {
                crate::setup::setting_locks::set(settings.as_ref(), cx);
                if settings.is_some() {
                    self.choices.org_settings = settings;
                    self.capture_gateway_choices(cx);
                }
            }
            Event::Answered { turn, page, .. } if self.chat_turns.asking == Some(turn) => {
                // As Nexus UI: a page the answer wrote opens in the Workbench's Artifacts tab, or moves it to its new
                // version.
                if let Some(page) = &page {
                    self.open_page_block(page, true, cx);
                }
                self.chat_turns.asking = None;
                // Once, read-only: the stored message has the model, cost and tokens the stream did not carry.
                if let Some(id) = self.open_chat.id().map(String::from) {
                    self.read_chat(id);
                }
                // Gateway orders the list by activity and may have renamed the session.
                if let Some(account) = self.account_gateway() {
                    account.list_sessions();
                    if let Some(id) = self.open_chat.id().map(String::from) {
                        account.suggest(id);
                    }
                    // The answer's spend can bring the free start's end near.
                    account.load_pays();
                }
                self.measure_answered(turn, true, window, cx);
                self.chat_answer_ended(turn, nexus_workbench::chat_queue::Outcome::Complete, cx);
            }
            Event::AnswerFailed { turn, error } if self.chat_turns.asking == Some(turn) => {
                self.chat_turns.asking = None;
                // A missing key: the answer is asked again once the key lands (`no_key.rs`).
                self.hold_chat_for_key(&error, cx);
                // A refusal can change what Nexus pays: the notice over the composer reads it again.
                if let Some(account) = self.account_gateway() {
                    account.load_pays();
                }
                self.edit_not_sent(turn, window, cx);
                self.measure_answered(turn, false, window, cx);
                self.chat_answer_ended(turn, nexus_workbench::chat_queue::Outcome::Failed, cx);
            }
            Event::Suggested { session, suggestion } => {
                // Only for the chat still open, and only while nothing is asked or typed.
                if self.open_chat.is(&session) && self.chat_turns.asking.is_none() {
                    self.suggestion = Some(suggestion.into());
                }
            }
            Event::Dictation { id, event } => self.on_dictation(id, event, window, cx),
            Event::Searched { seq, results } if seq & sidebar_filter::SEQ_BIT != 0 => {
                self.filter_searched(seq, results, cx)
            }
            Event::Searched { seq, results } => self.palette_searched(seq, results, cx),
            Event::Framed(Ok(frame)) => {
                crate::measure::page_mark("framed");
                // The panel takes the Library row it came from, for its ⋯; a page refused here clears it. A page whose
                // scope the person left meanwhile waits there (`artifact_slots.rs`).
                self.page_framed(frame, window, cx);
                self.library_opening = None;
            }
            Event::Framed(Err(error)) => {
                self.artifact_failed();
                self.page_opening = None;
                self.page_opening_auto = false;
                let note: SharedString = format!("The artifact did not open: {error}").into();
                if self.library_opening.take().is_some() {
                    if !self.library_open_failed(note.clone()) {
                        self.library.note = Some(note);
                    }
                } else {
                    self.composer.edit(cx, |composer, _| composer.note = Some(note));
                }
            }
            Event::Library(lists) => {
                self.library_loaded(lists);
                self.share_pending_card(window, cx);
            }
            Event::ChatText(Ok(chat)) => self.chat_text_arrived(chat, cx),
            Event::ChatText(Err(error)) => {
                self.artifact_failed();
                self.library_opening = None;
                let note: SharedString = format!("The chat did not open: {error}").into();
                if !self.library_open_failed(note.clone()) {
                    self.library.note = Some(note);
                }
            }
            Event::Catalog(models) => self.models_page.models = Some(models),
            Event::Spend(spend) => {
                if let Some(spend) = spend {
                    self.org_scope.entity.update(cx, |scope, cx| scope.set_spend(spend, cx));
                }
            }
            Event::OwnBudget(own) => {
                if let Some(own) = own {
                    self.org_scope
                        .entity
                        .update(cx, |scope, cx| scope.set_own_budget(own, cx));
                }
            }
            Event::FreeStartMax(cap) => self.free_start_max = cap,
            // A failed refresh keeps a list already read.
            Event::Providers(Err(_)) if matches!(self.models_page.providers, Some(Ok(_))) => {}
            Event::Providers(providers) => self.models_page.providers = Some(providers),
            Event::NotificationSettings(channels) => self.channels_loaded(channels, cx),
            Event::MonthReport(report) => self.settings.month_report.read(report),
            Event::MonthReportSaved(report) => self.month_report_saved(report, cx),
            Event::Tokens(tokens) => self.tokens_loaded(tokens),
            Event::TokenCreated(made) => self.token_created(made, window, cx),
            Event::Created { .. }
            | Event::Asked { .. }
            | Event::Delta { .. }
            | Event::WritingPage { .. }
            | Event::SearchingWeb { .. }
            | Event::Answered { .. }
            | Event::AnswerFailed { .. } => {}
        }
        if streamed {
            self.notify_main(cx);
            return;
        }
        self.update_code_blocker();
        self.sync_tray(cx);
        cx.notify();
    }

    /// Read `events` from the backend and handle each on the UI thread, until the backend or this view goes.
    fn listen(events: UnboundedReceiver<Event>, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let mut events = events;
            while let Some(event) = events.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.handle(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    pub(crate) fn discard_private_terminals(&mut self, cx: &mut Context<Self>) {
        self.revoke_gateway_chat();
        self.gateway_account_authority = None;
        self.pending_account_authority = None;
        if self.terminal_identity.is_some() {
            self.clear_navigation();
        }
        self.side.clear_files(false, cx);
        self.side.clear_commands(false, cx);
        self.side.clear_browsers(cx);
        self.side.clear_side_chats(cx);
        self.side.clear_private_terminals();
        self.terminal_identity = None;
    }

    /// Called after native closure, while the registry still owns this Workspace.
    pub(crate) fn retain_primary_terminals(&mut self, cx: &mut Context<Self>) -> Option<RetainedPrimary> {
        let identity = self.terminal_identity.clone()?;
        if !matches!(self.auth, Auth::SignedIn)
            || !identity.matches_credential(self.gateway.url(), self.gateway.marker().as_deref())
        {
            return None;
        }
        let execution = self.retain_gateway_chat(cx);
        let navigation = self.retain_navigation();
        Some(RetainedPrimary {
            identity,
            execution,
            navigation,
            new_code: matches!(self.view, View::NewCode).then(|| RetainedNewCode {
                project: self.code_form.project.clone(),
                source: self
                    .code_form
                    .project
                    .as_ref()
                    .and_then(|id| self.route_source(&Place::Code(id.clone()))),
                plain: self.code_form.plain,
                cloud: self.cloud_ui.on,
            }),
            terminals: self.retain_private_terminals(cx),
        })
    }

    fn restore_primary_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(identity) = self.terminal_identity.as_ref() else {
            return false;
        };
        let Some(saved) = crate::windows::take_primary_terminals(window.window_handle().window_id(), identity, cx)
        else {
            return false;
        };
        self.apply_primary_retained(saved, window, cx)
    }

    /// Forget what was read from the signed-in Gateway: the account, the chats, the Inbox and the Code sessions shown.
    fn clear_session(&mut self, cx: &mut Context<Self>) {
        browser_detach::identity_changed(None, cx);
        files_detach::identity_changed(None, cx);
        commands_detach::identity_changed(None, cx);
        self.browser_return = None;
        self.files_return = None;
        self.commands_return = None;
        self.discard_private_terminals(cx);
        self.clear_navigation();
        self.settings.shell.positions.clear();
        self.leave_org(cx);
        // The mode and the Gateway's projects (`models/projects_mode.rs`).
        self.org_scope.projects_mode.update(cx, |mode, _| mode.forget());
        self.code_state.diff_comments.clear();
        self.replies.clear();
        self.forget_assistant();
        // The pick and the list belong to the account that is gone: a sign-in as someone else, or on another Gateway,
        // starts from none.
        self.cloud_ui.reset_repos();
        self.overlay.close_person_menu();
        self.code_list.cancel();
        self.code_scope = None;
        self.code_state.gateway_tree = Default::default();
        self.code_list.loaded = false;
        self.code_list.error = None;
        self.code = None;
        self.set_view(View::Chat, cx);
        self.models.clear();
        self.model = None;
        self.reset_chat(cx);
    }

    /// Who pays and what was spent belong to one organization: another one reads its own.
    pub(super) fn forget_org_pays(&mut self, cx: &mut Context<Self>) {
        self.org_scope.entity.update(cx, |scope, cx| scope.forget_pays(cx));
        self.code_form.access = None;
    }

    /// The account is another organization's: forget the old one's payer and spend, then read the new one's.
    fn org_pays_changed(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        self.forget_org_pays(cx);
        account_gateway.load_pays();
        if let Some(runner) = &self.runner {
            runner.load_access();
        }
    }

    /// Settings' Gateway switch, with no restart (the Nexus app's `switch_gateway`): save `url` as the Gateway, keeping
    /// this one's organization for a switch back, then a new client for `url` signs in with its keychain entry, if
    /// any. Agents this build runs start through `url` from now on.
    pub(super) fn switch_gateway(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if crate::managed::locked_gateway(crate::managed::policy()).is_some() {
            return Err(crate::managed::GATEWAY_LOCKED.into());
        }
        let from = self.gateway.url().to_string();
        let target = nexus_desktop_core::settings::gateway_address(url)?;
        if target == from {
            return Ok(());
        }
        let restore = !self.is_local();
        // Store this before changing the launch address, so an interrupted switch can't restore the new
        // Gateway's saved account on restart.
        if !restore || crate::paths::gateway_restore_suppressed(&target) {
            crate::paths::set_gateway_restore_suppressed(&target, !restore)?;
        }
        let signed_in = matches!(self.auth, Auth::SignedIn);
        let (_, url) = crate::desktop_settings::update(|settings| {
            crate::desktop_settings::switch_gateway(settings, &from, signed_in, url)
        })?;
        // A Gateway picked at sign-in on an internal build is read first at launch (`sign_in.rs`): keep it in step.
        if crate::paths::app_gateway_url().is_some() {
            crate::paths::save_app_gateway_url(&url);
        }
        let (gateway, events) = self.gateway.choose_gateway(&url, restore);
        // The other windows move to it too (`windows.rs`).
        crate::windows::gateway_switched(cx, window.window_handle().window_id(), gateway.clone(), restore);
        if let Some(runner) = &self.runner {
            runner.set_gateway(&url, gateway.session_client());
        }
        self.follow_gateway(gateway, events, window, cx, restore);
        Ok(())
    }

    /// Move to `gateway`, after a Gateway switch here or in another window: forget what the last one showed, and sign
    /// in with the new one's keychain entry, if any.
    pub(crate) fn follow_gateway(
        &mut self,
        gateway: Arc<dyn Backend>,
        events: UnboundedReceiver<Event>,
        window: &mut Window,
        cx: &mut Context<Self>,
        restore: bool,
    ) {
        self.clear_account_services();
        self.machine_source.set_gateway(gateway.url());
        crate::updates::session(gateway.url(), None);
        self.leave_draft_identity(window, cx);
        self.gateway = gateway_access::GatewayAccess::new(gateway);
        self._events = Self::listen(events, window, cx);
        if self.is_local() {
            self.sync_local_servers();
        }
        if !self.is_local() {
            self.auth = Auth::Restoring;
            self.clear_session(cx);
        }
        if restore {
            self.gateway.restore_saved_sign_in();
        } else if !self.is_local() {
            self.handle(Event::SignedOut, window, cx);
        } else if let View::Settings(section) = self.view {
            self.settings.shell.views.clear();
            self.open_settings(section, window, cx);
        }
        cx.notify();
    }

    fn clear_account_services(&self) {
        gateway_access::AccountGateway::clear_workspace_services();
        self.machine_source.set_account_client(None);
        if self.byo_entry() {
            self.machine_source.sync(&Default::default());
        }
    }

    fn sync_local_servers(&self) {
        #[cfg(test)]
        if self.local_mode.isolated {
            return;
        }
        self.machine_source.sync_device(&crate::desktop_settings::load());
    }

    /// The Nexus app's settings were saved here: the Code sessions this build runs use the new folders and prefix.
    fn settings_saved(&mut self, settings: &nexus_desktop_core::settings::Settings) {
        crate::keep_awake::configure(settings);
        self.agent = nexus_desktop_core::agent::configured(
            settings.agents_api_url.as_deref(),
            &crate::gateway::app_gateway_url(),
        );
        if let Some(account) = self.account_gateway() {
            account.sync_machines(&self.machine_source, settings);
        } else if self.is_local() {
            self.machine_source.sync_device(settings);
        } else if !self.local_mode.opt_in.enabled() {
            self.machine_source.sync(settings);
        }
        if let Some(runner) = &self.runner {
            runner.apply_settings(settings);
        }
    }

    /// Open the Code sessions store for this Gateway and `org`, as the Nexus app scopes them (`<gateway>|<org>`).
    /// This build runs the sessions when the Nexus app does not (`code_run.rs`); else it only reads them.
    fn open_code_store(&mut self, org: &str, window: &mut Window, cx: &mut Context<Self>) {
        let scope = format!("{}|{}", self.gateway.url(), org);
        self.open_code_scope(scope.into(), window, cx);
    }

    fn open_code_scope(
        &mut self,
        scope: nexus_workbench::session_scope::SessionScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.code_scope.as_deref() != Some(scope.as_str()) {
            self.side.clear_side_chats(cx);
            // Another scope's lists wait for their first read (`sidebar_loading`); the same scope opened again keeps
            // its rows on screen while they are read again.
            self.code_list.loaded = false;
        }
        if let View::Code(view) = &mut self.view {
            view.reading = None;
            view.read_again = false;
        }
        self.code_list.cancel();
        self.code_scope = Some(scope.as_str().to_owned());
        self.code_state.gateway_tree.for_scope(scope.as_str());
        inbox_marks::ensure(self.session_notice_scope(cx).as_deref(), cx);
        self.load_diff_comments(cx);
        match &self.runner {
            Some(runner) => runner.set_scope(scope.as_str()),
            None => self.try_run_code(window, cx),
        }
        if self.runner.is_none()
            && let Some(data) = crate::paths::data_dir()
        {
            cx.background_spawn(async move { crate::local_store::migrate(&data) })
                .detach();
        }
        match CodeStore::open(scope) {
            Ok(mut store) => {
                if self.byo_entry()
                    && matches!(self.auth, Auth::SignedIn)
                    && let Some(store) = &mut store
                {
                    store.include_local();
                }
                self.code = store;
                self.code_list.error = None;
            }
            Err(error) => {
                self.code = None;
                self.code_list.error = Some(format!("Could not read Code sessions: {error}").into());
            }
        }
        self.refresh_code(cx);
    }

    /// Try the store's lock once, and run the Code sessions here when it is taken.
    fn try_run_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.code_scope.clone() else {
            return;
        };
        // Isolated view tests supply their snapshots; never run a native file watcher on their scheduler.
        #[cfg(test)]
        if self.byo_entry() && self.local_mode.isolated {
            return;
        }
        // The runner another window, or a closed one, holds (`windows.rs`), else the store's lock.
        let (result, started) =
            match crate::windows::runner(cx, self.gateway.url(), &scope, self.gateway.runner_sign_in()) {
                Ok(runner) => (Ok(()), Some(runner)),
                Err(refused) => (Err(refused), None),
            };
        self.owner = self.owner.tried(result, std::time::Instant::now());
        let Some(runner) = started else {
            // Read only: the agents' models still come from this computer, so the chips name them.
            if self.code_agents.is_empty() {
                let agents = crate::code_run::read_agents();
                cx.spawn(async move |this, cx| {
                    if let Ok(agents) = agents.await {
                        let _ = this.update(cx, |this, cx| {
                            if this.code_agents.is_empty() {
                                this.code_agents = agents;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            return;
        };
        self.runner = Some(runner);
        self._take_over = None;
        // Cloud machines and organization notifications only run for an account.
        if let Some(account) = self.account_gateway() {
            account.update_workspace_services(true);
        }
        read_only::took_over(window, cx);
    }

    /// Another window started the runner (`windows.rs`): this one runs the sessions too, no longer read-only.
    pub(crate) fn adopt_runner(&mut self, runner: Rc<CodeRunner>, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner.is_some() {
            return;
        }
        if let Some(scope) = &self.code_scope {
            runner.set_scope(scope);
        }
        self.owner = self.owner.tried(Ok(()), std::time::Instant::now());
        self.runner = Some(runner);
        self._take_over = None;
        if let Some(account) = self.account_gateway() {
            account.update_workspace_services(true);
        }
        read_only::took_over(window, cx);
        if let Some(scope) = self.code_scope.clone() {
            self.open_code_scope(scope.into(), window, cx);
        }
        cx.notify();
    }

    /// Whether this window waits for `event`, a reply to what it asked (`windows::Reach::Waiting`): a session it is
    /// starting, or a clone it runs.
    pub(crate) fn waits_for(&self, event: &CodeEvent, cx: &App) -> bool {
        match event {
            // The window that started it, by its draft view: not every window that waits on a start.
            CodeEvent::Created { draft, .. } | CodeEvent::StartFailed { draft, .. } => {
                self.code_form.starting.as_ref() == Some(draft)
                    || self.local_mode.starts.contains_key(draft)
                    || matches!(&self.view, View::Code(view) if view.is_draft() && view.id == *draft)
            }
            CodeEvent::Cloned(_) => self.cloning(cx),
            _ => false,
        }
    }

    /// "Take over": the person quits the Nexus app, and this build tries the lock until it is free or the wait ends.
    /// The Nexus app is never stopped from here (`owner.rs`).
    pub(super) fn take_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.owner = self.owner.take_over(std::time::Instant::now());
        if !self.owner.polling() {
            return;
        }
        self._take_over = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::owner::POLL).await;
                let polling = this.update_in(cx, |this, window, cx| {
                    this.try_run_code(window, cx);
                    if this.runner.is_some()
                        && let Some(scope) = this.code_scope.clone()
                    {
                        // The store may not have existed while the Nexus app never wrote it: open it now.
                        this.open_code_scope(scope.into(), window, cx);
                        if let Some(runner) = &this.runner {
                            runner.load_access();
                        }
                    }
                    cx.notify();
                    this.owner.polling()
                });
                if !matches!(polling, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// The open session's answer streamed further (`stream.rs`): draw it, keeping the end in view when it was.
    pub(super) fn sync_stream(&mut self, cx: &mut Context<Self>) {
        if let Some(chat) = self.open_side_chat() {
            chat.update(cx, |chat, cx| chat.sync_stream(cx));
        }
        if self.stream_changed(cx) {
            self.notify_code_view(cx);
        }
    }

    fn stream_changed(&mut self, cx: &mut Context<Self>) -> bool {
        let View::Code(view) = &mut self.view else {
            return false;
        };
        // The transcript's list follows its own end (`FollowMode::Tail`) when the tail item is measured again.
        let text = crate::stream::text(&view.id);
        // What the running sub-agents are still writing, drawn at the end of their open rows.
        let running: Vec<String> = view
            .agents
            .iter()
            .filter(|(_, at)| at.running)
            .map(|(call, _)| call.clone())
            .collect();
        let drafts = crate::stream::agent_texts(&view.id, running.iter().map(String::as_str));
        let agents = view.stream_agents(drafts);
        view.stream(text, cx) | agents
    }

    /// The servers changed (`machines.rs`): their status, projects or a followed session's events.
    fn machines_changed(&mut self, cx: &mut Context<Self>) {
        let machines = self.machine_source.clone();
        self.servers = machines.servers();
        self.sidebar.edit(cx, |_, cx| cx.notify());
        self.cloud_machines = machines.cloud();
        self.settle_wakes();
        self.cloud_panel_follow(cx);
        self.refresh_code(cx);
        cx.notify();
    }

    /// The window got the focus: what the unfocused polls skipped, read now.
    fn activated(&mut self, cx: &mut Context<Self>) {
        if self.runner.is_none() {
            self.refresh_code(cx);
        }
        if let Some(account) = self.account_gateway() {
            account.load_inbox();
            if matches!(self.view, View::Inbox) {
                self.reload_inbox();
            }
        }
    }

    /// Read the projects again, this computer's then each server's, and the open Code session when it moved.
    fn refresh_code(&mut self, cx: &mut Context<Self>) {
        let _span = crate::watchdog::span("Workspace::refresh_code");
        self.update_code_blocker();
        self.refresh_code_overview(cx);
        self.read_code_transcript(cx);
        if self.stream_changed(cx) {
            cx.notify();
        }
        self.sync_working();
    }

    fn repick_project_after_overview(&mut self) {
        // A failed/partial discovery must not turn the retained project's route into Home.
        if !self.side.restoring_route() {
            self.repick_new_code_project();
        }
    }

    /// Files Gateway's rows into the projects on screen. A read that started before the Code store's scope moved
    /// never lands: its rows belong to another organization.
    fn gateway_tree_answered(
        &mut self,
        scope: &Option<String>,
        sessions: Option<Vec<nexus_client::sessions::Session>>,
        cx: &mut Context<Self>,
    ) {
        if &self.code_scope != scope {
            return;
        }
        self.code_state.gateway_tree.answered(sessions);
        let mut projects = std::mem::take(&mut self.projects);
        self.code_state.gateway_tree.nest(&mut projects);
        self.projects = projects;
        cx.notify();
    }

    /// All refresh triggers share this worker: open, Stop, agent events, focus and archive navigation.
    fn refresh_code_overview(&mut self, cx: &mut Context<Self>) {
        if !self.code_list.begin() {
            return;
        }
        let scope = self.code_scope.clone();
        let local = self.code.as_ref().map(CodeStore::reader);
        let opening_error = if local.is_none() {
            self.code_list.error.as_ref().map(ToString::to_string)
        } else {
            None
        };
        // A new background service can create its database after the first scope open. Try again when the
        // service reports a connection or a store change, even when the runner was already available.
        let pending_reader = if local.is_none() {
            scope
                .clone()
                .zip(self.runner.as_ref().map(|runner| runner.store_source().0))
        } else {
            None
        };
        let include_local = self.byo_entry() && matches!(self.auth, Auth::SignedIn);
        let machines = self.machine_source.clone();
        let only_local = self.is_local();
        // Gateway's sessions are read beside the servers' rows, at most once per READ_EVERY and only with an account:
        // a signed-out window keeps the window for the read it can make. The list never waits for them.
        let tree_gateway = (!only_local).then(|| self.account_gateway()).flatten();
        let tree_read = tree_gateway
            .filter(|_| self.code_state.gateway_tree.due(std::time::Instant::now()))
            .map(|gateway| {
                let answer = gateway.query(nexus_client::agent_routes::CLOUD_SESSIONS.into());
                let deadline = cx.background_executor().timer(crate::code::cloud_children::READ_WITHIN);
                async move {
                    match futures::future::select(Box::pin(answer), Box::pin(deadline)).await {
                        futures::future::Either::Left((Ok(answer), _)) => Some(nexus_client::sessions::rows(&answer)),
                        _ => None,
                    }
                }
            });
        let read = cx.background_executor().spawn(async move {
            let mut opening_error = opening_error;
            let mut reopened = None;
            if let Some((scope, data)) = pending_reader {
                match CodeStore::open_in(&data, scope) {
                    Ok(Some(mut store)) => {
                        if include_local {
                            store.include_local();
                        }
                        reopened = Some(store);
                    }
                    Ok(None) => {}
                    Err(error) => opening_error = Some(error),
                }
            }
            let local = local.or_else(|| reopened.as_ref().map(CodeStore::reader));
            let (projects, archived, archived_projects, children) = match local {
                Some(reader) => {
                    let (projects, archived) = reader.overview();
                    (projects, archived, reader.archived_projects(), reader.cloud_children())
                }
                None => match opening_error {
                    Some(error) => (Err(error), Ok(Vec::new()), Ok(Vec::new()), Vec::new()),
                    None => (Ok(Vec::new()), Ok(Vec::new()), Ok(Vec::new()), Vec::new()),
                },
            };
            let (mut projects, local_error) =
                code_recovery::with_remote(projects, if only_local { Vec::new() } else { machines.projects() });
            // A cloud child sits in its local parent's tree, not in a cloud project of its own.
            crate::code::cloud_children::adopt(&mut projects, &children, &machines.cloud());
            // One order for this computer's, the servers' and the cloud's projects; activity never moves one.
            projects.sort_by(crate::code::project_order);
            let archived = archived.map(|mut archived| {
                if !only_local {
                    archived.extend(machines.archived_sessions());
                }
                archived.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                archived
            });
            (projects, archived, archived_projects, local_error, reopened)
        });
        // Its own task: the session list on screen does not wait for it, and it files the projects when it lands.
        if let Some(tree_read) = tree_read {
            let scope = scope.clone();
            cx.spawn(async move |this, cx| {
                let sessions = tree_read.await;
                let _ = this.update(cx, |this, cx| this.gateway_tree_answered(&scope, sessions, cx));
            })
            .detach();
        }
        self.code_list.started(cx.spawn(async move |this, cx| {
            let (projects, archived, archived_projects, local_error, reopened) = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                // The running read has ended, so nothing below can owe another one: read the ask once here.
                let again = this.code_list.landed();
                // The tree Gateway last answered files the new list too, so a refresh between two reads keeps it.
                let mut projects = projects;
                this.code_state.gateway_tree.nest(&mut projects);
                this.projects = projects;
                // A session started from a section's "+" shows there from its first listing (`sidebar_sections.rs`).
                this.claim_section_starts();
                // A folder added or a remote changed: its link to a Gateway project follows (`org_scope.rs`), and
                // the import offer looks again at what could join.
                this.link_project_folders(cx);
                this.read_linked_for_offer(cx);
                this.code_list.error = local_error.map(Into::into);
                // A project can be selected after this read started. Let the queued read validate that selection.
                if !again {
                    this.repick_project_after_overview();
                }
                if let Some(store) = reopened {
                    this.code = Some(store);
                    this.read_code_transcript(cx);
                }
                if let Ok(archived) = archived {
                    this.code_list.archived = archived;
                }
                if let Ok(archived_projects) = archived_projects {
                    this.code_list.archived_projects = archived_projects;
                }
                // A leaving row's slot goes once its session is gone from the lists, or is archived or settled as
                // asked: it has folded already (`row_exit.rs`).
                let listed: HashMap<String, (bool, bool)> = this
                    .projects
                    .iter()
                    .flat_map(|project| &project.sessions)
                    .chain(&this.code_list.archived)
                    .map(|session| (session.id.clone(), (session.archived, session.settled)))
                    .collect();
                let reduced = cx.reduce_motion();
                this.sidebar.edit(cx, |sidebar, cx| {
                    sidebar.row_exits.forget(
                        |id, leave| {
                            listed
                                .get(id)
                                .is_some_and(|&(archived, settled)| leave.still_there(archived, settled))
                        },
                        std::time::Instant::now(),
                        reduced,
                    );
                    cx.notify();
                });
                this.note_seen(cx);
                this.note_inbox_completion_seen(cx);
                if let View::Code(view) = &this.view
                    && !view.is_draft()
                    && let Some(title) = this.session_by_id(&view.id).map(|session| session.title.clone())
                {
                    this.open_chat.set_title(title.into());
                }
                this.sync_working();
                if again {
                    this.refresh_code_overview(cx);
                }
                cx.notify();
            });
        }));
    }

    /// Read and reduce the event log away from the UI thread. Changes during a read coalesce into one follow-up.
    fn read_code_transcript(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        if view.is_draft() {
            return;
        }
        if view.reading.is_some() {
            view.read_again = true;
            return;
        }
        let id = view.id.clone();
        let scope = self.code_scope.clone();
        let machines = self.machine_source.clone();
        let machine = machines.machine_of(&id);
        // This computer's dev servers, or a server's through an SSH forward (`auto_preview.rs`); not a cloud machine's.
        let local_preview = machine.as_deref().is_none_or(|machine| machines.is_server(machine));
        let local = self.code.as_ref().map(CodeStore::reader);
        let last_seq = view.last_seq;
        let loaded = view.loaded;
        let start = view.start;
        let older = std::mem::take(&mut view.older);
        let read = cx.background_executor().spawn(async move {
            match machine {
                Some(machine) => machines
                    .transcript(&machine, &id, older)
                    .map(|answer| answer.map(|read| (Some(read), machines.commands(&machine, &id)))),
                None => local.map(|reader| {
                    if !older && loaded && last_seq > 0 && !reader.has_events_after(&id, last_seq) {
                        Ok((None, None))
                    } else {
                        reader
                            .transcript(&id, start, older)
                            .map(|read| (Some(read), reader.commands(&id)))
                    }
                }),
            }
        });
        view.reading = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                this.land_code_transcript(result, local_preview, cx);
                // The working line's clock, as the read left the session (`code_view.rs`).
                this.sync_working();
            });
        }));
    }

    /// The open session's transcript read landed. What it changes shows in the Code view: it draws again, and not
    /// the views that observe the Workspace. A page or a preview it opens is the Workspace's.
    pub(super) fn land_code_transcript(
        &mut self,
        result: Option<Result<(Option<crate::code::Transcript>, Option<Vec<String>>), String>>,
        local_preview: bool,
        cx: &mut Context<Self>,
    ) {
        let View::Code(view) = &mut self.view else { return };
        // The task belongs to this view. Replacing the view drops it and cancels this callback.
        view.reading = None;
        let again = std::mem::take(&mut view.read_again);
        let cloud_session = self
            .cloud_machines
            .iter()
            .any(|machine| machine.info.session_id.as_deref() == Some(view.id.as_str()));
        let mut preview = None;
        match result {
            Some(Ok((Some(read), commands)))
                if !view.loaded || (read.last, read.start) != (view.last_seq, view.start) =>
            {
                if local_preview {
                    preview = view
                        .auto_browser
                        .observe(&read.signals, read.last)
                        .map(|offer| (view.id.clone(), offer));
                }
                view.commands = commands;
                view.set(read, cx);
                // A spoken turn waits for the agent's turn to end (`session_voice.rs`).
                self.code_state.voice.follow(&view.id, &view.blocks, cx);
                self.note_inbox_completion_seen(cx);
            }
            Some(Err(_)) if view.pending.is_some() || cloud_session => {}
            Some(Err(error)) => view.error = Some(error.into()),
            _ => {}
        }
        let offered = self.auto_open_code_page(cx);
        self.load_answer_files(cx);
        let previewed = preview.is_some();
        if let Some((thread, offer)) = preview {
            self.check_preview(thread, offer, cx);
        }
        self.stream_changed(cx);
        if again {
            self.read_code_transcript(cx);
        }
        // A session key that waited on an older page finishes its move (`code_nav.rs`).
        self.move_code(code_view::CodeView::nav_landed, cx);
        if offered || previewed {
            cx.notify();
        } else {
            self.notify_code_view(cx);
            // The read also brings the title bar's turn cost, cache clock and commands (`title_bar.rs`).
            self.notify_title(cx);
        }
    }

    /// What this build's Code sessions report: read the store again, open a new session, or show a problem.
    pub(crate) fn on_code_events(&mut self, events: Vec<CodeEvent>, window: &mut Window, cx: &mut Context<Self>) {
        let _span = crate::watchdog::span("Workspace::on_code_events");
        // Streamed text alone: the open view draws it, and nothing is read again (`stream.rs`).
        if events.iter().all(|event| matches!(event, CodeEvent::Streamed)) {
            self.sync_stream(cx);
            return;
        }
        for event in events {
            match event {
                CodeEvent::Changed | CodeEvent::Streamed => {}
                CodeEvent::TurnEnded(id) => self.update_followed_share(&id, cx),
                // The draft view takes the session's id in place; with it closed, the session only joins the list.
                CodeEvent::Created { draft, id } => {
                    if self.local_mode.starts.remove(&draft).is_some() {
                        self.record_first_local_turn();
                    }
                    self.release_pending_first_provider(&draft, cx);
                    if self.code_form.starting.as_ref() == Some(&draft) {
                        self.code_form.starting = None;
                        if let Some(start) = self.cloud_ui.starting.take() {
                            self.place_project_start(&start);
                        }
                        self.clear_first_provider(cx);
                        // Started from a sidebar project with no repository: the session is filed there.
                        self.file_new_chat(&id);
                    }
                    // Started from a section's "+": it goes in that section, even with New session opened again since.
                    self.file_section_start(&draft, &id);
                    if self.pending_created(&draft, &id, cx) {
                        self.rename_draft(&draft, &id, cx);
                    }
                    self.refresh_code(cx);
                }
                // A project added from the sidebar or the project menu opens a new session in it.
                CodeEvent::ProjectAdded {
                    id, scope, generation, ..
                } => {
                    if self.project_scope_ready(cx)
                        && self.code_scope.as_deref() == Some(scope.as_str())
                        && self
                            .runner
                            .as_ref()
                            .is_some_and(|runner| runner.owns_project_result(&scope, generation))
                    {
                        self.open_new_code_in(id, window, cx);
                    } else {
                        self.project_add_refused("The project was added, but the active workspace changed.", cx);
                    }
                }
                CodeEvent::ProjectAddFailed { error, .. } => self.show_project_add_failure(&error, cx),
                CodeEvent::Cloned(cloned) => self.cloned(cloned, window, cx),
                CodeEvent::Agents(agents) => {
                    self.code_agents = agents;
                    self.refresh_auto_route(cx);
                }
                // Read with the sign-in it names: another organization's answer, landing after a switch, is dropped.
                CodeEvent::Access { credential, access } => {
                    if credential.is_some() && credential == self.gateway.marker() {
                        self.code_form.access = Some(access);
                        self.refresh_auto_route(cx);
                        self.plans_access_read(window, cx);
                        // A key that landed sends the message held for it.
                        self.key_check(window, cx);
                    }
                }
                CodeEvent::Unsent {
                    thread_id,
                    text,
                    attachments,
                    error,
                } => {
                    self.code_state.voice.unsent(&thread_id, cx);
                    self.unsent(&thread_id, text, attachments, error, window, cx)
                }
                CodeEvent::StartFailed { draft, error } => {
                    // Another window's start, or one already answered, is not this one's.
                    let ours = self.code_form.starting.as_ref() == Some(&draft);
                    if ours && (self.cloud_ui.starting.is_some() || self.start_upload_unsettled()) {
                        self.fail_start_upload(window, cx);
                    }
                    let start = if ours {
                        self.code_form.starting = None;
                        self.cloud_ui.starting.take()
                    } else {
                        None
                    };
                    let provider_start = self.local_mode.starts.remove(&draft).flatten();
                    self.release_pending_first_provider(&draft, cx);
                    if ours
                        && self.is_local()
                        && matches!(&self.view, View::Code(view) if view.id == draft
                            && view.pending.as_ref().is_some_and(|pending| pending.new.provider.is_some()))
                    {
                        self.edit_pending(window, cx);
                        self.code_form.require_provider_reselection(error);
                        self.load_local_provider_choices(cx);
                        continue;
                    }
                    if let Some(start) = provider_start {
                        self.sync_draft(window, cx);
                        self.restore_submitted_draft(start.submission, None, window, cx);
                        self.local_mode.failed_provider_drafts.insert(start.project, error);
                        continue;
                    }
                    // Gateway refused a project start: back to this computer, message kept (`cloud_default.rs`).
                    let refused = start
                        .as_ref()
                        .and_then(|start| start.project.as_ref())
                        .and_then(crate::cloud::project_start::ProjectRun::take_refused);
                    if ours && let Some(line) = refused {
                        self.project_start_refused(&draft, start, line, window, cx);
                        continue;
                    }
                    if self.pending_failed(&draft, &error) {
                        self.start_waits_for_sign_in(&draft, &error, cx);
                    } else {
                        // Its view is closed (another session is open): its messages are not lost with it.
                        match start {
                            Some(start) => {
                                self.keep_failed_start(&start, window, cx);
                                self.composer.set_note(
                                    Some(format!("{error} Your messages are kept in New session.").into()),
                                    cx,
                                );
                            }
                            None => self.composer.set_note(Some(error.into()), cx),
                        }
                    }
                }
                // Another command's failure (approve, stop, rename, the agents' list): a note. A start goes on.
                CodeEvent::Failed(error) => {
                    // A queued chip's Send now or take back that failed can be pressed again.
                    if let View::Code(view) = &mut self.view {
                        view.dock.acting.clear();
                    }
                    self.composer.edit(cx, |composer, _| composer.note = Some(error.into()));
                }
            }
        }
        self.refresh_code(cx);
        // A request for a secret opened or closed (`secret_card.rs`); a consent prompt shows at the next draw.
        self.follow_secret_request(window, cx);
        cx.notify();
    }

    /// A Code session's notification was clicked (`notify.rs`): open its session, or its pull request page for a
    /// pull request change.
    pub fn open_notified(&mut self, thread_id: &str, pull: bool, window: &mut Window, cx: &mut Context<Self>) {
        if pull {
            self.open_pull(thread_id, window, cx);
        } else {
            self.open_code(thread_id, window, cx);
        }
        cx.notify();
    }

    /// Open cloud session `id` from its sidebar row. A sleeping machine stays asleep: it wakes when the person types
    /// or sends there (`cloud_view.rs`).
    pub(super) fn open_cloud_session(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_code(id, window, cx);
    }

    fn open_code(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        if !self.journal.restoring {
            self.browser_return = None;
            self.files_return = None;
            self.commands_return = None;
            self.reopen_commands(id, cx);
        }
        let _span = crate::watchdog::span("Workspace::open_code");
        if matches!(&self.view, View::Code(open) if open.id == id) {
            return;
        }
        self.visit(Place::Code(id.to_string()), cx);
        self.reset_chat(cx);
        // A cloud session not read yet (its machine sleeps) is known by the title Gateway keeps.
        let title: SharedString = self
            .session_by_id(id)
            .map(|session| session.title.clone())
            .or_else(|| {
                self.cloud_machine_of_session(id)
                    .and_then(|machine| machine.info.title.clone())
            })
            .filter(|title| !title.is_empty())
            .map(Into::into)
            .unwrap_or_else(|| "Code session".into());
        self.open_chat.set_title(title);
        let view = View::Code(CodeView::new(id.to_string(), window, cx));
        self.set_view(view, cx);
        self.load_diff_comments(cx);
        self.sync_draft(window, cx);
        // The session opens ready for typing, as a chat does.
        self.focus_composer(window, cx);
        self.refresh_code(cx);
        cx.notify();
    }

    /// Open a page of Nexus UI for this organization in the browser (`<ui>/app/<org>/<path>`): the places this build
    /// does not draw yet.
    /// Account pages can only be constructed for the signed-in organization.
    pub(super) fn page_ctx(&self, cx: &mut Context<Self>) -> Option<crate::pages::Ctx> {
        let gateway = self.account_gateway()?;
        let account = self.org_scope.account(cx)?.clone();
        let this = cx.entity().downgrade();
        Some(crate::pages::Ctx {
            device: self.device_page_ctx(cx),
            gateway,
            org: account.org.clone(),
            org_name: account.org_name.clone(),
            email: account.email.clone(),
            fixer: self.fixer(cx),
            new_cloud_session: std::rc::Rc::new({
                let this = this.clone();
                move |window, cx| {
                    this.update(cx, |workspace, cx| {
                        workspace.open_new_code(window, cx);
                        workspace.pick_cloud(window, cx);
                    })
                    .ok();
                }
            }),
            team: std::rc::Rc::new({
                let this = this.clone();
                move |cx| {
                    this.upgrade()
                        .map(|workspace| workspace.read(cx).team_live(cx))
                        .unwrap_or_default()
                }
            }),
            watch: std::rc::Rc::new({
                let this = this.clone();
                move |person, window, cx| {
                    this.update(cx, |workspace, cx| {
                        workspace.open_team_sessions(Some(person), window, cx)
                    })
                    .ok();
                }
            }),
        })
    }

    pub(super) fn device_page_ctx(&self, cx: &mut Context<Self>) -> crate::pages::DeviceCtx {
        let this = cx.entity().downgrade();
        crate::pages::DeviceCtx {
            local_workspace: self.is_local(),
            settings_fields: self.settings.shell.fields.clone(),
            gateway_url: self.gateway.url().into(),
            navigate: std::rc::Rc::new({
                let this = this.clone();
                move |id, window, cx| {
                    this.update(cx, |workspace, cx| workspace.open_native(id, window, cx))
                        .ok();
                }
            }),
            navigate_settings: std::rc::Rc::new({
                let this = this.clone();
                move |path, window, cx| {
                    this.update(cx, |workspace, cx| {
                        if let Some((section, anchor)) = settings_registry::resolve_field(&path) {
                            workspace.open_settings_field(section, anchor, window, cx);
                        } else if let Some(section) = workspace.resolve_settings_section(&path) {
                            workspace.open_settings(section, window, cx);
                        } else {
                            workspace.open_in_browser(path.trim_start_matches('/'), cx);
                        }
                    })
                    .ok();
                }
            }),
            switch_gateway: std::rc::Rc::new({
                let this = this.clone();
                move |url, window, cx| {
                    this.update(cx, |workspace, cx| workspace.switch_gateway(&url, window, cx))
                        .unwrap_or_else(|_| Err("The window closed.".into()))
                }
            }),
            settings_saved: std::rc::Rc::new({
                let this = this.clone();
                move |settings, cx| {
                    this.update(cx, |workspace, _| workspace.settings_saved(settings)).ok();
                }
            }),
            restart_for_update: std::rc::Rc::new({
                let this = this.clone();
                move |cx| {
                    this.update(cx, |workspace, cx| workspace.restart_for_update(cx))
                        .unwrap_or_else(|_| Err("The window closed.".into()))
                }
            }),
            restart_for_service: std::rc::Rc::new({
                let this = this.clone();
                move |cx| {
                    this.update(cx, |workspace, cx| workspace.restart_for_service(cx))
                        .unwrap_or_else(|_| Err("The window closed.".into()))
                }
            }),
            new_code_session: std::rc::Rc::new({
                let this = this.clone();
                move |window, cx| {
                    this.update(cx, |workspace, cx| workspace.open_new_code(window, cx))
                        .ok();
                }
            }),
            code: std::rc::Rc::new(move |cx| {
                let Some(workspace) = this.upgrade() else {
                    return crate::pages::CodeAccess::default();
                };
                let workspace = workspace.read(cx);
                crate::pages::CodeAccess {
                    scope: workspace.code_scope.clone(),
                    schedules: workspace.runner.as_ref().map(|runner| runner.schedules()),
                    projects: workspace.runner.as_ref().map(|runner| runner.projects()),
                    note: workspace.owner.note(),
                    plans: workspace
                        .code_form
                        .access
                        .as_ref()
                        .is_some_and(|access| access.subscriptions),
                    outside: workspace.runner.as_ref().map(|runner| runner.outside()),
                    service: workspace.runner.as_ref().and_then(|runner| runner.service_status()),
                    device_key_changed: workspace.runner.as_ref().map(|runner| runner.device_key_changed()),
                }
            }),
        }
    }

    /// Settings › App's Restart to update: the app's (`windows::restart_for_update`), which the tray's row runs too.
    pub(super) fn restart_for_update(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.request_update_restart(cx)
    }

    /// Settings › App's Restart now, as the Nexus app's `service_restart`: refused while Code sessions run (here or in
    /// the background service). Turned off, the service stops first, with its agents (`CodeRunner::shutdown`). Then
    /// this app starts again and this copy quits.
    pub(super) fn restart_for_service(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        const RUNNING: &str = "Code sessions are still running. Finish or stop them, then restart.";
        if let Some(runner) = &self.runner {
            runner.reserve_update_restart().map_err(|_| RUNNING.to_string())?;
        }
        let exe = std::env::current_exe().map_err(|error| format!("Couldn't find this app: {error}."))?;
        if let Some(runner) = self.runner.take() {
            runner.shutdown();
        }
        std::process::Command::new(exe)
            .env(crate::services::config::RESTARTED, "1")
            .spawn()
            .map_err(|error| format!("Couldn't start Nexus again: {error}."))?;
        cx.quit();
        Ok(())
    }

    /// Open a page of `pages/`: a place, or a section of Settings. A page not drawn here opens in the browser.
    pub(super) fn open_native(&mut self, id: crate::pages::PageId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        if !id.is_place() || (self.is_local() && id == crate::pages::PageId::Usage) {
            self.open_settings(SettingsSection::Page(id), window, cx);
            return;
        }
        if id == crate::pages::PageId::Agent {
            self.open_agent(None, window, cx);
            return;
        }
        if id.is_assistant_view() {
            self.open_assistant_view(id, None, window, cx);
            return;
        }
        let built = match self.page_ctx(cx) {
            Some(ctx) if id.is_native() => crate::pages::build(id, ctx, window, cx),
            _ => None,
        };
        let Some(view) = built else {
            self.open_in_browser(id.web_path(), cx);
            return;
        };
        self.show_page(id, view, cx);
    }

    /// The Assistant's pane, on `conversation` when a notification's click names one. Without an agent API it is not
    /// there: the app goes to New session, as the Nexus app's `AgentGate` goes home. The page is kept while the
    /// account lasts (`assistant.rs`), so coming back shows the same thread.
    pub fn open_agent(&mut self, conversation: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let id = crate::pages::PageId::Agent;
        let page = if self.agent {
            self.assistant_page(conversation, window, cx)
        } else {
            None
        };
        match page {
            Some(page) => {
                // Back after an hour, today's brief is read again.
                page.update(cx, |page, cx| {
                    page.brief_on_return(window, cx);
                    page.focus_composer(window, cx);
                });
                self.show_page(id, page.into(), cx);
            }
            None => self.start_new_session(window, cx),
        }
    }

    /// Show a place of `pages/` in the main area.
    fn show_page(&mut self, id: crate::pages::PageId, view: AnyView, cx: &mut Context<Self>) {
        if !matches!(self.view, View::Page(open) if open == id) {
            self.visit(Place::Page(id), cx);
        }
        self.reset_chat(cx);
        self.native_page = Some((id, view));
        self.set_view(View::Page(id), cx);
        self.open_chat.set_title(id.label().into());
        cx.notify();
    }

    /// A clicked notification of the organization (`path_notices.rs`): its page, here when this build draws it, else
    /// Nexus UI's at `path` (`/app?next=…`, `/app/<org>/…`) in the browser.
    pub(crate) fn open_nexus_path(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        if let Some(target) = crate::path_notices::skills_target(path) {
            self.open_skills_target(target, window, cx);
            return;
        }
        let local_path = if self.is_local() {
            crate::path_notices::page_of(path).map(|page| {
                let anchor = path.split_once('#').map_or("", |(_, anchor)| anchor);
                format!("/{page}#{anchor}")
            })
        } else {
            None
        };
        let settings_path = local_path.as_deref().unwrap_or(path);
        if let Some((section, anchor)) = settings_registry::resolve_field(settings_path) {
            self.open_settings_field(section, anchor, window, cx);
            return;
        }
        if let Some(section) = self.resolve_settings_section(settings_path) {
            self.open_settings(section, window, cx);
            return;
        }
        match crate::path_notices::native_page(path) {
            Some(id) => self.open_native(id, window, cx),
            None => crate::external_link::open(&format!("{}{path}", self.gateway.site_url()), cx),
        }
    }

    fn open_in_browser(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(gateway) = self.account_gateway() else { return };
        self.overlay.close_person_menu();
        let org = self
            .org_scope
            .account(cx)
            .map(|account| account.org.clone())
            .or_else(|| crate::desktop_settings::load().org);
        let url = match org {
            Some(org) => crate::pages::org_url(&gateway.site_url(), &org, path),
            None => format!("{}/app", gateway.site_url()),
        };
        crate::external_link::open(&url, cx);
        cx.notify();
    }

    /// The sign-in methods on Nexus UI's account page, in the browser. This app signs in through the web's device
    /// approval, so the web page connects and removes Google, Apple and the email code.
    fn open_sign_in_methods(&mut self, cx: &mut Context<Self>) {
        let Some(gateway) = self.account_gateway() else { return };
        self.overlay.close_person_menu();
        crate::external_link::open(&nexus_desktop_core::web_url::sign_in_methods(&gateway.site_url()), cx);
        cx.notify();
    }

    fn reset_chat(&mut self, cx: &mut Context<Self>) {
        self.clear_chat(cx);
        self.set_view(View::Chat, cx);
    }

    /// What `reset_chat` leaves behind, without choosing the next view.
    fn clear_chat(&mut self, cx: &mut App) {
        // The composer passes to another conversation: its rows start at rest there.
        self.composer
            .edit(cx, |composer, _| composer.owner = composer.owner.wrapping_add(1));
        let mut leaving = self.open_chat.take_entries();
        self.chat_open.kept.leave(self.open_chat.id(), &mut leaving);
        self.open_chat.set_entries(leaving);
        self.chat_open.read.clear();
        self.launch_motion = Default::default();
        self.cancel_dictation();
        self.composer.edit(cx, |composer, _| composer.note = None);
        if !self.detach_live_chat(cx) {
            self.chat_queue_leave();
        }
        self.open_chat.leave();
        self.chat_share = None;
        // One list serves every chat: a drag or a preview from the chat that closes must not carry over.
        self.chat_list.minimap = Default::default();
        self.open_chat.clear_entries();
        self.chat_edits.rewind = None;
        self.chat_edits.rewind_edit = Default::default();
        self.chat_edits.edit_sent = None;
        self.chat_open.loading = false;
        self.notice = None;
        self.suggestion = None;
        self.copied = None;
        self.overlay.close_person_menu();
        self.overlay.close_project_menu();
        self.overlay.close_session_menu();
        self.overlay.close_chat_menu();
        if self.rename.as_ref().is_some_and(|open| open.chat_title().is_some()) {
            self.rename = None;
        }
        self.open_chat.set_archived(false);
        self.overlay.close_launch_menu();
        self.reset_chat_choices();
    }

    /// Send what is in the composer.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.submit_now(false, window, cx);
    }

    /// Send what is in the composer. While a chat answers it queues (`chat_queue.rs`); `now` (Ctrl+Enter, Cmd+Enter)
    /// sends it next at once, stopping the answer. In a running Code session, Enter queues the message for after the
    /// turn, where it can still be taken back, and `now` (Cmd+Enter) sends it into the turn: the agent reads it at its
    /// next step. Ctrl+Enter there does too ([`Workspace::submit_forced`]).
    fn submit_now(&mut self, now: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        self.sync_gateway_chat(window, cx);
        self.sync_draft(window, cx);
        if matches!(self.view, View::Code(_) | View::NewCode) {
            self.submit_code_as(!now, window, cx);
            return;
        }
        let prompt = self.composer.text.read(cx).value().trim().to_string();
        let prompt = nexus_workbench::diff_comment::prompt_text(self.pending_diff_comments(), &prompt);
        let chat = matches!(self.view, View::Chat);
        if (prompt.is_empty() && self.draft.is_empty())
            || self.composer.state(cx).attaching > 0
            || !chat
            || !matches!(self.auth, Auth::SignedIn)
        {
            return;
        }
        if let Some(problem) = crate::attachments::chat_problem(&self.draft) {
            self.composer
                .edit(cx, |composer, _| composer.note = Some(problem.into()));
            cx.notify();
            return;
        }
        // A used-up budget holds the message: its line says why, and it sends once the budget is raised.
        if self.hold_for_limit(cx) {
            cx.notify();
            return;
        }
        if !self.ensure_gateway_execution(cx) {
            self.composer.edit(cx, |composer, _| {
                composer.note = Some("Wait for the current account to finish loading before sending.".into())
            });
            cx.notify();
            return;
        }
        let submitted = self.gateway_draft_submission(cx);
        let refused = submitted.clone();
        self.cancel_dictation();
        self.composer.edit(cx, |composer, _| composer.note = None);
        self.composer
            .text
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.composer.edit(cx, |composer, _| composer.empty = true);
        let attachments = std::mem::take(&mut self.draft);
        self.draft_submitted(submitted, window, cx);
        let accepted = if self.chat_busy() {
            self.try_enqueue_chat(prompt, attachments, now, window, cx)
        } else {
            self.try_ask(prompt, attachments, cx)
        };
        if accepted {
            self.replace_diff_comments(Vec::new(), cx);
        } else {
            self.draft_refused(refused, window, cx);
        }
    }

    fn ask(&mut self, prompt: String, attachments: crate::attachments::Draft, cx: &mut Context<Self>) {
        let _ = self.try_ask(prompt, attachments, cx);
    }
    fn try_ask(&mut self, prompt: String, attachments: crate::attachments::Draft, cx: &mut Context<Self>) -> bool {
        let Some(turn) = self.next_gateway_turn(cx) else {
            return false;
        };
        self.chat_open.read.mutated(self.open_chat.id());
        self.chat_open.kept.mutated();
        self.begin_launch_motion(cx);
        self.chat_turns.turn = turn;
        self.chat_turns.asking = Some(turn);
        self.notice = None;
        self.suggestion = None;
        self.open_chat.push_new(|id| {
            Entry::user(id, prompt.clone())
                .with_attachments(attachments.clone())
                .arriving()
        });
        self.open_chat.push_new(|id| Entry::answer(id, "", true, cx).arriving());
        let accepted = self.launch_gateway_chat(prompt, attachments, cx);
        if !accepted {
            self.mark_gateway_revoked(cx);
        }
        // A question sent is always followed, wherever the reader was.
        self.scroll.scroll_to_bottom();
        cx.notify();
        accepted
    }

    /// Stop the answer where it is. What streamed stays, marked as stopped.
    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() || (self.chat_run.binding.is_some() && !self.chat_binding_current(cx)) {
            return;
        }
        // In a sub-agent's view, Stop is that agent's.
        if self.stop_focused_agent(cx) {
            return;
        }
        if let View::Code(view) = &self.view
            && self.code_running()
            && let Some(runs) = self.runs(&view.id)
        {
            runs.interrupt(view.id.clone());
            return;
        }
        if self.stop_gateway_chat(window, cx) {
            return;
        }
        let Some(turn) = self.chat_turns.asking.take() else {
            return;
        };
        if let Some(account) = self.account_gateway() {
            account.stop(turn);
            // Gateway made the session, and maybe stored part of the answer.
            account.list_sessions();
        }
        if let Some(entry) = self.open_chat.entries_mut().last_mut() {
            entry.streaming = false;
            entry.stopped = true;
        }
        // An edit stopped before Gateway stored it goes back to the composer, as the Nexus app's.
        self.edit_not_sent(turn, window, cx);
        // The queue holds, or sends the message asked for with Send now.
        self.chat_answer_ended(turn, nexus_workbench::chat_queue::Outcome::Stopped, cx);
        cx.notify();
    }

    /// Entries for a chat's stored messages, each with a new id.
    fn entries_from(&mut self, messages: Vec<Message>, cx: &mut Context<Self>) -> Vec<Entry> {
        messages
            .into_iter()
            .map(|message| {
                let mut entry = Entry::from_message(self.open_chat.next_id(), message, cx);
                self.restore_chat_attachments(&mut entry, cx);
                entry
            })
            .collect()
    }

    /// Ask the question of a failed answer again, in place of both.
    fn retry(&mut self, cx: &mut Context<Self>) {
        if self.chat_turns.asking.is_some() || self.open_chat.entries().len() < 2 {
            return;
        }
        if !self.ensure_gateway_execution(cx) {
            return;
        }
        let asked = &self.open_chat.entries()[self.open_chat.entries().len() - 2];
        if !asked.attachment_load.ready() {
            self.notice = Some(
                "Wait for this message's attachments to load, or use Retry attachments before asking again.".into(),
            );
            cx.notify();
            return;
        }
        let (question, attachments) = (asked.text.to_string(), asked.attachments.clone());
        self.open_chat.truncate(self.open_chat.entries().len() - 2);
        self.ask(question, attachments, cx);
    }

    fn copy(&mut self, entry_id: usize, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(entry_id);
        self._copied_reset = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.copied == Some(entry_id) {
                    this.copied = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        self.browser_return = None;
        self.files_return = None;
        self.commands_return = None;
        self.journal.explicit = true;
        self.cancel_navigation_restore();
        // A project's "+" sets where the chat goes after this (`sidebar_groups.rs`); any other start goes to Recent.
        self.groups.pending = None;
        if !matches!(self.view, View::Chat) || self.open_chat.id().is_some() {
            self.visit(Place::Chat(None), cx);
        }
        self.reset_chat(cx);
        self.focus_composer(window, cx);
        cx.notify();
    }

    fn focus_composer(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connection_open() {
            window.focus(&self.focus, cx);
        } else {
            self.composer.text.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    /// Register the dispatch before the UI can consume any queued reply.
    fn read_chat(&mut self, id: String) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let replace = self.chat_open.loading || self.chat_open.read.replacing(&id);
        let Some(read) = account_gateway.open_session(id.clone()) else {
            return;
        };
        self.chat_open.read.dispatched(id, read, replace);
    }

    fn open(&mut self, session: &SessionSummary, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        if matches!(self.view, View::Chat) && self.open_chat.is(&session.id) {
            return;
        }
        self.visit(Place::Chat(Some(session.clone())), cx);
        self.reset_chat(cx);
        self.moving = None;
        self.open_chat
            .show(Some(session.id.clone()), session.title.clone().into());
        self.chat_open.loading = true;
        if self.resume_live_chat(Some(&session.id), window, cx) {
            return;
        }
        self.read_chat(session.id.clone());
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Record a place visited: what was ahead of the current one is dropped, as in a browser.
    fn visit(&mut self, place: Place, cx: &App) {
        if self.journal.restoring || !self.navigation_allowed() {
            return;
        }
        self.browser_return = None;
        self.files_return = None;
        self.commands_return = None;
        self.journal.explicit = true;
        self.cancel_navigation_restore();

        self.session_anchor = None;
        if self.journal.current() == Some(&place) {
            self.journal.revisit(&place, self.route_source(&place));
            return;
        }
        // Settings' scroll position stays with its entry, for a step back to it; entries ahead are dropped.
        if !self.settings.shell.restoring {
            self.remember_settings_position();
        }
        let at = self.journal.at;
        self.settings.shell.positions.retain(|(_, entry), _| *entry <= at);
        // The next launch opens here (`last_place.rs`).
        self.remember_place(&place, cx);
        let source = self.route_source(&place);
        self.journal.push(place, source);
    }

    /// Go back (`-1`) or forward (`1`) in the history.
    fn go(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        // A row read from the Library is a step inside it: back is the list as it was.
        if step < 0 && self.library_reading() {
            self.library_back(window, cx);
            return;
        }
        let Some(at) = history_step(self.journal.at, self.journal.places.len(), step) else {
            return;
        };
        self.browser_return = None;
        self.files_return = None;
        self.commands_return = None;
        self.journal.explicit = true;
        self.remember_settings_position();
        self.cancel_navigation_restore();
        self.journal.at = at;
        self.journal.restoring = true;
        self.settings.shell.restoring = true;
        self.open_navigation_place(window, cx);
        self.settings.shell.restoring = false;
        self.journal.restoring = false;
        if let Some(place) = self.journal.places.get(at) {
            self.remember_place(place, cx);
        }
        self.restore_settings_position(at, window, cx);
        cx.notify();
    }

    /// Open `place` as a visit would: back and forward, and the launch's last place.
    fn open_place(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if !self.navigation_allowed() {
            return;
        }
        match place {
            Place::Chat(None) => {
                self.reset_chat(cx);
                if self.resume_live_chat(None, window, cx) {
                    return;
                }
                self.focus_composer(window, cx);
            }
            Place::Chat(Some(session)) => self.open(&session, window, cx),
            Place::Code(id) => self.open_code(&id, window, cx),
            Place::NewCode => self.open_new_code(window, cx),
            Place::Library => self.open_library(window, cx),
            Place::Inbox => self.open_inbox(window, cx),
            Place::Docs(path) => self.open_docs(path, cx),
            Place::Issues => self.open_issues(cx),
            Place::Settings(section) => self.open_settings(section, window, cx),
            Place::SettingsField(section, anchor) => self.open_settings_field(section, anchor, window, cx),
            Place::Models => self.open_models(window, cx),
            Place::Page(id) => self.open_native(id, window, cx),
            Place::Pull(id) => self.open_pull(&id, window, cx),
        }
    }

    fn pick_model(&mut self, model: Option<ModelChoice>, window: &mut Window, cx: &mut Context<Self>) {
        self.model = model;
        self.capture_gateway_choices(cx);
        self.overlay.close_launch_menu();
        self.focus_composer(window, cx);
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        // Onboarding has no sidebar (`onboarding.rs`): Cmd+B (Ctrl+B) there would change, unseen, the one that returns.
        if self.onboarding.active() || self.ide_active() {
            return;
        }
        self.sidebar.open = !self.sidebar.open;
        self.sidebar.toggles += 1;
        cx.notify();
    }

    fn on_new_chat(&mut self, _: &NewChat, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new_session(window, cx);
    }

    /// Cmd+J (Ctrl+J): the Assistant, as its sidebar row. Without its row (no agent API, signed out, the panel) the
    /// key does nothing here.
    fn on_open_assistant(&mut self, _: &OpenAssistant, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel || !self.agent || !matches!(self.auth, Auth::SignedIn) {
            cx.propagate();
            return;
        }
        // Over typed text in the palette, Cmd+J hands the text off, as the palette's first row.
        if self.overlay.palette().is_some() {
            let text = self.hand_off_text(cx);
            self.close_palette(window, cx);
            if let Some(text) = text {
                return self.hand_off(text, window, cx);
            }
        }
        self.open_agent(None, window, cx);
    }

    /// Cmd+Shift+J (Ctrl+Shift+J): a new errand. Over typed text in the palette, the box holds that text. Over the
    /// Assistant's thread, a new conversation.
    /// ⌃⌘O (Ctrl+Alt+O): open the account switcher, or close it, as the sidebar's header does.
    fn on_switch_account(&mut self, _: &SwitchAccount, _: &mut Window, cx: &mut Context<Self>) {
        if self.panel || !matches!(self.auth, Auth::SignedIn) {
            cx.propagate();
            return;
        }
        self.toggle_org_menu(cx);
    }

    fn on_new_errand(&mut self, _: &NewErrand, window: &mut Window, cx: &mut Context<Self>) {
        if !self.assistant_available() {
            cx.propagate();
            return;
        }
        // Over the thread, the key starts a new conversation. Over the palette or anywhere else, a new errand.
        if matches!(self.view, View::Page(crate::pages::PageId::Agent)) && self.overlay.palette().is_none() {
            self.new_assistant_conversation(window, cx);
            return;
        }
        let mut text = String::new();
        if self.overlay.palette().is_some() {
            text = self.hand_off_text(cx).unwrap_or_default();
            self.close_palette(window, cx);
        }
        self.new_errand(text, window, cx);
    }

    fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        if self.ide_active() {
            self.toggle_ide_explorer(window, cx);
        } else {
            self.toggle_sidebar(cx);
        }
    }

    fn on_find_chat(&mut self, _: &FindChat, window: &mut Window, cx: &mut Context<Self>) {
        if !self.workspace_open() {
            return;
        }
        if self.overlay.palette().is_some() {
            self.close_palette(window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    /// Esc and Tab, before the composer sees them: Esc closes the model menu or stops the answer, and Tab in an empty
    /// composer takes the suggestion. Otherwise the keys go on to the composer as usual.
    fn on_keystroke(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        // Esc during a session or project drag cancels it, before anything else takes the key (`session_drag.rs`,
        // `project_drag.rs`).
        if keystroke.key == "escape" && (self.cancel_session_drag(window, cx) || self.cancel_project_drag(window, cx)) {
            cx.stop_propagation();
            return;
        }
        if self.update_restart_key(keystroke, window, cx) {
            return;
        }
        if self.project_dialog_key(keystroke, window, cx) {
            return;
        }
        if self.new_project_key(keystroke, window, cx) || self.import_sheet_key(keystroke, window, cx) {
            return;
        }
        if self.artifact_picker_key(keystroke, window, cx) {
            return;
        }
        if self.language_menu_key(keystroke, window, cx) {
            return;
        }
        if self.missing_dialog_key(keystroke, window, cx) {
            return;
        }
        if self.side.side_chat_visible
            && self
                .open_side_chat()
                .is_some_and(|chat| chat.read(cx).focused(window, cx))
        {
            return;
        }
        if self.crew_map_focused(window, cx) {
            return;
        }
        if matches!(self.view, View::Settings(_)) && self.settings_keystroke(keystroke, window, cx) {
            return;
        }
        // Settings › App is recording a new global shortcut: every key is its (`prefs.rs`).
        if crate::prefs::recording() {
            return;
        }
        if self.chat_share.as_ref().is_some_and(|sheet| {
            !sheet.read(cx).closed && matches!(self.view, View::Chat) && self.open_chat.is(&sheet.read(cx).session)
        }) {
            return;
        }
        if self.file_picker_keystroke(keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.file_picker_open() {
            return;
        }
        if self.ide_selection_keystroke(keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        let share_shortcut = if cfg!(target_os = "macos") {
            keystroke.modifiers.platform
        } else {
            keystroke.modifiers.control
        };
        // A chat's Share. In a Code session the key archives instead (`session_keys.rs`), as the Nexus app's Code page
        // claims its keys from the frame.
        if share_shortcut
            && matches!(self.view, View::Chat)
            && keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && keystroke.key.eq_ignore_ascii_case("s")
        {
            self.open_chat_share(window, cx);
            cx.stop_propagation();
            return;
        }
        let plain = !keystroke.modifiers.modified();
        if self.paste_as_text(keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        let key = keystroke.key.as_str();
        self.note_composer_key(window, cx);
        self.prepare_slash_key(window, cx);
        // Esc in a Code session's find field closes find, not the agent's turn; Alt+C, W and R flip its toggles
        // (`code_find.rs`).
        if self.code_find_key(keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        if plain && key == "escape" && self.chat_skill_dismiss(cx) {
            cx.stop_propagation();
            return;
        }
        // An image shown full size takes the keys, as a dialog: Esc closes it, ← → step (`image_viewer.rs`).
        if self.image_viewer_key(key, cx) {
            cx.stop_propagation();
            return;
        }
        // A screenshot or a video in the Artifacts tab, with the keys: ← → step through the session's media.
        if plain && self.artifact_media_key(key, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.overlay.palette().is_some() {
            if (plain || key == "tab") && self.palette_key(key, keystroke.modifiers.shift, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let modifiers = keystroke.modifiers;
        if !self.commands_modal_open(cx)
            && keystroke.key == "n"
            && !modifiers.shift
            && modifiers.control
            && if cfg!(target_os = "macos") {
                modifiers.platform && !modifiers.alt
            } else {
                modifiers.alt && !modifiers.platform
            }
        {
            let moved = if self.side.open && self.side_tool() == side_pane::Tool::Files {
                self.detach_files(window, cx)
            } else if self.side.open && self.side_tool() == side_pane::Tool::Terminal {
                self.detach_commands(window, cx)
            } else {
                self.detach_browser(window, cx)
            };
            if let Err(error) = moved {
                self.composer.edit(cx, |composer, _| composer.note = Some(error.into()));
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // The terminal's keys are the shell's: Esc there does not stop the agent.
        if self.side_terminal_focused(window, cx) {
            return;
        }
        if self.on_filter_keystroke(keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        // A transient drawer closes and returns the keys to the composer.
        if plain
            && key == "escape"
            && self.side.open
            && self.side.layout.drawer
            && !self.agent_panel_focused(window, cx)
            && !self.side.maximized
            && !self.page_focused(window, cx)
        {
            self.close_side_drawer(window, cx);
            cx.stop_propagation();
            return;
        }
        // Esc puts a maximized Workbench back beside the session. A page with the keys has its own Esc: a canvas says
        // when it has nothing to clear, and that leaves full view (`page_canvas.rs`).
        if plain && key == "escape" && self.side.open && self.side.maximized && !self.page_focused(window, cx) {
            self.toggle_maximize_side(window, cx);
            cx.stop_propagation();
            return;
        }
        // Mod+Backspace in the empty message box deletes the session, as the Nexus app's (`emptyBox`); with text in it,
        // or in another box, the key deletes text.
        if self.composer.state(cx).empty
            && self.on_code_screen()
            && self.composer.text.focus_handle(cx).is_focused(window)
            && crate::key_bindings::pressed("delete-session", keystroke)
        {
            self.on_delete_session(&session_keys::DeleteSession, window, cx);
            cx.stop_propagation();
            return;
        }
        // Esc in a sub-agent's view goes back to the conversation; it never stops the lead (`agent_view.rs`).
        if plain && key == "escape" && self.agent_view_open() {
            self.close_agent_view(cx);
            cx.stop_propagation();
            return;
        }
        // Ctrl+1 to Ctrl+9 (Cmd on macOS) in the new session's model menu: the pinned model at that place, as the
        // menu's hints show. Elsewhere the keys jump to a session, as the Nexus app's (`session_keys.rs`).
        let only_shortcut = if cfg!(target_os = "macos") {
            keystroke.modifiers.platform && !keystroke.modifiers.control
        } else {
            keystroke.modifiers.control && !keystroke.modifiers.platform
        } && !keystroke.modifiers.alt
            && !keystroke.modifiers.shift;
        let new_session_panel = matches!(self.view, View::NewCode | View::Chat)
            && self.overlay.launch_menu() == Some(new_code::LaunchMenu::Model);
        let digit = key.parse::<usize>().ok().filter(|_| key.len() == 1);
        if only_shortcut
            && new_session_panel
            && let Some(place) = digit.filter(|digit| (1..=9).contains(digit))
            && self.pick_favorite(place - 1, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        // Mod+Enter pins or unpins the highlighted model. An open session's panel has no pin.
        if only_shortcut && new_session_panel && key == "enter" && self.session_pick().is_none() {
            if let Some(row) = self.launch_rows(cx).get(self.composer.state(cx).picker.cursor).cloned() {
                self.toggle_pin(&row, cx);
            }
            cx.stop_propagation();
            return;
        }
        // While the panel's search is empty, 0 picks Auto and 1 to 9 the pinned models. Once something is typed, a
        // digit is search text ("5.5").
        if plain
            && new_session_panel
            && self.composer.state(cx).picker.query.trim().is_empty()
            && let Some(digit) = digit
        {
            if digit == 0 {
                self.pick_auto_key(window, cx);
            } else {
                self.pick_favorite(digit - 1, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        // The project menu's search: Up, Down and Enter move through its rows, Tab and Shift+Tab cycle the scope, and
        // Esc clears the search (an empty one's Esc closes the menu below).
        let shift_only = keystroke.modifiers.shift
            && !keystroke.modifiers.control
            && !keystroke.modifiers.platform
            && !keystroke.modifiers.alt;
        if (plain || (key == "tab" && shift_only))
            && self.overlay.launch_menu() == Some(new_code::LaunchMenu::Project)
            && self.repo_search().read(cx).focus_handle(cx).is_focused(window)
            && self.project_menu_key(key, keystroke.modifiers.shift, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        let session_picker = self.dock_menu_is(code_dock::Menu::Model);
        let launch_model = self.overlay.launch_menu() == Some(new_code::LaunchMenu::Model);
        let local_picker =
            launch_model && self.is_local() && self.window_handle.window_id() == window.window_handle().window_id();
        if local_picker && key == "tab" && (plain || shift_only) {
            if shift_only {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            cx.stop_propagation();
            return;
        }
        if (launch_model || session_picker) && plain {
            if local_picker
                && key == "enter"
                && !self
                    .composer
                    .state(cx)
                    .picker
                    .search
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
            {
                return; // Enter activates the focused local provider or model.
            }
            self.sync_model_rows(cx);
            let panel = self.launch_panel(cx);
            let rows = panel.rows;
            // The agents that can't run here follow the models: the fold, then each agent while it is open. A calm
            // panel ends with "More models" instead.
            let missing = self.missing_panel_rows(cx);
            let count = rows.len() + missing.len() + usize::from(panel.calm);
            match key {
                "up" | "down" => {
                    let next = picker_navigation::step(self.composer.state(cx).picker.cursor, count, key == "down");
                    self.composer.edit(cx, |composer, _| composer.picker.cursor = next);
                    self.reveal_model_cursor(cx);
                }
                "right" if panel.calm && self.cursor_on_all_models(cx) => self.browse_all_models(cx),
                "enter" if panel.calm && self.cursor_on_all_models(cx) => self.browse_all_models(cx),
                "enter" => {
                    if let Some(row) = rows.get(self.composer.state(cx).picker.cursor).cloned() {
                        self.pick_model_row(row, window, cx);
                    } else if let Some(row) = self.missing_at_cursor(rows.len(), &missing, cx) {
                        self.pick_missing_row(row, window, cx);
                    }
                }
                "escape" => {
                    self.dismiss_code_model_menu(window, cx);
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // The prompt stash's menu (`stash.rs`): Up, Down, Enter, Esc, and Delete (or Mod+Backspace) deletes.
        if self.overlay.stash_menu() {
            let secondary = if cfg!(target_os = "macos") {
                keystroke.modifiers.platform
            } else {
                keystroke.modifiers.control
            };
            let took = match key {
                "up" if plain => self.stash_move(false, cx),
                "down" if plain => self.stash_move(true, cx),
                "enter" if plain => self.stash_pick_active(window, cx),
                "delete" if plain => self.stash_delete_active(cx),
                "backspace" if secondary => self.stash_delete_active(cx),
                "escape" if plain => {
                    self.focus_composer(window, cx);
                    self.stash_dismiss(cx)
                }
                _ => false,
            };
            if took {
                cx.stop_propagation();
                return;
            }
        }
        if plain && key == "escape" {
            // Esc shuts whatever overlay or title field is open, and then leaves Settings. It never reaches a running
            // turn's Stop or an approval's Deny while one is open (`escape_tests.rs`).
            if self.escape_overlay(window, cx) {
                cx.stop_propagation();
                return;
            }
            // Then the pull request form under the top bar, as before it became a separate slot.
            if self.pr_form.take().is_some() {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if let Some(open) = self.rename.take() {
                if open.target.is_row() {
                    self.restore_session_anchor(window, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            // A section's name being edited keeps its old one; a new section still empty goes away.
            if self.finish_section_rename(true, cx) {
                cx.stop_propagation();
                return;
            }
            if matches!(self.view, View::Settings(_)) {
                if !self.settings.shell.query.read(cx).value().is_empty() {
                    self.settings
                        .shell
                        .query
                        .update(cx, |state, cx| state.set_value("", window, cx));
                    self.settings.shell.query_text.clear();
                    self.settings.shell.searching = false;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                self.back_to_app(window, cx);
                cx.stop_propagation();
                return;
            }
            if let View::Pull(page) = &self.view {
                let (thread_id, escape) = page
                    .clone()
                    .update(cx, |page, cx| (page.thread_id().to_string(), page.escape(window, cx)));
                match escape {
                    crate::pages::pull_request::Escape::Pass => {}
                    crate::pages::pull_request::Escape::Handled => {
                        cx.stop_propagation();
                        return;
                    }
                    crate::pages::pull_request::Escape::Back => {
                        self.open_code(&thread_id, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
            }
        }
        match key {
            "escape" if self.overlay.person_menu() || self.overlay.mic_menu() => {
                self.overlay.close_person_menu();
                self.close_mic_menu();
                cx.stop_propagation();
                cx.notify();
            }
            // Esc closes Rewind's confirmation, as the Nexus app's popover (the editor takes its own Esc).
            "escape"
                if self
                    .chat_edits
                    .rewind
                    .as_ref()
                    .is_some_and(|open| open.editor.is_none()) =>
            {
                self.cancel_chat_rewind(window, cx);
                cx.stop_propagation();
            }
            "escape" if self.dictation.busy() => {
                self.stop_dictation(cx);
                cx.stop_propagation();
            }
            "escape" if plain && self.agent_panel_focused(window, cx) => {
                self.back_to_agents(window, cx);
                cx.stop_propagation();
            }
            _ if self.first_connection_key(keystroke, window, cx) => {
                cx.stop_propagation();
            }
            // Menus and dictation keep their Esc before a tool approval can deny (`approval_keys.rs`).
            _ if plain && self.approval_key(key, window, cx) => {
                cx.stop_propagation();
            }
            // A question's number keys, Enter and arrows, when no text field has the keys (`code_dock.rs`).
            _ if plain && self.question_key(key, window, cx) => {
                cx.stop_propagation();
            }
            "escape" if self.esc_stops_turn() => {
                self.stop(window, cx);
                cx.stop_propagation();
            }
            // Esc in the panel's Settings goes back to the chat.
            "escape" if self.panel && plain && self.panel_settings.is_some() => {
                self.close_panel_settings(window, cx);
                cx.stop_propagation();
            }
            // Esc with nothing else to shut closes the panel.
            "escape" if self.panel && plain => {
                crate::panel::hide_later(cx);
                cx.stop_propagation();
            }
            // Cmd+, (Ctrl+, elsewhere) opens the panel's Settings.
            "," if self.panel && only_shortcut => {
                self.open_panel_settings(window, cx);
                cx.stop_propagation();
            }
            // Cmd+Enter (Ctrl+Enter elsewhere) continues the panel's chat in the app window.
            "enter" if self.panel && only_shortcut => {
                self.open_in_app(cx);
                cx.stop_propagation();
            }
            "tab"
                if plain && self.composer.state(cx).empty && self.composer.text.focus_handle(cx).is_focused(window) =>
            {
                if let Some(suggestion) = self.suggestion.take() {
                    self.composer.text.update(cx, |state, cx| {
                        state.set_value(suggestion.clone(), window, cx);
                        state.focus(window, cx);
                    });
                    self.composer.edit(cx, |composer, _| composer.empty = false);
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// The window head in two parts: over the sidebar, in its tone, the sidebar toggle, search and back and forward;
    /// over the main pane, its title. On macOS the head starts with an empty slot where the OS draws the traffic
    /// lights; on Windows and Linux the window controls sit at the bar's right end (GPUI Kit's `TitleBar`). With the
    /// sidebar shut, the bar also carries New session and Inbox, at the same x as the sidebar's head.
    ///
    /// With the Workbench docked, the bar is three column heads on one line: the sidebar's, the session's, and the
    /// Workbench's tab strip (`side_head`), each over its own column, with the dividers running up to the window's top
    /// edge, as in Cursor. Maximized (`side_maximized`), the Workbench's head takes the session's place.
    fn render_title_bar(
        &self,
        side_head: Option<AnyElement>,
        side_maximized: bool,
        show_navigation: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // GPUI Kit's bar pads its content for the window controls (80 on macOS, 12 elsewhere); the head reaches back
        // over that padding and sets its own: the traffic-light slot on macOS, the sidebar's icon column elsewhere.
        let kit_inset = if cfg!(target_os = "macos") { 80. } else { 12. };
        let ide = self.ide_active();
        let open = self.sidebar.open && !ide;
        // Inside the sidebar card, the head starts and ends `frost::INSET` further in.
        let card = if open && show_navigation {
            crate::frost::INSET
        } else {
            0.
        };
        let lead = 10.
            + card
            + if cfg!(target_os = "macos") {
                crate::tokens::TRAFFIC_LIGHTS + 2.
            } else {
                0.
            };
        let head = h_flex()
            .relative()
            .h_full()
            .flex_none()
            .ml(px(-kit_inset))
            .pl(px(lead))
            .gap(px(2.))
            .when(open && show_navigation, |head| {
                // Forward's icon ends 10 px in from the card's right edge (`sidebar_card`, under the head).
                head.w(px(self.sidebar_width() + crate::frost::GUTTER))
                    .pr(px(10. + crate::frost::INSET))
            })
            .when(!open, |head| head.pr(px(8.)))
            .when(show_navigation, |head| {
                head.children(self.render_ide_explorer_toggle(palette, cx))
                    .when(!ide, |head| {
                        head.child(
                            bar_button("toggle-sidebar", Lucide::PanelLeft, palette)
                                .tooltip(move |window, cx| {
                                    Tooltip::new(if open { "Hide sidebar" } else { "Show sidebar" })
                                        .action(&ToggleSidebar, None)
                                        .build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                        )
                    })
                    .child(
                        bar_button("search", Lucide::Search, palette)
                            .when(!self.overlay.palette().is_some(), |button| {
                                button.tooltip(|window, cx| {
                                    Tooltip::new("Search").action(&FindChat, None).build(window, cx)
                                })
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx))),
                    )
                    .when(!open, |head| {
                        head.child(
                            bar_button("title-new-chat", Lucide::SquarePen, palette)
                                .tooltip(|window, cx| {
                                    Tooltip::new("New session").action(&NewChat, None).build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, window, cx| this.start_new_session(window, cx))),
                        )
                        .child(self.render_inbox_button(palette, cx))
                        // 8 before Back: a 4 spacer between the two 2 gaps.
                        .child(div().w(px(4.)).flex_none())
                    })
                    .when(open, |head| head.child(div().flex_1()))
                    .child(
                        nav_button("back", Lucide::ArrowLeft, self.journal.can_go_back(), palette)
                            .tooltip(|window, cx| Tooltip::new(format!("Back  {BACK_HINT}")).build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| this.go(-1, window, cx))),
                    )
                    .child(
                        nav_button("forward", Lucide::ArrowRight, self.journal.can_go_forward(), palette)
                            .tooltip(|window, cx| Tooltip::new(format!("Forward  {FORWARD_HINT}")).build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| this.go(1, window, cx))),
                    )
            });
        // Every head is 44 (`tokens::HEAD`); GPUI Kit's is 34. No border on the bar: GPUI Kit's bottom border cut across
        // the sidebar's tone. The rule under the session and the Workbench is `under_head`'s, beside the sidebar card.
        // The head is art-free: a screen's art starts under it.
        // It starts `frost::INSET` below the window's top, as the sidebar card does, and is clear: the window's ground
        // and the card show under it.
        TitleBar::new()
            .h(px(crate::tokens::HEAD + crate::frost::INSET))
            .pt(px(crate::frost::INSET))
            .border_b_0()
            .bg(transparent_black())
            .child(
                without_text_selection(h_flex().id("title-bar-content"))
                    .debug_selector(|| "title-bar-content".into())
                    // GPUI Kit's bar never shrinks below its content's width, so a crowded title ran past the window's
                    // edge. A zero basis that grows takes the bar's width, not its content's (`title_fit.rs`).
                    .h_full()
                    .w(px(0.))
                    .min_w(px(0.))
                    .flex_grow(1.)
                    // A double click follows the desktop's setting (`title_bar.rs`), before GPUI Kit's bar maximizes.
                    // Controls and the title's rename stop the click first.
                    .when(crate::title_bar::HANDLED_HERE, |bar| {
                        bar.on_click(cx.listener(|_, event: &ClickEvent, window, cx| {
                            if event.click_count() == 2 {
                                cx.stop_propagation();
                                crate::title_bar::double_click(event.position(), window, cx);
                            }
                        }))
                    })
                    .child(head)
                    .when(show_navigation, |bar| {
                        // The session's head holds the Workbench's open button while it is closed. The Workbench's
                        // head holds the close button when it is open.
                        // The title is a cached view of its own (`title_bar.rs`): typing in the composer leaves it as
                        // it was drawn. Maximized, there is no title: its empty column would split the bar with the
                        // Workbench's head.
                        bar.when(!side_maximized, |bar| {
                            bar.child(self.title_bar.clone().cached(title_bar::TitleBar::style()))
                        })
                        .children(self.render_ide_toggle(palette, cx))
                        .children(self.render_bottom_panel_toggle(palette, cx))
                        .children(self.render_ide_chat_toggle(palette, cx))
                        .children(
                            (!self.workbench_hidden())
                                .then(|| self.render_side_toggle(palette, cx))
                                .flatten(),
                        )
                        .children(side_head)
                    }),
            )
    }

    /// The session's title, as the title bar's view draws it (`title_bar.rs`): the Code session's top bar, the
    /// Assistant's title, "Team sessions", or the chat's title.
    fn render_session_title(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        match &self.view {
            View::Code(view) => self.render_code_title(&view.id, palette, cx).into_any_element(),
            View::TeamSessions => div().flex_1().child("Team sessions").into_any_element(),
            // The thread's empty title with ⋯, and an errand's crumb (`assistant_title.rs`).
            View::Page(id) if self.assistant_titled(*id, cx) => {
                self.render_assistant_title(palette, cx).into_any_element()
            }
            _ => self.render_chat_title(palette, cx).into_any_element(),
        }
    }

    /// Draw the session's title again, for a change it shows that did not notify the Workspace (`title_bar.rs`).
    pub(super) fn notify_title(&self, cx: &mut Context<Self>) {
        self.title_bar.update(cx, |_, cx| cx.notify());
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _timed = crate::measure::renders::workspace();
        // GPUI draws the Workspace on every frame where anything in the window changed. What it derives from its own
        // state is brought up to date only when that state or the window changed (`render_sync.rs`).
        let due = self.render_sync.due(window.is_refreshing());
        if due {
            crate::measure::renders::workspace_synced();
            self.sync_model_rows(cx);
            // A turn ended with Nexus commands queued behind it: the first runs after this frame.
            if self.command_due() {
                cx.defer_in(window, |this, window, cx| this.run_due_command(window, cx));
            }
            // The transcript's pane is cached: a focus set while drawing draws it again on the next frame.
            if self.sync_agent_focus() {
                cx.notify();
            }
        }
        let _span = crate::watchdog::span("Workspace::render");
        if due {
            self.sync_team_presence(window, cx);
        }
        if due {
            self.read_chat_skills(cx);
            self.cite_window_changed(window);
            self.prepare_question_fields(window, cx);
            self.focus_approval(window, cx);
            self.settle_last_place(window, cx);
        }
        // The working tick notifies the Workspace when the plans go stale or the plan book learns something, and
        // `controlled_from` wakes it when its next ask is due, so both read only on a frame that may have changed.
        if due && matches!(self.view, View::Code(_) | View::NewCode) {
            self.probe_plans(cx);
            self.probe_controlled_from(cx);
        }
        if self.panel {
            if due {
                self.sync_chat_column(window, cx);
            }
            return div()
                .id("panel-text-menu")
                .size_full()
                .child(self.usage_listener(window))
                .child(crate::selection::release_ends_selection())
                .child(self.render_panel(window, cx))
                .context_menu(message_text::selection_menu)
                .into_any_element();
        }
        let palette = Palette::for_choice(self.theme, window.appearance());
        let look = crate::frost::Look::now(&palette);
        // Every window sets it as it draws (the panel sets its own), so a page drawing after this reads this window's.
        cx.set_global(crate::pages::Theme(palette));
        if due {
            // What the person looks at, so its session is not notified (`notify.rs`). A server's session goes by its
            // machine too, as a server's notifications name it.
            let on_screen = match &self.view {
                View::Code(view) => Some(view.id.as_str()),
                View::Pull(page) => Some(page.read(cx).thread_id()),
                _ => None,
            };
            let on_screen = on_screen.map(|id| {
                let machine = self.session_by_id(id).and_then(|session| session.machine.as_deref());
                crate::notify::screen_key(machine, id)
            });
            crate::notify::viewing(
                window.window_handle().window_id().as_u64(),
                window.is_window_active(),
                on_screen.as_deref(),
            );
            apply_kit_theme(Palette::is_dark(self.theme, window.appearance()), window, cx);
        }
        // A pending return waits on its source window and store, which change without notifying this one. Each is a
        // no-op without a pending return, and notifies when it lands.
        self.sync_browser_return(window, cx);
        self.sync_files_return(window, cx);
        self.sync_commands_return(window, cx);
        if due {
            // The composer holds the draft of what is on screen (`drafts.rs`). Typing syncs it as it types.
            self.sync_draft(window, cx);
            self.sync_placeholder(window, cx);
        }
        // Also follows registries and parked pages outside the Workspace, which change without notifying it: those steps
        // run on every frame, the ones that follow the screen only when `due` (`follow_side`).
        self.follow_side(due, window, cx);
        if due {
            // The shared terminals' registry notifies the Workspace when it changes (`SharedTerminalsEvent::Registry`).
            self.sync_workbench_navigation(window, cx);
            self.sync_chat_column(window, cx);
            self.sync_title_fit(window);
        }
        // The Workbench opening, closing or giving back the room changes the transcript's width, and so its height: one
        // read to its end stays at its end.
        let side_layout = (self.side.open, self.side.maximized);
        if side_layout != self.render_sync.side_layout {
            self.render_sync.side_layout = side_layout;
            if transcript::near_bottom(&self.scroll) {
                self.scroll.scroll_to_bottom();
            }
        }
        // Files dragged out of the window, or dropped: the composer's drop outline goes.
        if self.file_drag && !cx.has_active_drag() {
            self.show_file_drag(false, cx);
        }
        let focused = self.composer.text.focus_handle(cx).is_focused(window);
        self.composer.edit(cx, |composer, _| composer.focused = focused);
        if due {
            self.settle_new_session(window, cx);
            self.sync_backdrop_motion(palette, window, cx);
        }
        // The motion runs on a screen without a Workbench too, so a pane closed there has settled when the person
        // leaves, and does not slide out then.
        let side_frame = self
            .sync_side_motion(cx)
            .filter(|_| !self.workbench_hidden() && !self.ide_places_workbench_tool());
        // The Workbench, and its head for the title bar when it is docked or maximized.
        let onboarding = matches!(self.auth, Auth::SignedIn) && self.onboarding.active();
        let show_navigation = self.workspace_open() && !onboarding;
        let (side_pane, side_head) = if show_navigation {
            self.render_side_pane(side_frame, palette, window, cx)
                .map_or((None, None), |(pane, head)| (Some(pane), head))
        } else {
            (None, None)
        };
        let side_maximized = side_frame.is_some_and(|frame| frame.expanded_at_rest());
        let ide = self.ide_active();
        // The bottom panel spans under the session and the Workbench; the IDE draws its own under its files.
        let bottom = if ide || onboarding || !show_navigation {
            None
        } else {
            self.render_bottom_panel(palette, window, cx)
        };
        let bottom_maximized = self.bottom_maximized();
        let body = match self.auth {
            // First-run onboarding, in place of the workspace (`onboarding.rs`).
            Auth::SignedIn if onboarding => self.render_onboarding(palette, window, cx),
            Auth::SignedIn | Auth::Local if ide => h_flex()
                .size_full()
                .child(self.render_ide(palette, window, side_pane, side_maximized, cx))
                .into_any_element(),
            // The Workbench maximized: in place of the session and its composer. While it grows, shrinks or leaves,
            // the session stays beside it and gives way frame by frame.
            Auth::SignedIn | Auth::Local if side_maximized => h_flex()
                .relative()
                .size_full()
                .child(self.render_sidebar(cx))
                .child(with_bottom_panel(
                    palette,
                    side_pane.into_iter().collect(),
                    bottom,
                    bottom_maximized,
                ))
                .into_any_element(),
            Auth::SignedIn | Auth::Local => {
                let landing = self.onboarding.landing();
                // The main area is a cached view (`pane.rs`): a page's frame does not lay it out again. After
                // onboarding it rises in once, as the sidebar opens (`onboarding.rs`).
                let main = onboarding::land(
                    landing,
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .children(self.panes.as_ref().map(|center| {
                            // A chat's or a Code session's transcript is a cached pane of its own (`pane.rs`), and
                            // GPUI draws again every cached view inside one it draws again: there, the main area
                            // is not cached, so a caret blink keeps the transcript and draws only the composer.
                            if matches!(self.view, View::Chat | View::Code(_)) {
                                return center.clone().into_any_element();
                            }
                            let mut style = StyleRefinement::default();
                            style.size.width = Some(relative(1.).into());
                            style.size.height = Some(relative(1.).into());
                            center.clone().cached(style).into_any_element()
                        }))
                        // The closed Workbench's tools, over the session's right gutter.
                        .children(self.render_workbench_overview(palette, window, cx)),
                );
                h_flex()
                    .relative()
                    .size_full()
                    .child(self.render_sidebar(cx))
                    .child(with_bottom_panel(
                        palette,
                        std::iter::once(main.into_any_element()).chain(side_pane).collect(),
                        bottom,
                        bottom_maximized,
                    ))
                    .into_any_element()
            }
            Auth::Restoring => self.render_startup_shell(palette),
            _ => self.render_signed_out(palette, cx),
        };
        v_flex()
            .id("workspace")
            .key_context("Workspace")
            .relative()
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_new_chat))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_find_chat))
            .on_action(cx.listener(Self::on_find_in_chat))
            .on_action(cx.listener(Self::on_find_next))
            .on_action(cx.listener(Self::on_find_previous))
            .on_action(cx.listener(Self::on_stash_prompt))
            .on_action(cx.listener(Self::on_toggle_side_pane))
            .on_action(cx.listener(Self::on_toggle_terminal))
            .on_action(cx.listener(Self::on_maximize_terminal))
            .on_action(cx.listener(Self::on_reset_layout))
            .on_action(cx.listener(Self::on_toggle_chat_browser))
            .on_action(cx.listener(Self::on_new_terminal))
            .on_action(cx.listener(Self::on_toggle_maximize_workbench))
            .on_action(cx.listener(Self::on_toggle_page_full_view))
            .on_action(cx.listener(Self::on_toggle_page_comment_mode))
            .on_action(cx.listener(Self::on_side_tool_1))
            .on_action(cx.listener(Self::on_side_tool_2))
            .on_action(cx.listener(Self::on_side_tool_3))
            .on_action(cx.listener(Self::on_side_tool_4))
            .on_action(cx.listener(Self::on_side_tool_5))
            .on_action(cx.listener(Self::on_side_tool_6))
            .on_action(cx.listener(Self::on_side_tool_7))
            .map(|root| self.session_key_actions(root, cx))
            .on_key_down(cx.listener(Self::on_command_key))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                // Right after a switch with the Assistant open, ⌘[ switches back.
                if !this.switch_back(window, cx) {
                    this.go(-1, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| this.go(1, window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings_from_keys(window, cx)))
            .on_action(cx.listener(Self::on_open_assistant))
            .on_action(cx.listener(Self::on_ask_about_nexus))
            .on_action(cx.listener(Self::on_switch_account))
            .on_action(cx.listener(Self::on_new_errand))
            // The mouse's back and forward buttons (X11's buttons 8 and 9, Wayland's BTN_SIDE and BTN_EXTRA), as in a
            // browser. The session browser takes them first for its page (`side/browser`).
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _: &MouseDownEvent, window, cx| this.go(-1, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _: &MouseDownEvent, window, cx| this.go(1, window, cx)),
            )
            // Files dragged from a file manager: anywhere on the window, they attach to the composer on screen, as
            // in the Nexus app. A terminal takes a drop on itself first and types the paths.
            .on_drag_move(cx.listener(|this, _: &DragMoveEvent<ExternalPaths>, _, cx| {
                let shown = this.composer_shown() || this.side_chat_takes_drop();
                this.show_file_drag(shown, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.show_file_drag(false, cx);
                if this.side_chat_takes_drop()
                    && let Some(chat) = this.open_side_chat()
                {
                    chat.update(cx, |chat, cx| chat.attach_paths(paths.paths().to_vec(), cx));
                } else {
                    this.attach_paths(paths.paths().to_vec(), cx);
                }
            }))
            .size_full()
            .text_color(palette.foreground)
            // The window's wash (`frost.rs`). Off onboarding, the veil over all of it but the sidebar card, then the card.
            // First-run setup keeps its own layout: no card hole, no backdrop, no card.
            .child(crate::frost::ground(look))
            .when(!onboarding, |root| {
                root.when(!ide, |root| root.children(self.render_pane_ground(look)))
                    .child(self.render_backdrop_layer(palette, cx))
                    .when(!ide, |root| root.children(self.render_sidebar_card(look)))
            })
            .child(self.usage_listener(window))
            .child(crate::selection::release_ends_selection())
            .child(self.render_title_bar(side_head, side_maximized && !ide, show_navigation, palette, cx))
            .children(self.render_offline_strip(palette))
            .child(div().flex_1().min_h(px(0.)).child(body))
            .when(
                self.overlay.person_menu() || self.overlay.attach_menu() || self.overlay.mic_menu(),
                |root| {
                    // Under the open menu, over everything else: a click anywhere outside the menu closes it, the
                    // menu's own button included, which would otherwise close and reopen it.
                    root.child(
                        deferred(
                            div()
                                .id("menu-backdrop")
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .occlude()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _window, cx| {
                                        this.overlay.close_person_menu();
                                        this.overlay.close_attach_menu();
                                        this.close_mic_menu();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .with_priority(0),
                    )
                },
            )
            .children(
                self.overlay
                    .palette()
                    .map(|open| deferred(open.entity.clone()).with_priority(2)),
            )
            .children(self.render_update_toast(palette, cx))
            .children(self.render_revoked_notice(palette, cx))
            .children(
                self.account_gateway()
                    .is_some()
                    .then(|| self.render_update_recovery(palette, cx))
                    .flatten(),
            )
            .children(self.render_update_restart(palette, cx))
            .child(self.prompts.restart_prompt.clone())
            .child(self.notices.clone())
            .children(self.render_file_picker())
            .child(self.prompts.crash_prompt.clone())
            .child(self.prompts.usage_prompt.clone())
            .children(self.render_link_menu())
            .children(self.render_feedback())
            .children(self.render_project_dialog())
            .children(self.groups.new_project.as_ref().map(|(dialog, _)| dialog.clone()))
            .children(self.groups.import_sheet.as_ref().map(|(sheet, _)| sheet.clone()))
            .children(self.render_missing_dialog(palette, cx))
            .children(self.render_chat_share(cx))
            .children(self.render_library_dialog(cx))
            .children(self.render_artifact_picker(palette, cx))
            .children(self.render_session_share(palette, cx))
            .child(self.prompts.outside_prompt.clone())
            .children(
                self.render_image_viewer(palette, window, cx)
                    .map(|viewer| deferred(viewer).with_priority(3)),
            )
            .context_menu(message_text::selection_menu)
            .into_any_element()
    }
}

impl Workspace {
    /// The main area: the chat, a Code session, or the library.
    pub(super) fn render_center(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.connection_open() {
            return self.render_first_connection(palette, cx);
        }
        if let Some(page) = self.render_project_page(cx) {
            return page;
        }
        self.follow_session_start(window, cx);
        self.refresh_code_find(cx);
        self.refresh_code_jump(cx);
        if matches!(self.view, View::NewCode | View::Code(_))
            && let Some(blocker) = self.render_code_handoff(palette, cx)
        {
            return blocker;
        }
        match &self.view {
            View::Chat => self.render_chat(palette, cx).into_any_element(),
            View::Code(view) if self.agent_view_open() => self.render_agent_view(view, palette, cx),
            View::Code(view) => {
                let session = self.render_code(view, palette, cx);
                // A voice call's pane beside the session (`session_voice.rs`).
                session_voice::beside(self, session, window, palette, cx)
            }
            View::NewCode => self.render_new_code(palette, cx).into_any_element(),
            View::Inbox => self.render_inbox(palette, cx).into_any_element(),
            View::Docs => self.render_docs(palette, cx).into_any_element(),
            View::Issues => self.render_issues(palette, cx).into_any_element(),
            View::TeamSessions => self.render_team_sessions(palette, cx),
            View::Library => {
                let sidebar = if self.sidebar.open { self.sidebar_room() } else { 0. };
                // The Workbench beside it takes its own width; as a drawer it floats over the library instead.
                let side = self.side_room(window);
                let width = f32::from(window.viewport_size().width) - sidebar - side;
                if self.library_reading() {
                    // A row opened from the list fills the main view, in place of the list.
                    self.render_library_reader(width, palette, cx)
                } else {
                    self.render_library(width, palette, false, cx).into_any_element()
                }
            }
            View::Settings(section) => {
                let section = *section;
                self.render_settings(section, palette, window, cx).into_any_element()
            }
            View::Models => self.render_models(palette, cx).into_any_element(),
            View::Pull(page) => div().size_full().child(page.clone()).into_any_element(),
            View::Page(_) => match &self.native_page {
                // The Assistant's views, under the strip that moves between them; the thread without it (`assistant.rs`).
                Some((id, view)) if self.assistant_strip(*id, cx) => {
                    self.render_assistant(*id, view.clone(), palette, cx)
                }
                Some((_, view)) => div().size_full().child(view.clone()).into_any_element(),
                None => div().into_any_element(),
            },
        }
    }
}

/// A small icon in the given color, for rows and buttons drawn by hand.
pub(crate) fn glyph(name: impl Into<Icon>, color: Hsla) -> Icon {
    Icon::new(name).size(px(14.)).text_color(color)
}

/// The chevron of a group that folds: pointing right while closed, turning down as it opens (Zeron's `COLLAPSE`).
/// `id` keeps its turn across frames; it is local to the row it sits in.
pub(super) fn disclosure(id: impl Into<ElementId>, open: bool, color: Hsla) -> impl IntoElement {
    use crate::motion::{self, TweenExt as _};
    glyph(Lucide::ChevronRight, color).with_tween(
        id,
        if open { 1. } else { 0. },
        motion::Tween::new(motion::COLLAPSE, motion::ease_out),
        |icon, turn| icon.rotate(radians(std::f32::consts::FRAC_PI_2 * turn)),
    )
}

/// Back or forward: faint, and inert, when there is nowhere to go.
fn nav_button(id: &'static str, icon: Lucide, enabled: bool, palette: Palette) -> Stateful<Div> {
    if enabled {
        bar_button(id, icon, palette)
    } else {
        div()
            .id(id)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, palette.icon).size(px(16.)).opacity(0.4))
    }
    .debug_selector(move || id.into())
}

impl Workspace {
    /// Inbox in the collapsed bar: with unread items, a 6px dot at the slot's corner in the Needs-you look.
    fn render_inbox_button(&self, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let unread = self.inbox_state.unread;
        bar_button("title-inbox", Lucide::Inbox, palette)
            .relative()
            .tooltip(move |window, cx| {
                let label = if unread > 0 {
                    format!("Inbox  {unread} unread")
                } else {
                    "Inbox".to_string()
                };
                Tooltip::new(label).build(window, cx)
            })
            .when(unread > 0, |button| {
                button.child(
                    div()
                        .absolute()
                        .top(px(1.))
                        .right(px(1.))
                        .size(px(9.))
                        .rounded_full()
                        .border(px(1.5))
                        .border_color(palette.background)
                        .bg(palette.primary),
                )
            })
            .on_click(cx.listener(|this, _, window, cx| this.open_inbox(window, cx)))
    }
}

/// The border line between two panes, full height and layout-neutral: place it with `left_0` or `right`.
pub(super) fn hairline(palette: Palette) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(crate::tokens::HAIRLINE))
        .bg(palette.border)
}

/// The columns under the window's head, beside the sidebar card: the session and the Workbench. One hairline runs along
/// their top, under both column heads, and meets the divider between them, which starts under it.
pub(super) fn under_head(palette: Palette) -> Div {
    h_flex()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .debug_selector(|| "under-head".into())
        .border_t(px(crate::tokens::HAIRLINE))
        .border_color(palette.border)
}

/// [`under_head`] holding `row`, with the bottom panel under it; maximized, the panel alone.
fn with_bottom_panel(palette: Palette, row: Vec<AnyElement>, panel: Option<AnyElement>, maximized: bool) -> Div {
    let Some(panel) = panel else {
        return under_head(palette).children(row);
    };
    under_head(palette).child(
        v_flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .when(!maximized, |column| {
                column.child(h_flex().relative().flex_1().min_h(px(0.)).w_full().children(row))
            })
            .child(panel),
    )
}

/// A 28px icon button in the title bar.
fn bar_button(id: &'static str, icon: Lucide, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(crate::tokens::radius::CONTROL))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(0.8))
        .child(glyph(icon, palette.icon).size(px(16.)))
        // A press here is the button's, as a menu trigger's is (`MenuTrigger`): it must not start the title bar's
        // window move, which would take the release and the click with it. Registered first, so it runs after the
        // caller's own `on_mouse_down` and `on_click` listeners in the bubble phase. GPUI's press-to-focus runs
        // after it, so a `track_focus` on the button does not take the focus on a press.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// A press on `element` starts no window text selection, and still bubbles to what is under it. For space that moves
/// the window: on Wayland the compositor keeps the release of a window move, so a selection the press began would
/// never end, and the pointer moving over text afterwards would select it.
pub(crate) fn without_text_selection<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, _, cx| {
        gpui_kit::base::GlobalState::suppress_text_selection(cx)
    })
}

/// Set the kit's theme (gpui-component's global `Theme`, which its inputs, scrollbars and every Markdown view read) to
/// light or dark, with the interface font. It is one global, shared by every window, and other code can switch its mode
/// (`Theme::change`, which also loads the stock font back): so this asks the kit what it holds now rather than
/// remembering what it set last.
fn apply_kit_theme(dark: bool, window: &mut Window, cx: &mut App) {
    if !kit_theme_is(Theme::global(cx), dark) {
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        Theme::update(cx, |theme| {
            theme.font_family = FONT.into();
            theme.mono_font_family = crate::tokens::CODE_FONT.into();
            // No hairline under the title bar: the bar and the page share one background.
            theme.title_bar_border = gpui_kit::transparent_black();
        });
    }
    // The kit's own floating things (tooltips, context menus) wear the app's floating tier and hairline, so they follow
    // the Transparency setting with the app's menus (`frost::Tiers`).
    let solid = Palette::solid_for(dark);
    let palette = solid.frosted(crate::frost::shown());
    let theme = Theme::global(cx);
    // Both the line numbers and the code sit on the file pane's fill. The active line adds the same ink over both.
    let gutter = Some(transparent_black());
    let active_line = Some(palette.hover);
    let editor_style = &theme.highlight_theme.style;
    let editor_changed =
        editor_style.editor_gutter_background != gutter || editor_style.editor_active_line != active_line;
    if theme.popover != palette.menu
        || theme.border != palette.border
        || theme.popover_foreground != palette.foreground
        || editor_changed
    {
        Theme::update(cx, |theme| {
            theme.popover = palette.menu;
            theme.popover_foreground = palette.foreground;
            theme.border = palette.border;
            if editor_changed {
                let style = &mut Arc::make_mut(&mut theme.highlight_theme).style;
                style.editor_gutter_background = gutter;
                style.editor_active_line = active_line;
            }
        });
    }
}

/// Whether the kit's theme already is the one `apply_kit_theme` would set: the mode, and the font it sets after.
fn kit_theme_is(theme: &Theme, dark: bool) -> bool {
    theme.mode.is_dark() == dark
        && theme.font_family.as_ref() == FONT
        && theme.mono_font_family.as_ref() == crate::tokens::CODE_FONT
}

/// Up to two initials of a name, for the avatars: "Ada Lovelace" is "AL", "nexus-xyz" is "NE".
fn initials(name: &str) -> SharedString {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters: String = match words.as_slice() {
        [first, .., last] => first.chars().take(1).chain(last.chars().take(1)).collect(),
        [only] => only.chars().filter(|c| c.is_alphanumeric()).take(2).collect(),
        [] => "?".into(),
    };
    letters.to_uppercase().into()
}

#[cfg(test)]
mod tests {
    use super::{FONT, Theme, ThemeMode, history_step, initials, kit_theme_is};

    /// A title bar (a button, then plain space that moves the window) over a line of conversation text, laid out at
    /// known places.
    struct BarProbe {
        pressed: std::rc::Rc<std::cell::Cell<usize>>,
        clicked: std::rc::Rc<std::cell::Cell<usize>>,
        /// Presses that reached the bar itself, where GPUI Kit's `TitleBar` starts its window move.
        bar: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl gpui_kit::Render for BarProbe {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
            use gpui_kit::{InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px};
            let palette = crate::palette::Palette::for_choice(
                crate::palette::ThemeChoice::Light,
                gpui_kit::WindowAppearance::Light,
            );
            let (pressed, clicked, bar) = (self.pressed.clone(), self.clicked.clone(), self.bar.clone());
            div()
                .size_full()
                .text_size(px(14.))
                .line_height(px(22.))
                .child(
                    div()
                        .flex()
                        .h(px(28.))
                        .on_mouse_down(gpui_kit::MouseButton::Left, move |_, _, _| bar.set(bar.get() + 1))
                        .child(
                            super::bar_button("probe-toggle", super::Lucide::PanelRightOpen, palette)
                                .on_mouse_down(gpui_kit::MouseButton::Left, move |_, _, _| {
                                    pressed.set(pressed.get() + 1)
                                })
                                .on_click(move |_, _, _| clicked.set(clicked.get() + 1)),
                        )
                        .child(
                            super::without_text_selection(div().id("probe-space"))
                                .w(px(100.))
                                .h_full(),
                        ),
                )
                .child(
                    div()
                        .mt(px(12.))
                        .w(px(240.))
                        .child(super::message_text::MessageText::new("probe-text", "conversation text")),
                )
        }
    }

    fn bar_probe(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        &mut gpui_kit::VisualTestContext,
        [std::rc::Rc<std::cell::Cell<usize>>; 3],
    ) {
        use gpui_kit::AppContext;
        cx.update(gpui_kit::init);
        let counts = [(); 3].map(|_| std::rc::Rc::new(std::cell::Cell::new(0)));
        let probe = BarProbe {
            pressed: counts[0].clone(),
            clicked: counts[1].clone(),
            bar: counts[2].clone(),
        };
        let window = cx.add_window(move |window, cx| {
            let probe = cx.new(|_| probe);
            gpui_kit::base::Root::new(probe, window, cx)
        });
        let cx = gpui_kit::VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (cx, counts)
    }

    /// The release of a press that starts a window move never comes (the compositor keeps it on Wayland); the
    /// pointer then moves over the conversation's text with no button held. Returns the text that got selected.
    fn press_then_hover(cx: &mut gpui_kit::VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>) -> String {
        use gpui_kit::{Modifiers, MouseButton, point, px};
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(point(px(200.), px(50.)), None, Modifiers::none());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            gpui_kit::base::TextSelection::selected_text(window, cx).to_string()
        })
    }

    /// A title-bar button keeps its press and click, starts no window move, and leaves no text selection running.
    #[gpui_kit::test]
    fn bar_button_press_without_a_release_selects_nothing(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton, point, px};
        let (cx, [pressed, clicked, bar]) = bar_probe(cx);
        let button = point(px(14.), px(14.));
        cx.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(button, MouseButton::Left, Modifiers::none());
        assert_eq!((pressed.get(), clicked.get()), (1, 1));
        assert_eq!(press_then_hover(cx, button), "");
        assert_eq!(
            (pressed.get(), bar.get()),
            (2, 0),
            "the bar never hears a button's press"
        );
    }

    /// A press on the bar's own space still reaches the bar, which moves the window, and leaves no text selection
    /// running.
    #[gpui_kit::test]
    fn window_drag_from_bar_space_selects_nothing(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{point, px};
        let (cx, [_, _, bar]) = bar_probe(cx);
        assert_eq!(press_then_hover(cx, point(px(70.), px(14.))), "");
        assert_eq!(bar.get(), 1);
    }

    /// Back and Forward (the keys, the mouse's buttons, the arrows) step one place, and stop at the ends.
    #[test]
    fn back_and_forward_step_one_place_and_stop_at_the_ends() {
        assert_eq!(history_step(0, 1, -1), None);
        assert_eq!(history_step(0, 1, 1), None);
        assert_eq!(history_step(2, 3, -1), Some(1));
        assert_eq!(history_step(1, 3, 1), Some(2));
        assert_eq!(history_step(2, 3, 1), None);
    }

    #[test]
    fn initials_take_the_first_and_last_words() {
        assert_eq!(initials("Ada Lovelace").as_ref(), "AL");
        assert_eq!(initials("nexus-xyz").as_ref(), "NE");
        assert_eq!(initials("").as_ref(), "?");
    }

    #[gpui_kit::test]
    fn editor_gutter_and_active_line_share_the_file_pane_surface(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.add_empty_window().update(|window, cx| {
            for dark in [true, false] {
                super::apply_kit_theme(dark, window, cx);
                let palette = crate::palette::Palette::solid_for(dark).frosted(crate::frost::shown());
                let style = &Theme::global(cx).highlight_theme.style;
                assert_eq!(style.editor_gutter_background, Some(gpui_kit::transparent_black()));
                assert_eq!(style.editor_active_line, Some(palette.hover));
            }
        });
    }

    /// Started in Light on a dark system, the kit was switched back to dark after the first frame while the
    /// workspace remembered having applied Light, so Markdown kept the dark theme's white text on the light page.
    #[test]
    fn the_kit_theme_is_applied_again_when_its_mode_moved_underneath() {
        let mut theme = Theme::default();
        theme.font_family = FONT.into();
        theme.mono_font_family = crate::tokens::CODE_FONT.into();
        theme.mode = ThemeMode::Light;
        assert!(kit_theme_is(&theme, false));
        theme.mode = ThemeMode::Dark;
        assert!(!kit_theme_is(&theme, false));
        assert!(kit_theme_is(&theme, true));
        // `Theme::change` loads the stock font back: the interface font is set again.
        theme.font_family = "Inter".into();
        assert!(!kit_theme_is(&theme, true));
    }
}

/// Whether this app has an agent API to ask, from the saved settings and `NEXUS_AGENTS_API_URL`.
fn agent_configured() -> bool {
    nexus_desktop_core::agent::configured(
        crate::desktop_settings::load().agents_api_url.as_deref(),
        &crate::gateway::app_gateway_url(),
    )
}
