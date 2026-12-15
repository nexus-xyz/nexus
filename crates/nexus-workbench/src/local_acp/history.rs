use super::{LaunchRequest, SessionIdentity, Start, resolve};
use crate::acp_profile::{LocalScope, ProfileId, Profiles};
use crate::event::{ThreadStatus, WbEvent};
use crate::store::custom::{CustomEvent, CustomEventBody, CustomThread, HistoryScope};
use crate::{Result, Store, Workbench};
use uuid::Uuid;

/// Access to custom sessions through the active Desktop account.
pub struct History<'a>(&'a Workbench);

/// A handle for a saved run. Event delivery checks its owner against the current account.
pub struct Run {
    id: String,
    scope: HistoryScope,
}

impl Run {
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Workbench {
    pub fn custom_acp_history(&self) -> History<'_> {
        History(self)
    }
}

impl History<'_> {
    fn with_owner<T>(&self, operation: impl FnOnce(&Store, LocalScope, HistoryScope) -> Result<T>) -> Result<T> {
        let wb = self.0;
        let recovery = wb.inner.custom_recovery.as_ref().ok_or(super::LOCAL_ONLY)?;
        let mut operation = Some(operation);
        let mut result = Err(super::LOCAL_ONLY.into());
        wb.inner.host.with_local_acp_owner(&mut |scope, owner| {
            if let Some(operation) = operation.take() {
                result = if scope == wb.config().scope {
                    HistoryScope::new(scope, owner.installation, owner.user).and_then(|scope| {
                        let store = wb.store();
                        {
                            let mut recovered = recovery.lock().unwrap_or_else(|err| err.into_inner());
                            if !recovered.contains(&scope) {
                                // The process owns the store. Recover only this account, even if sign-in happened
                                // after startup. Remote cleanup stays pending in its separate ledger.
                                store.recover_custom(&scope)?;
                                recovered.insert(scope.clone());
                            }
                        }
                        operation(&store, owner, scope)
                    })
                } else {
                    Err("The active account changed before accessing custom history.".into())
                };
            }
        })?;
        result
    }

    /// Resolve the current approval for the picker or a new start.
    pub fn prepare<'a>(&self, request: LaunchRequest, profiles: &'a mut Profiles) -> Result<Start<'a>> {
        self.with_owner(|_, owner, scope| resolve(request, scope, owner, profiles, None))
    }

    /// Record a fresh start before the agent supplies a native ID.
    pub fn record_start(&self, start: &Start<'_>, project_id: &str, title: &str) -> Result<Run> {
        self.with_owner(|store, _, scope| {
            if scope != start.scope || start.native_id().is_some() {
                return Err("Prepare a fresh start for the active account.".into());
            }
            let id = store.insert_custom(start, project_id, title)?;
            Ok(Run { id, scope })
        })
    }

    pub fn bind_native(&self, run: &Run, native_id: &str) -> Result<()> {
        self.with_run(run, |store, scope| store.bind_custom_native(scope, run.id(), native_id))
    }

    pub fn append(&self, run: &Run, at: i64, event: &WbEvent, status: ThreadStatus) -> Result<i64> {
        self.with_run(run, |store, scope| {
            store.append_custom(scope, run.id(), at, event, status)
        })
    }

    fn with_run<T>(&self, run: &Run, operation: impl FnOnce(&Store, &HistoryScope) -> Result<T>) -> Result<T> {
        self.with_owner(|store, _, scope| {
            if scope != run.scope {
                return Err("The active account does not own this custom session.".into());
            }
            operation(store, &scope)
        })
    }

    pub fn threads(&self) -> Result<Vec<CustomThread>> {
        self.with_owner(|store, _, scope| store.custom_threads(&scope))
    }

    pub fn events(&self, id: &str) -> Result<Vec<CustomEvent>> {
        self.with_owner(|store, _, scope| store.custom_events(&scope, id))
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.with_owner(|store, _, scope| store.delete_custom(&scope, id))
    }

    /// Prepare a resume after the protocol has negotiated load support.
    /// The returned start carries the native ID and approval, and no pending decisions.
    pub fn prepare_resume<'a>(&self, id: &str, profiles: &'a mut Profiles, supports_load: bool) -> Result<Start<'a>> {
        if !supports_load {
            return Err("This agent does not offer session resume.".into());
        }
        self.with_owner(|store, owner, scope| {
            let thread = store.custom_thread(&scope, id)?;
            if !thread.known_status {
                return Err("This custom session has an unknown status.".into());
            }
            if thread.status.busy() {
                return Err("Stop this custom session before resuming it.".into());
            }
            if store
                .custom_events(&scope, id)?
                .iter()
                .any(|event| event.body == CustomEventBody::Gap)
            {
                return Err("This session has a gap in its history. Start a new session.".into());
            }
            let profile = ProfileId::parse(&thread.profile).ok_or("Unknown custom session profile.")?;
            let revision = Uuid::parse_str(&thread.revision).map_err(|_| "Unknown profile approval revision.")?;
            let native_id = thread
                .native_id
                .ok_or("This session stopped before the agent supplied its session ID.")?;
            resolve(
                LaunchRequest::new(SessionIdentity::Acp(profile))?,
                scope,
                owner,
                profiles,
                Some((revision, native_id)),
            )
        })
    }
}
