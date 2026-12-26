//! Run approved local ACP profiles under the account binding.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::Arc,
};

use nexus_task::SpawnBoxed as _;
use nexus_workbench::{
    Workbench,
    acp_profile::{LocalScope, ProfileId, Profiles},
    api::StartAuthority,
    event::WbEvent,
    local_acp::{
        Admitted, History, LocalEvent, LocalProcess, SessionIdentity, StartLocal, UNAVAILABLE, check_launch_policy,
    },
    session_rows::Names,
    store::custom::{CustomEvent, CustomThread, CustomThreadStatus},
};
use tokio::{runtime::Handle, sync::broadcast::error::RecvError};
use uuid::Uuid;

use nexus_session_types::profile_image::ProfileImage;

use super::{Access, Guard, acp_proposals::Adapter};

/// The live processes by session id.
pub type Runs = HashMap<String, LocalProcess>;

/// What a caller gets when what allowed it to start or stop an agent ended meanwhile.
pub const EXPIRED: &str = "This command's original source authority expired.";

pub const NO_PROCESS: &str = "This custom session has no live process.";
const ENV_UNAVAILABLE: &str = "Desktop cannot supply this profile's environment variables.";

#[derive(Debug)]
pub struct AcpProfileStatus {
    pub id: ProfileId,
    pub name: String,
    pub command_label: String,
    pub reason: Option<&'static str>,
    pub icon: Option<ProfileImage>,
}

impl AcpProfileStatus {
    pub fn launchable(&self) -> bool {
        self.reason.is_none()
    }
}

/// A session on an agent of the person's own to start.
pub struct NewSession {
    pub profile: ProfileId,
    /// The project's id.
    pub project: String,
    pub title: String,
    pub prompt: String,
}

/// A session on an agent of the person's own, as a list shows it.
#[derive(Clone, Debug)]
pub struct CustomSession {
    pub thread: CustomThread,
    /// The agent's name in the approved list, or None when a list may not show one.
    pub profile_name: Option<String>,
    pub profile_icon: Option<ProfileImage>,
}

pub struct AcpRunner<A> {
    adapter: Arc<Adapter<A>>,
    wb: Workbench,
    runtime: Handle,
}

impl<A> Clone for AcpRunner<A> {
    fn clone(&self) -> Self {
        Self {
            adapter: self.adapter.clone(),
            wb: self.wb.clone(),
            runtime: self.runtime.clone(),
        }
    }
}

impl<A: Access> Adapter<A> {
    /// The approved agents, without their icons.
    pub fn approved(&self) -> Result<Vec<AcpProfileStatus>, String> {
        self.with_profile_read(|owner, profiles| profile_status(owner, profiles, false))
    }

    /// The name of each agent that the person approved, also when they revoked it since.
    pub fn names(&self) -> Result<Names, String> {
        self.with_profile_read(|owner, profiles| {
            let names = profiles.names(owner);
            names.map(|(id, name)| (id.to_string(), name.to_owned())).collect()
        })
    }
}

/// An approved agent's icon.
fn icon(id: ProfileId, owner: LocalScope, profiles: &Profiles) -> Option<ProfileImage> {
    let pixels = profiles.icon(id, owner)?;
    Some(ProfileImage::new(pixels.width(), pixels.height(), pixels.into_raw()))
}

fn profile_status(owner: LocalScope, profiles: &Profiles, with_icons: bool) -> Vec<AcpProfileStatus> {
    let policy_allows_launch = check_launch_policy().is_ok();
    profiles
        .approved_profiles(owner)
        .map(|(id, profile)| {
            let reason = if !profile.environment_names().is_empty() {
                Some(ENV_UNAVAILABLE)
            } else if !policy_allows_launch {
                Some(UNAVAILABLE)
            } else {
                profiles.check_approval(id, owner).err()
            };
            AcpProfileStatus {
                id,
                name: profile.name().to_owned(),
                command_label: command_label(profile.command(), profile.args()),
                reason,
                icon: (with_icons && reason.is_none())
                    .then(|| icon(id, owner, profiles))
                    .flatten(),
            }
        })
        .collect()
}

fn command_label(command: &Path, args: &[String]) -> String {
    let mut label = command.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for arg in args {
        label.push(' ');
        if arg.is_empty() || arg.contains(char::is_whitespace) || arg.contains(['"', '\\']) {
            label.push_str(&format!("{arg:?}"));
        } else {
            label.push_str(arg);
        }
    }
    label
}

#[cfg(test)]
#[test]
fn command_label_shows_the_file_name_and_keeps_literal_arguments_distinct() {
    let command = Path::new("tools").join("agents").join("hermes");
    let args = ["acp", "--profile", "work team", ""].map(str::to_owned);
    assert_eq!(
        command_label(&command, &args),
        "hermes acp --profile \"work team\" \"\""
    );
}

impl<A: Access> AcpRunner<A> {
    pub fn new(adapter: Arc<Adapter<A>>, wb: Workbench, runtime: Handle) -> Self {
        Self { adapter, wb, runtime }
    }

    pub fn adapter(&self) -> &Arc<Adapter<A>> {
        &self.adapter
    }

    pub fn workbench(&self) -> &Workbench {
        &self.wb
    }

    pub async fn profiles(&self) -> Result<Vec<AcpProfileStatus>, String> {
        self.profiles_guarded(Arc::new(|| true)).await
    }

    pub async fn profiles_guarded(&self, current: Guard) -> Result<Vec<AcpProfileStatus>, String> {
        let adapter = self.adapter.clone();
        self.runtime
            .spawn_blocking_boxed(move || {
                let unavailable = || nexus_workbench::local_acp::LOCAL_ONLY.to_owned();
                if !current() {
                    return Err(unavailable());
                }
                let profiles = adapter.with_profile_read(|owner, profiles| profile_status(owner, profiles, true))?;
                current().then_some(profiles).ok_or_else(unavailable)
            })
            .await
            .map_err(|_| UNAVAILABLE)?
    }

    /// Start an approved agent. `source` and `current` are what the caller was allowed to do, checked again here.
    pub async fn start(
        &self,
        new: NewSession,
        source: Option<StartAuthority>,
        current: Option<Guard>,
    ) -> Result<CustomThread, String> {
        let NewSession {
            profile,
            project,
            title,
            prompt,
        } = new;
        let runner = self.clone();
        self.adapter
            .use_profiles(
                &self.runtime,
                |_, _| BTreeMap::new(),
                move |_, epoch, owner, profiles| {
                    require_current(current.as_ref())?;
                    if let Some(source) = &source {
                        runner.wb.check_start_scope(source)?;
                    }
                    if profiles
                        .get(profile, owner)
                        .is_some_and(|saved| !saved.profile().environment_names().is_empty())
                    {
                        return Err(ENV_UNAVAILABLE.into());
                    }
                    let project = runner.wb.project(&project)?;
                    let selection = runner
                        .wb
                        .custom_acp_history()
                        .select(SessionIdentity::Acp(profile), profiles)?;
                    let (id, _) = runner.launch(
                        epoch,
                        StartLocal::Fresh {
                            selection,
                            project_id: &project.id,
                            title: &title,
                        },
                        profiles,
                        Path::new(&project.path),
                        prompt,
                        current.as_ref(),
                    )?;
                    runner.wb.custom_acp_history().thread(&id)
                },
            )
            .await
    }

    pub async fn prompt(&self, id: String, text: String) -> Result<(), String> {
        self.send(id, text).await.map(drop)
    }

    /// Sends the message, and starts the agent again when it does not run. Answers the turn that the message gets.
    pub async fn send(&self, id: String, text: String) -> Result<Admitted, String> {
        let runner = self.clone();
        let at = nexus_workbench::now_ms();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, installation| {
                let history = runner.wb.custom_acp_history();
                let thread = history.thread(&id)?;
                if let CustomThreadStatus::Unsupported(_) = thread.status {
                    return Err("This version of Nexus cannot continue this session.".into());
                }
                let sent = adapter.with_runs(epoch, |runs| match runs.get(&id) {
                    Some(process) => process.prompt(text).map(Ok),
                    None => Ok(Err(text)),
                })?;
                let admitted = match sent {
                    Ok(admitted) => admitted,
                    Err(text) => {
                        let project = runner.wb.project(&thread.project_id)?;
                        let (_, mut profiles) = adapter.open_profiles(epoch, installation, |_, _| BTreeMap::new())?;
                        let (_, admitted) = runner.launch(
                            epoch,
                            StartLocal::Resume { id: &id },
                            &mut profiles,
                            Path::new(&project.path),
                            text,
                            None,
                        )?;
                        admitted
                    }
                };
                if let Err(error) = history.record_send(&id, at) {
                    log::warn!("Could not record the send time for local ACP session {id}: {error}");
                }
                Ok(admitted)
            })
            .await
    }

    pub async fn events(&self, id: String) -> Result<Vec<CustomEvent>, String> {
        self.read_history(move |history| history.events(&id)).await
    }

    pub async fn threads(&self) -> Result<Vec<CustomThread>, String> {
        self.read_history(|history| history.threads()).await
    }

    pub fn sidebar_epoch(&self, scope: &str) -> Option<Uuid> {
        self.adapter.sidebar_epoch(scope)
    }

    /// The account's sessions. With `sidebar_epoch` they come from the last read while no session changed, and each
    /// carries the name and icon of an agent that is still approved. Without it, a revoked agent keeps its saved name.
    pub async fn session_rows(&self, sidebar_epoch: Option<Uuid>) -> Result<Vec<CustomSession>, String> {
        let history_revision = *self.wb.local_acp_history_changes().borrow();
        let wb = self.wb.clone();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, installation| {
                let threads =
                    if let Some(rows) = sidebar_epoch.and_then(|epoch| adapter.sidebar_rows(epoch, history_revision)) {
                        rows
                    } else {
                        let rows = wb.custom_acp_history().threads()?;
                        if let Some(epoch) = sidebar_epoch {
                            adapter.remember_sidebar_rows(epoch, history_revision, &rows);
                        }
                        rows
                    };
                let mut rows: Vec<_> = threads
                    .into_iter()
                    .map(|thread| CustomSession {
                        thread,
                        profile_name: None,
                        profile_icon: None,
                    })
                    .collect();
                if rows.is_empty() {
                    return Ok(rows);
                }

                // Cache history only. Approval can change while the session has no new events.
                let profiles = if sidebar_epoch.is_some() {
                    adapter.read_profiles(epoch, installation)
                } else {
                    adapter.open_profiles(epoch, installation, |_, _| BTreeMap::new())
                };
                let (owner, profiles) = match profiles {
                    Ok(read) => read,
                    Err(error) => {
                        log::warn!("Could not read local ACP profile names: {error}");
                        return Ok(rows);
                    }
                };
                if sidebar_epoch.is_some() {
                    let approved = profiles.approved_profiles(owner).collect::<BTreeMap<_, _>>();
                    let mut icons = BTreeMap::new();
                    for row in &mut rows {
                        if let Some(id) = ProfileId::parse(&row.thread.profile)
                            && let Some(profile) = approved.get(&id)
                        {
                            row.profile_name = Some(profile.name().to_owned());
                            row.profile_icon = icons.entry(id).or_insert_with(|| icon(id, owner, &profiles)).clone();
                        }
                    }
                } else {
                    // Outside access still lists the saved profile name after revocation.
                    for row in &mut rows {
                        if let Some(id) = ProfileId::parse(&row.thread.profile)
                            && let Some(profile) = profiles.get(id, owner)
                        {
                            row.profile_name = Some(profile.profile().name().to_owned());
                        }
                    }
                }
                Ok(rows)
            })
            .await
    }

    pub async fn delete(&self, id: String) -> Result<(), String> {
        let runner = self.clone();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                let history = runner.wb.custom_acp_history();
                history.thread(&id)?;
                if let Some(process) = adapter.with_runs(epoch, |runs| Ok(runs.remove(&id)))?
                    && let Err(error) = runner.runtime.block_on(process.stop())
                {
                    adapter.with_runs(epoch, |runs| {
                        runs.entry(id.clone()).or_insert(process);
                        Ok(())
                    })?;
                    return Err(error);
                }
                history.delete(&id)
            })
            .await
    }

    pub async fn read_history<T: Send + 'static>(
        &self,
        read: impl FnOnce(History<'_>) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let wb = self.wb.clone();
        self.adapter
            .run_operation(&self.runtime, move |_, _, _| read(wb.custom_acp_history()))
            .await
    }

    pub async fn update_details(
        &self,
        id: String,
        archived: Option<bool>,
        pinned: Option<bool>,
        name: Option<Option<String>>,
        title: Option<String>,
    ) -> Result<CustomThread, String> {
        let wb = self.wb.clone();
        let runtime = self.runtime.clone();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                let thread = wb.custom_acp_history().update_details(
                    &id,
                    archived,
                    pinned,
                    name.as_ref().map(|name| name.as_deref()),
                    title.as_deref(),
                )?;
                if archived == Some(true)
                    && let Some(process) = adapter.with_runs(epoch, |runs| Ok(runs.remove(&id)))?
                {
                    if let Err(error) = runtime.block_on(process.stop()) {
                        log::debug!("stop archived local ACP session: {error}");
                    }
                    return wb.custom_acp_history().thread(&id);
                }
                Ok(thread)
            })
            .await
    }

    pub async fn stop(&self, id: String) -> Result<(), String> {
        let runner = self.clone();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                runner.wb.custom_acp_history().thread(&id)?;
                if let Some(process) = adapter.with_runs(epoch, |runs| Ok(runs.remove(&id)))? {
                    runner.runtime.block_on(process.stop())?;
                }
                Ok(())
            })
            .await
    }

    pub async fn pending_approvals(&self, id: String) -> Result<Vec<String>, String> {
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                adapter.with_runs(epoch, |runs| {
                    let Some(process) = runs.get(&id) else {
                        return Ok(Vec::new());
                    };
                    Ok(process.pending_approvals())
                })
            })
            .await
    }

    pub async fn decide(&self, id: String, request_id: String, allow: bool) -> Result<(), String> {
        self.on_process(id, move |process| process.decide(request_id, allow))
            .await
    }

    pub async fn interrupt(&self, id: String) -> Result<(), String> {
        self.interrupt_guarded(id, Arc::new(|| true)).await
    }

    pub async fn interrupt_guarded(&self, id: String, valid: Guard) -> Result<(), String> {
        let wb = self.wb.clone();
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                wb.custom_acp_history().thread(&id)?;
                adapter.with_runs(epoch, |runs| {
                    require_current(Some(&valid))?;
                    runs.get(&id).ok_or(NO_PROCESS)?.interrupt()
                })
            })
            .await
    }

    async fn on_process(
        &self,
        id: String,
        action: impl FnOnce(&LocalProcess) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        self.adapter
            .run_operation(&self.runtime, move |adapter, epoch, _| {
                adapter.with_runs(epoch, |runs| action(runs.get(&id).ok_or(NO_PROCESS)?))
            })
            .await
    }

    fn launch(
        &self,
        epoch: Uuid,
        request: StartLocal<'_>,
        profiles: &mut Profiles,
        cwd: &Path,
        prompt: String,
        current: Option<&Guard>,
    ) -> Result<(String, Admitted), String> {
        self.runtime.block_on(async {
            let mut process = self.wb.start_local_acp(request, profiles, cwd).await?;
            if let Err(error) = wait_ready(&mut process).await {
                stop_unadmitted(&process).await;
                return Err(error);
            }
            let id = process.id().to_owned();
            let mut pending = Some(process);
            let result = self.adapter.with_runs(epoch, |runs| {
                require_current(current)?;
                let process = pending.as_ref().expect("pending launch");
                let admitted = process.prompt(prompt)?;
                runs.insert(id.clone(), pending.take().expect("admitted launch"));
                Ok((id, admitted))
            });
            if let Some(process) = pending {
                stop_unadmitted(&process).await;
            }
            result
        })
    }
}

fn require_current(current: Option<&Guard>) -> Result<(), String> {
    if current.is_some_and(|valid| !valid()) {
        return Err(EXPIRED.into());
    }
    Ok(())
}

async fn stop_unadmitted(process: &LocalProcess) {
    if !process.is_finished()
        && let Err(error) = process.stop().await
    {
        log::debug!("local ACP launch cleanup: {error}");
    }
}

async fn wait_ready(process: &mut LocalProcess) -> Result<(), String> {
    let mut refusal = None;
    loop {
        match process.events().recv().await {
            Ok(LocalEvent::Ready { .. }) => return Ok(()),
            Ok(LocalEvent::Recorded {
                event: WbEvent::Error { text, .. },
                ..
            }) => {
                // Workbench can record a second error when it closes the failed launch.
                refusal.get_or_insert(text);
            }

            Ok(LocalEvent::Delta { .. } | LocalEvent::Recorded { .. }) => {}
            Err(RecvError::Closed) => {
                let ended = process.wait().await;
                return Err(refusal
                    .or_else(|| ended.err())
                    .unwrap_or_else(|| "The local ACP agent stopped before opening a session.".into()));
            }
            Err(RecvError::Lagged(_)) => return Err("The local ACP agent sent too many events before opening.".into()),
        }
    }
}
