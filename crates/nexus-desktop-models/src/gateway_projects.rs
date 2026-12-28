//! The Gateway's projects for the window's account, held by its [`ProjectsMode`]: drawn from the saved read at once,
//! then refreshed by the projects probe. The views read the projects from here. Offline, the saved list stays with
//! "Offline · Last updated …", and writes are off; nothing is queued. A rename shows at once and comes back with an
//! inline error when the Gateway refuses it.
//!
//! Local folders join a Gateway project's group through links made by git remote (`project_links` in the workbench
//! store). Local sessions keep their local project; the link only places them. The rules (parsing, matching, the
//! snapshot file) are `project_store.rs`.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{Context, SharedString, Task};
use serde_json::Value;

use super::project_store::{AutoLink, ProjectSummary, auto_links, offline, parse_list, parse_project, rename_error};
use super::projects_mode::{ProjectsEvent, ProjectsMode};
use crate::code_sessions::CodeProject;
use nexus_desktop_services::gateway_call::DetailedRequest;
use nexus_desktop_services::gateway_call::Verb;

/// After a good read, the list is read again this often.
pub const REFRESH: Duration = Duration::from_secs(5 * 60);
/// After a read that could not reach the Gateway.
pub const RETRY: Duration = Duration::from_secs(30);

/// When the list is read again: soon after a read that could not reach the Gateway, else every few minutes.
pub fn refresh_after(offline: bool) -> Duration {
    if offline { RETRY } else { REFRESH }
}

/// The Gateway calls the projects model makes, for the account it reads. The window's account Gateway answers them.
pub trait ProjectsGateway {
    /// `GET /v1/projects` (`nexus_client::projects::LIST`), with its status kept.
    fn list(&self) -> DetailedRequest;
    /// Rename project `id` to `name`. The client sends the write with an idempotency key and retries it with the same
    /// key.
    fn rename(&self, id: &str, name: &str) -> DetailedRequest;
    /// The list this account last read and when (ms since 1970), from the saved reads.
    fn saved_list(&self) -> Option<(Value, i64)>;
    /// `GET` one of the lists New project and Import read (`nexus_client::projects::LINKED_REPOS`, `ORG_MEMBERS`,
    /// `TEAMS`).
    fn read(&self, path: &str) -> DetailedRequest;
    /// A step of New project or Import (`project_create::step_call`), sent with `key` as its `Idempotency-Key`. The
    /// step keeps its key across tries, so the Gateway applies it once.
    fn write_keyed(&self, verb: Verb, path: String, body: Option<Value>, key: String) -> DetailedRequest;
    /// `write_keyed` with the caller's own `If-Match`: the version the person saw.
    fn write_matched(
        &self,
        verb: Verb,
        path: String,
        body: Option<Value>,
        key: String,
        if_match: String,
    ) -> DetailedRequest;
}

/// The Gateway list and when it was read (ms since 1970).
pub struct Listed {
    pub projects: Vec<ProjectSummary>,
    pub read_at_ms: i64,
}

#[derive(Default)]
pub struct ProjectStore {
    /// The saved list, then each good read.
    list: Option<Listed>,
    /// The last read could not reach the Gateway: the list shows with the offline line, and writes are off.
    offline: bool,
    /// How many reads gave a list since the account was read: a caller tells whether a read it asked for answered.
    good_reads: u64,
    /// Names shown before the Gateway answers.
    renames: HashMap<String, String>,
    /// The one line under a project whose write the Gateway refused, until the next action on the sidebar.
    errors: HashMap<String, SharedString>,
    /// Each project's write still answering.
    writes: HashMap<String, Task<()>>,
    /// The links last written to the workbench store, with the scope they were written for.
    sent: Option<(String, Vec<AutoLink>)>,
    /// The groups file's drops (folder, revision) when `sent` was returned: a new drop is a change too, so it reaches
    /// the store.
    sent_drops: Vec<(String, u64)>,
    /// `sent` changed while nothing could write the store (no runner yet): the next chance writes it.
    unwritten: bool,
    /// The store refused `sent`: it stays pending but isn't sent again until the links change, or a paced retry
    /// releases it (`retry`). Each refusal refreshes the window, which would otherwise send it again at once, in a loop.
    held: bool,
    /// The held links' retries after refusals that can clear by themselves (`link_retry.rs`).
    retry: crate::link_retry::Retry,
    /// The next refresh.
    next: Option<Task<()>>,
    /// Each linked local project's folder, read once.
    folders: HashMap<String, Option<SharedString>>,
    /// New project's and Import's writes, the import offer's read and what they show (`project_writes.rs`).
    pub(super) ops: super::project_writes::Writes,
    /// The project page's members, secrets and setup, and each project's setup status (`project_parts.rs`).
    pub(super) parts: super::project_parts::Parts,
    /// Deletes asked here, and the projects that left the list (`gateway_project_delete.rs`).
    pub(super) gone: super::gateway_project_delete::Gone,
}

impl ProjectStore {
    /// Another account, organization or Gateway: nothing of this one shows there. The retry generation goes on, so a
    /// timer armed before never releases a hold made after.
    pub fn forget(&mut self) {
        let mut retry = std::mem::take(&mut self.retry);
        retry.reset();
        *self = Self {
            retry,
            ..Self::default()
        };
    }

    /// Take a good read of the list, made at `at`. One that does not parse changes nothing.
    fn take(&mut self, value: &Value, at: i64) -> bool {
        match parse_list(value) {
            Ok(projects) => {
                // A project the list held and this read doesn't is gone: deleted, or the person left it.
                if let Some(old) = &self.list {
                    for project in &old.projects {
                        if !projects.iter().any(|kept| kept.id == project.id) {
                            self.gone.left(project.clone(), false);
                        }
                    }
                }
                self.list = Some(Listed {
                    projects,
                    read_at_ms: at,
                });
                self.offline = false;
                self.good_reads += 1;
                true
            }
            Err(error) => {
                eprintln!("nexus-desktop-gpui: projects list: {error}");
                false
            }
        }
    }

    /// A project the Gateway just made: it shows at once, before the list is read again.
    pub(super) fn add_made(&mut self, project: ProjectSummary) {
        let Some(listed) = &mut self.list else {
            return;
        };
        match listed.projects.iter_mut().find(|known| known.id == project.id) {
            Some(known) => *known = project,
            None => listed.projects.insert(0, project),
        }
    }

    /// Take project `id` out of the list, as the Gateway just deleted it. Answers it, if it was listed.
    pub(super) fn remove_listed(&mut self, id: &str) -> Option<ProjectSummary> {
        let listed = self.list.as_mut()?;
        let at = listed.projects.iter().position(|project| project.id == id)?;
        self.renames.remove(id);
        self.errors.remove(id);
        Some(listed.projects.remove(at))
    }

    /// A listed project by id.
    pub(super) fn listed_project(&self, id: &str) -> Option<&ProjectSummary> {
        self.list.as_ref()?.projects.iter().find(|project| project.id == id)
    }

    /// A listed project by id, to change it after a write (`project_repo_edit.rs`).
    pub(super) fn listed_project_mut(&mut self, id: &str) -> Option<&mut ProjectSummary> {
        self.list.as_mut()?.projects.iter_mut().find(|project| project.id == id)
    }

    /// The name a project shows: the one being saved, else the Gateway's.
    fn name_of(&self, project: &ProjectSummary) -> String {
        self.renames
            .get(&project.id)
            .cloned()
            .unwrap_or_else(|| project.name.clone())
    }
}

impl ProjectsMode {
    /// The Gateway projects, in Gateway mode, once a list is known (saved or read). None in Local mode.
    pub fn gateway_projects(&self) -> Option<&Listed> {
        self.mode.gateway().then_some(self.store.list.as_ref()).flatten()
    }

    /// Gateway mode with no list yet: the sidebar draws skeleton rows.
    pub fn loading(&self) -> bool {
        self.mode.gateway() && self.store.list.is_none()
    }

    /// Gateway mode, and the last read could not reach the Gateway: the offline line, and no writes.
    pub fn offline(&self) -> bool {
        self.mode.gateway() && self.store.offline
    }

    /// How many reads of this account's list answered with a list. A failed, dropped or timed-out read adds none.
    pub fn good_reads(&self) -> u64 {
        self.store.good_reads
    }

    /// The name a project shows: the one being saved, else the Gateway's.
    pub fn name_of(&self, project: &ProjectSummary) -> String {
        self.store.name_of(project)
    }

    pub fn error_of(&self, id: &str) -> Option<SharedString> {
        self.store.errors.get(id).cloned()
    }

    /// A linked local project's folder, as shown.
    pub fn folder(&self, local: &str) -> Option<SharedString> {
        self.store.folders.get(local).cloned().flatten()
    }

    /// The next action on the sidebar clears the inline errors. True when one was shown.
    pub fn clear_errors(&mut self) -> bool {
        let had = !self.store.errors.is_empty();
        self.store.errors.clear();
        had
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn refresh_scheduled(&self) -> bool {
        self.store.next.is_some()
    }

    /// The saved list for the account just read, drawn before the probe answers.
    pub(super) fn load_snapshot(&mut self, gateway: Option<&dyn ProjectsGateway>) {
        self.store.forget();
        // The account's own snapshot (`project_store::save_snapshot_in_background`), else the saved read, which a write may have cleared.
        let snapshot = self
            .scope
            .as_deref()
            .and_then(super::project_store::load_snapshot)
            .or_else(|| gateway.and_then(|gateway| gateway.saved_list()));
        if let Some((value, at)) = snapshot {
            self.store.take(&value, at);
        }
    }

    /// What a probe answered (`None`: it passed its deadline). A good list replaces the one shown; a read that could not
    /// reach the Gateway keeps it, offline; any other failure keeps it as it is. In Gateway mode the list is read again
    /// later: soon after a failure, every few minutes after a good read.
    pub(super) fn listed(&mut self, answer: Option<&nexus_client::Result<Value>>, cx: &mut Context<Self>) {
        match answer {
            Some(Ok(value)) => {
                let now = nexus_desktop_services::clock::now_ms();
                // Kept only in Gateway mode: Local mode has no list to keep.
                if self.store.take(value, now)
                    && self.mode.gateway()
                    && let Some(scope) = self.scope.as_deref()
                {
                    super::project_store::save_snapshot_in_background(scope.to_string(), value.clone(), now, cx);
                }
            }
            Some(Err(error)) if offline(error) => self.store.offline = true,
            None => self.store.offline = true,
            Some(Err(_)) => {}
        }
        if !self.mode.gateway() {
            self.store.next = None;
            // Local mode draws the same import offer, greyed where it needs projects: the window reads what could join.
            cx.emit(ProjectsEvent::Listed);
            return;
        }
        cx.emit(ProjectsEvent::Listed);
        // The list carries no setup status: each project's chip reads its own (`project_parts.rs`).
        if matches!(answer, Some(Ok(_))) {
            self.read_statuses(cx);
        }
        let timer = cx.background_executor().timer(refresh_after(self.store.offline));
        self.store.next = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| {
                let gateway = this.gateway.clone();
                this.refresh(gateway, cx)
            });
        }));
    }

    /// Rename Gateway project `id` to `to` through `gateway`: it shows at once; a refusal brings the old name back with
    /// one line under the row. `org` is the organization's display name, for that line.
    pub fn rename(
        &mut self,
        id: &str,
        to: String,
        org: String,
        gateway: Option<Rc<dyn ProjectsGateway>>,
        cx: &mut Context<Self>,
    ) {
        let to = to.trim().to_string();
        self.clear_errors();
        let Some(current) = self
            .store
            .list
            .as_ref()
            .and_then(|listed| listed.projects.iter().find(|project| project.id == id))
            .map(|project| self.store.name_of(project))
        else {
            return;
        };
        if to.is_empty() || to == current || self.offline() {
            return;
        }
        let Some(gateway) = gateway else {
            return;
        };
        self.store.renames.insert(id.to_string(), to.clone());
        let request = gateway.rename(id, &to);
        let scope = self.scope.clone();
        let project = id.to_string();
        let task = cx.spawn(async move |this, cx| {
            let answer = request.await;
            let _ = this.update(cx, |this, cx| {
                this.renamed(scope.as_deref(), &project, &to, &org, answer, cx)
            });
        });
        self.store.writes.insert(id.to_string(), task);
        cx.notify();
    }

    fn renamed(
        &mut self,
        scope: Option<&str>,
        id: &str,
        to: &str,
        org: &str,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        // An answer for an account or organization left meanwhile changes nothing here.
        if self.scope.as_deref() != scope {
            return;
        }
        self.store.writes.remove(id);
        if self.store.renames.get(id).map(String::as_str) == Some(to) {
            self.store.renames.remove(id);
        }
        match answer {
            Ok(value) => {
                let name = parse_project(&value).map_or_else(|_| to.to_string(), |project| project.name);
                if let Some(listed) = &mut self.store.list
                    && let Some(project) = listed.projects.iter_mut().find(|project| project.id == id)
                {
                    project.name = name;
                }
            }
            Err(error) => {
                self.store
                    .errors
                    .insert(id.to_string(), rename_error(&error, to, org).into());
            }
        }
        cx.notify();
    }

    /// The links this computer's folders (`local`) make with the Gateway list (`project_store::auto_links`), with the
    /// scope they are for, when they changed since the last ones returned. The window writes them to the workbench,
    /// which keeps them; the sidebar places sessions by the same rule, so a store that cannot be written (the Nexus app
    /// holds it) changes nothing on screen. `folder` reads a linked local project's folder, once each. `picks` is the
    /// Gateway project the person put a local project in (Import), by the local project's id, and `rev` its revision
    /// (0 before its first save). `drops` are the groups file's drops (folder, revision): the window sends them with the
    /// links, and a change of a pick's revision or of the drops alone counts as a change.
    /// The links [`Self::link`] last returned, with their scope.
    pub fn links(&self) -> Option<(&str, &[AutoLink])> {
        self.store
            .sent
            .as_ref()
            .map(|(scope, links)| (scope.as_str(), links.as_slice()))
    }

    pub fn link(
        &mut self,
        local: &[CodeProject],
        picks: &dyn Fn(&str) -> Option<String>,
        rev: &dyn Fn(&str) -> u64,
        drops: Vec<(String, u64)>,
        folder: impl Fn(&str) -> Option<SharedString>,
    ) -> Option<(String, Vec<AutoLink>)> {
        let scope = self.scope.clone()?;
        let mut links = auto_links(&self.gateway_projects()?.projects, local, picks);
        for link in links.iter_mut().filter(|link| link.manual) {
            link.rev = rev(&link.local_project_id);
        }
        for link in &links {
            if !self.store.folders.contains_key(&link.local_project_id) {
                let path = folder(&link.local_project_id);
                self.store.folders.insert(link.local_project_id.clone(), path);
            }
        }
        if self
            .store
            .sent
            .as_ref()
            .is_some_and(|(sent, old)| *sent == scope && *old == links)
            && self.store.sent_drops == drops
        {
            return None;
        }
        self.store.sent = Some((scope.clone(), links.clone()));
        self.store.sent_drops = drops;
        self.store.unwritten = false;
        self.store.held = false;
        self.store.retry.reset();
        Some((scope, links))
    }

    /// The links [`Self::link`] returned could not be written: no runner held the store yet. The next
    /// [`Self::take_unwritten`] gives them again.
    pub fn mark_unwritten(&mut self) {
        self.store.unwritten = self.store.sent.is_some();
    }

    /// The store didn't take `links` for `scope`, or the write was dropped because the window left that account. When
    /// they are still the last links returned they stay pending, held: they go again only once they change, or whole
    /// when the window comes back to Gateway mode or that account ([`Self::take_unwritten`]). Answers whether it held
    /// them: only then may a retry be armed for them.
    pub fn mark_unwritten_if_sent(&mut self, scope: &str, links: &[AutoLink]) -> bool {
        let last = self
            .store
            .sent
            .as_ref()
            .is_some_and(|(sent, last)| sent == scope && last == links);
        if last {
            self.store.unwritten = true;
            self.store.held = true;
            self.store.retry.hold();
        }
        last
    }

    /// Take a retry of the links held now, after a refusal that can clear by itself: the timer's generation and wait.
    /// None when nothing is held, or every retry of these links was taken.
    pub fn arm_retry(&mut self, jitter: f64) -> Option<(u64, Duration)> {
        if !self.store.held {
            return None;
        }
        self.store.retry.arm(jitter)
    }

    /// A retry's timer, armed with `generation`, ran out. When its hold is still the current one, in Gateway mode and
    /// the same account, the held links are released: the next [`Self::take_unwritten`] gives them. Answers whether
    /// it released them.
    pub fn release_retry(&mut self, generation: u64) -> bool {
        let same_account = self
            .store
            .sent
            .as_ref()
            .is_some_and(|(scope, _)| self.scope.as_deref() == Some(scope.as_str()));
        let release = self.store.held && self.store.retry.current(generation) && self.mode().gateway() && same_account;
        if release {
            self.store.held = false;
        }
        release
    }

    /// The write of `links` for `scope` was dropped because the window left that account or visit. When they are still
    /// the last links returned they are forgotten as sent, so the window's next links there are written whole.
    pub fn forget_if_sent(&mut self, scope: &str, links: &[AutoLink]) {
        if self
            .store
            .sent
            .as_ref()
            .is_some_and(|(sent, last)| sent == scope && last == links)
        {
            self.store.sent = None;
            self.store.unwritten = false;
            self.store.held = false;
            self.store.retry.reset();
        }
    }

    /// The last links returned, once, when they were never written ([`Self::mark_unwritten`]), and not when the store
    /// refused them. None once the window left Gateway mode or that account: links pending then are dropped, and
    /// forgotten as sent, so the window's next links in Gateway mode are written whole.
    pub fn take_unwritten(&mut self) -> Option<(String, Vec<AutoLink>)> {
        if !self.store.unwritten {
            return None;
        }
        let (scope, links) = self.store.sent.clone()?;
        if !self.mode().gateway() || self.scope.as_deref() != Some(scope.as_str()) {
            self.store.unwritten = false;
            self.store.sent = None;
            self.store.retry.reset();
            return None;
        }
        if self.store.held {
            return None;
        }
        self.store.unwritten = false;
        Some((scope, links))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects_mode::Mode;

    /// Links the store didn't take stay pending but aren't given again until they change. Leaving Gateway mode or the
    /// account drops them and forgets them as sent.
    #[test]
    fn links_the_store_did_not_take_wait_until_gateway_mode_or_the_account_ends() {
        let links = vec![AutoLink {
            gateway_project_id: "web".into(),
            repo_key: "github.com/acme/web".into(),
            local_project_id: "l-web".into(),
            manual: true,
            rev: 1,
        }];
        let mut mode = ProjectsMode {
            scope: Some("s".into()),
            mode: Mode::Gateway,
            ..Default::default()
        };
        let sent = |mode: &mut ProjectsMode| {
            mode.store.sent = Some(("s".into(), links.clone()));
            mode.store.unwritten = false;
            mode.store.held = false;
        };
        sent(&mut mode);
        // A refusal refreshes the window: sending them again then would loop.
        mode.mark_unwritten_if_sent("s", &links);
        assert_eq!(mode.take_unwritten(), None, "held until they change");
        // A failed write of links since replaced: the newer ones went anyway.
        sent(&mut mode);
        mode.mark_unwritten_if_sent("s", &[]);
        assert_eq!(mode.take_unwritten(), None);
        // A write dropped because the window left: forgotten, so the next links there are written whole.
        mode.forget_if_sent("s", &links);
        assert_eq!(mode.links(), None);
        // Gateway mode ended, or another account: dropped, and forgotten as sent (D167, #2092 major 3), so the same
        // links are written again once the window is back.
        for leave in [
            |mode: &mut ProjectsMode| mode.mode = Mode::Local,
            |mode: &mut ProjectsMode| mode.scope = Some("t".into()),
        ] {
            mode.mode = Mode::Gateway;
            mode.scope = Some("s".into());
            sent(&mut mode);
            mode.mark_unwritten_if_sent("s", &links);
            leave(&mut mode);
            assert_eq!(mode.take_unwritten(), None);
            assert_eq!(mode.links(), None);
        }
    }
}
