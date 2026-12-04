//! What a window holds for one organization's sign-in, and the one step that lets go of it.
//!
//! A window leaves its organization four ways: the switcher (`switch_org`), a new sign-in over its account
//! (`Event::SignedIn` after another window's switch), an account read that names another organization, and sign-out or a
//! Gateway switch (`clear_session`). Each runs `leave_org`, so a field added here is forgotten on every way out. The next
//! organization's lists come back with `SignedIn` and `Event::Account` (`org_entered`).
//!
//! Late answers of the old sign-in are dropped where they land: Gateway's reads go through `Event::ReadSnapshot`, and a
//! Code access read names its credential (`CodeEvent::Access`).

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::gateway_groups::GatewayGroups;
use super::overlay::OverlaySlot;
use super::project_page::{PageEvent, ProjectPage, Tab, Target};
use super::projects_mode::{Cloud, CloudLink};
use super::{View, Workspace, inbox_view, team_presence};
use crate::gateway::Account;
use crate::models::gateway_projects::ProjectsGateway;
use crate::models::projects_mode::{self, ProjectsEvent, ProjectsMode};
use gpui_kit::*;

/// What a window holds for the organization it shows: who is signed in there, who pays and what was spent, the team,
/// and its Gateway projects. `leave_org` forgets all of it except `had_account` and `projects_mode`, which keys its own
/// state by account and organization and reads again on the next account.
pub(super) struct OrgScope {
    /// Who is signed in and in which organization (`GET /v1/tenants/me`).
    pub(super) account: Option<Account>,
    /// This window has had an account before: a later sign-in (another Gateway or organization) may open the last
    /// place again, as a launch's first window does ([`last_place::landing`]).
    pub(super) had_account: bool,
    pub(super) team_presence: team_presence::TeamPresence,
    /// `GET /v1/spend` as last read, for the composer's pay notice (`pay_notice.rs`).
    pub(super) spend: Option<serde_json::Value>,
    /// `GET /v1/people/me/budget` as last read: an owner's or admin's own month, for the sidebar's budget card.
    pub(super) own_budget: Option<serde_json::Value>,
    /// Whether the organization's Gateway has projects on, and its projects: its own model (`models/projects_mode.rs`).
    pub(super) projects_mode: Entity<ProjectsMode>,
    /// The window's own state for the organization's projects: a name being edited in its row, and the project page
    /// over the main area (`project_ui.rs`).
    pub(super) project_ui: super::project_ui::ProjectUi,
}

impl OrgScope {
    /// No organization yet. The projects mode is the window's own model, made before the window subscribes to it.
    pub(super) fn new(projects_mode: Entity<ProjectsMode>) -> Self {
        Self {
            account: None,
            had_account: false,
            team_presence: Default::default(),
            spend: None,
            own_budget: None,
            projects_mode,
            project_ui: Default::default(),
        }
    }
}

impl Workspace {
    /// Forget everything this window read for the organization it shows. Its chats' answers stop; what streamed stays on
    /// screen. Navigation and the open view stay: each way out decides where the window goes. A delete question at the
    /// foot of the window is its own view: this takes it away first.
    pub(super) fn leave_org(&mut self, cx: &mut Context<Self>) {
        self.dismiss_delete_notice(cx);
        self.cancel_live_chats();
        self.chat_share = None;
        self.forget_org_pays();
        // Auto's preview and its pending answer were the old sign-in's.
        self.auto_route = Default::default();
        self.free_start_max = None;
        self.org_scope.account = None;
        // No organization's picks until the next one is entered: a pick made meanwhile is not saved under this one.
        crate::pages::subscriptions::leave_org();
        self.settings.clear_account();
        self.onboarding.forget_plans();
        self.sessions.clear();
        self.chat_open.kept.clear();
        // The runner reads the next organization's when its scope changes (`CodeRunner::set_scope`).
        crate::live_fields::forget();
        self.sessions_loaded = false;
        self.sessions_error = None;
        self.projects.clear();
        self.archived_code.clear();
        self.archived_projects.clear();
        self.archived_chats = None;
        self.inbox = 0;
        self.inbox_state = inbox_view::InboxState::new();
        self.org_scope.team_presence = Default::default();
        // A rename or a project page still open names the old organization's project.
        self.org_scope.project_ui = Default::default();
        self.chat_skills = Default::default();
        self.library.lists = None;
        // An artifact or a chat still opening answers for the old organization, and is dropped: nothing waits on it.
        self.library_opening = None;
        // The reader and the sessions that opened pages belong to the old organization too.
        self.library.reader = None;
        self.library.origins.clear();
        self.page_opening = None;
        self.page_opening_auto = false;
        self.models_page.providers = None;
        // A search still on its way answers for the old organization.
        if let Some(open) = self.overlay.palette() {
            open.entity.update(cx, |palette, cx| palette.org_changed(cx));
        }
    }

    /// The window's account is `org`'s now (its first account, or a switch): new sessions start on the agent accounts
    /// `org` chose, and an agent it chose none for is asked for on New session. A personal organization never takes
    /// over a work login.
    pub(super) fn enter_org_accounts(&mut self, org: &str, cx: &mut Context<Self>) {
        // Tests never write the settings file, and `off_thread` is an OS thread the test scheduler cannot follow.
        if cfg!(test) {
            return;
        }
        let entering = crate::pages::subscriptions::enter_org(org.to_string());
        cx.spawn(async move |this, cx| {
            let saved = entering.await;
            let _ = this.update(cx, |this, cx| {
                match saved {
                    Ok(settings) => {
                        this.settings_saved(&settings);
                        this.plan_probe.forget();
                        this.probe_plans(cx);
                        this.recheck_readiness(cx);
                    }
                    Err(error) => eprintln!("nexus-desktop-gpui: could not apply the organization's accounts: {error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The window shows another organization than before, after a switch or a failed one: read again what `leave_org`
    /// forgot and `SignedIn` does not read (the lists of the view on screen, and who may pay for a new session).
    pub(super) fn org_entered(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if let Some(runner) = &self.runner {
            runner.load_access();
        }
        self.refresh_code(cx);
        if self.sidebar.state(cx).archived_open {
            self.load_archived(cx);
        }
        match self.view {
            View::Inbox => self.reload_inbox(),
            View::Models => account_gateway.list_providers(),
            // Library reads again on every account (its audience labels name the organization).
            _ => {}
        }
    }

    /// The window follows its projects model: its parts redraw with the mode and the list, and this computer's folders
    /// link to a Gateway list when one arrives.
    pub(super) fn follow_projects(projects_mode: &Entity<ProjectsMode>, cx: &mut Context<Self>) -> [Subscription; 2] {
        [
            cx.observe(projects_mode, |_, _, cx| cx.notify()),
            cx.subscribe(projects_mode, |this, _, event, cx| match event {
                ProjectsEvent::Listed => {
                    this.link_project_folders(cx);
                    this.read_linked_for_offer(cx);
                }
                // New project's dialog and Import's sheet were the last account's, or Gateway mode's.
                ProjectsEvent::Reset => {
                    this.groups.new_project = None;
                    this.groups.import_sheet = None;
                }
                ProjectsEvent::Made(id) => {
                    if this.groups.new_project.take().is_some() {
                        this.open_made_project(id, cx);
                    }
                }
            }),
        ]
    }

    /// The organization's name as the person reads it.
    pub(super) fn org_shown(&self) -> String {
        self.org_scope
            .account
            .as_ref()
            .map(|account| {
                if account.org_name.is_empty() {
                    account.org.clone()
                } else {
                    account.org_name.clone()
                }
            })
            .unwrap_or_default()
    }

    /// Whether the account is a personal organization (its projects are only the person's).
    pub(super) fn personal_org(&self) -> bool {
        self.org_scope.account.as_ref().is_some_and(|account| account.personal)
    }

    /// Who opens New project, for its dialog (`new_project::Who`).
    pub(super) fn project_who(&self) -> super::new_project::Who {
        let account = self.org_scope.account.as_ref();
        super::new_project::Who {
            org: self.org_shown(),
            personal_org: self.personal_org(),
            admin: account.is_some_and(|account| matches!(account.role.as_str(), "owner" | "admin")),
            name: account
                .map(|account| {
                    if account.name.is_empty() {
                        account.email.clone()
                    } else {
                        account.name.clone()
                    }
                })
                .unwrap_or_default(),
            id: account.and_then(|account| account.person_id.clone().or(account.user_id.clone())),
        }
    }

    /// Read the organization's linked repositories for the import offer, once per account, in both modes, when a
    /// folder here could join and the offer was not dismissed (`ProjectsMode::read_linked_for_offer`).
    pub(super) fn read_linked_for_offer(&mut self, cx: &mut Context<Self>) {
        let mode = self.org_scope.projects_mode.read(cx);
        let Some(scope) = mode.offer_scope() else {
            return;
        };
        if self.groups.groups.import_dismissed(&scope) || mode.linked_for_offer().is_some() {
            return;
        }
        // Local mode has no Gateway list: every folder here with a remote could join.
        let unplaced = if mode.mode().gateway() {
            self.gateway_view(cx).is_some_and(|view| view.unplaced())
        } else {
            crate::models::project_import::Inputs::local_unplaced(&self.projects)
        };
        if !unplaced {
            return;
        }
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.read_linked_for_offer(gateway, cx));
    }

    /// Retry a made project's missing steps from its group's line (`ProjectsMode::retry_gap`).
    pub(super) fn retry_gap(&mut self, id: &str, cx: &mut Context<Self>) {
        let (org, gateway) = (self.org_shown(), self.projects_gateway());
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.retry_gap(id, org, gateway, cx));
    }

    /// The account Gateway the projects model calls (`models/gateway_projects.rs`), while signed in.
    pub(super) fn projects_gateway(&self) -> Option<Rc<dyn ProjectsGateway>> {
        self.account_gateway()
            .map(|gateway| Rc::new(gateway) as Rc<dyn ProjectsGateway>)
    }

    /// The account was read: projects on or off for its organization (`models/projects_mode.rs`). Another account or
    /// organization draws its saved mode and list at once, then probes once.
    pub(super) fn projects_account_read(&mut self, account: &Account, cx: &mut Context<Self>) {
        let scope = projects_mode::scope(self.gateway.url(), account);
        // This sign-in's account, for an offline start whose account read fails (`projects_signed_in`).
        if let (Some(scope), Some(marker)) = (scope.as_deref(), self.gateway.marker())
            && let Err(error) = projects_mode::remember(self.gateway.url(), &marker, scope)
        {
            eprintln!("nexus-desktop-gpui: projects account: {error}");
        }
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.account_read(scope, gateway, cx));
    }

    /// Signed in, before the account is read: the account this sign-in was last in draws its saved mode and list.
    pub(super) fn projects_signed_in(&mut self, cx: &mut Context<Self>) {
        if self.org_scope.projects_mode.read(cx).scope().is_some() {
            return;
        }
        let remembered = self
            .gateway
            .marker()
            .and_then(|marker| projects_mode::remembered(self.gateway.url(), &marker));
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.signed_in(remembered, gateway, cx));
    }

    /// Read the Gateway's projects again, unless a read is on its way.
    pub(super) fn projects_refresh(&mut self, cx: &mut Context<Self>) {
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.refresh(gateway, cx));
    }

    /// Gateway mode, and the last read could not reach the Gateway: the offline line, and no writes.
    pub(super) fn projects_offline(&self, cx: &App) -> bool {
        self.org_scope.projects_mode.read(cx).offline()
    }

    /// The Gateway projects as the sidebar's groups (`gateway_groups.rs`); None in Local mode or before any list.
    pub(super) fn gateway_view<'a>(&'a self, cx: &'a App) -> Option<GatewayGroups<'a>> {
        GatewayGroups::new(
            self.org_scope.projects_mode.read(cx),
            &self.groups.groups,
            &self.projects,
        )
    }

    /// Rename Gateway project `id` to `to` (`ProjectsMode::rename`).
    pub(super) fn rename_gateway_project(&mut self, id: &str, to: String, cx: &mut Context<Self>) {
        let org = self.org_shown();
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.rename(id, to, org, gateway, cx));
    }

    /// Link this computer's folders to the Gateway projects by git remote (`ProjectsMode::link`), and write the links
    /// to the workbench store when they changed.
    pub(super) fn link_project_folders(&mut self, cx: &mut Context<Self>) {
        let code = self.code.as_ref();
        let folder = |local: &str| {
            code.and_then(|code| {
                code.project_folder(local)
                    .ok()
                    .map(|path| crate::pages::desktop_app::tilde(&path.to_string_lossy()).into())
            })
        };
        // A folder the person put in a project (Import) is linked as their own pick.
        let groups = &self.groups.groups;
        let picks = |local: &str| groups.gateway_link(local).map(str::to_string);
        let changed = self
            .org_scope
            .projects_mode
            .update(cx, |mode, _| mode.link(&self.projects, &picks, folder));
        let (Some((scope, links)), Some(runner)) = (changed, &self.runner) else {
            return;
        };
        let now = crate::code::now_ms();
        let rows = links
            .into_iter()
            .map(|link| nexus_workbench::project_links::ProjectLink {
                gateway_project_id: link.gateway_project_id,
                repo_key: link.repo_key,
                local_project_id: link.local_project_id,
                manual: link.manual,
                linked_at: now,
            })
            .collect();
        runner.set_project_links(scope, rows);
    }

    /// How the project cloud parts are drawn (`projects_mode.rs`); `None` with no account in Local mode.
    pub(super) fn project_cloud(&self, cx: &App) -> Option<Cloud> {
        Cloud::of(
            self.org_scope.account.as_ref(),
            self.org_scope.projects_mode.read(cx).mode(),
        )
    }

    /// Row `row`'s cloud parts: a Gateway project's group (Gateway mode), or a project on this computer (Local mode).
    /// None for a row with nothing to open.
    pub(super) fn project_link(&self, row: &str, cx: &Context<Self>) -> Option<CloudLink> {
        let cloud = self.project_cloud(cx)?;
        let mode = self.org_scope.projects_mode.read(cx);
        let setup = match cloud {
            Cloud::Available => {
                let id = super::gateway_groups::gateway_id(row)?;
                mode.gateway_projects()?
                    .projects
                    .iter()
                    .find(|project| project.id == id)?;
                mode.setup_of(id).cloned()
            }
            Cloud::Unavailable(_) => None,
        };
        let workspace = cx.entity().downgrade();
        let target = row.to_string();
        Some(CloudLink {
            cloud,
            setup,
            row: row.to_string(),
            open: Rc::new(move |tab, window, cx| {
                let _ = workspace.update(cx, |this, cx| this.open_project_page(&target, tab, window, cx));
            }),
        })
    }

    /// Open row `row`'s project page on `tab` (`project_ui.rs`).
    pub(super) fn open_project_page(&mut self, row: &str, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        let Some(cloud) = self.project_cloud(cx) else {
            return;
        };
        let target = match cloud {
            Cloud::Available => Target::Gateway {
                id: super::gateway_groups::gateway_id(row).unwrap_or(row).to_string(),
            },
            Cloud::Unavailable(line) => {
                let project = self.projects.iter().find(|project| project.id == row);
                Target::Local {
                    name: project.map_or_else(|| row.to_string(), |project| project.name.clone()),
                    folder: self.code.as_ref().and_then(|code| {
                        code.project_folder(row)
                            .ok()
                            .map(|path| crate::pages::desktop_app::tilde(&path.to_string_lossy()).into())
                    }),
                    line,
                }
            }
        };
        let org = self.org_shown();
        // From the projects model, not the window's account field, which moves between shapes of `Workspace`.
        let person = self.org_scope.projects_mode.read(cx).person();
        let mode = self.org_scope.projects_mode.clone();
        let under = self.view_key();
        let row = row.to_string();
        let page = cx.new(|cx| ProjectPage::new(row, target, tab, org, person, mode, under, window, cx));
        let subscription = cx.subscribe_in(&page, window, |this, _, event: &PageEvent, window, cx| match event {
            PageEvent::Closed => this.close_project_page(cx),
            PageEvent::Session { row, prompt } => {
                this.close_project_page(cx);
                this.open_new_code_in(row.clone(), window, cx);
                let prompt = prompt.clone();
                this.composer
                    .text
                    .update(cx, |state, cx| state.set_value(prompt, window, cx));
            }
        });
        self.org_scope.project_ui.open(page, subscription);
        cx.notify();
    }

    pub(super) fn close_project_page(&mut self, cx: &mut Context<Self>) {
        if self.org_scope.project_ui.close() {
            cx.notify();
        }
    }

    /// The open project page as the main area, unless it went stale (`ProjectUi::shown`).
    pub(super) fn render_project_page(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (under, cloud) = (self.view_key(), self.project_cloud(cx));
        self.org_scope.project_ui.shown(under, cloud, cx)
    }

    /// What the main area shows, as a number: the view and, for a session, which one.
    fn view_key(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::mem::discriminant(&self.view).hash(&mut hasher);
        match &self.view {
            View::Code(view) => view.id.hash(&mut hasher),
            View::Chat => self.current.hash(&mut hasher),
            View::Settings(section) => format!("{section:?}").hash(&mut hasher),
            View::Page(page) => format!("{page:?}").hash(&mut hasher),
            _ => {}
        }
        hasher.finish()
    }
}

#[cfg(test)]
#[path = "project_store_tests.rs"]
mod project_store_tests;
