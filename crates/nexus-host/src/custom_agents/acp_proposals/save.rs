use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use nexus_task::SpawnBoxed;
use nexus_workbench::acp_profile::{Declaration, ProfileConflict, ProfileId, Profiles, ToolGroup, setup::SaveReview};

use super::{Access, AcpProposalReview, AcpProposalSurface, Adapter, Authority, STALE, UNAVAILABLE, Uuid};
use super::{Outcome, SaveError, message, owner_epoch};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcpProposalSaveError {
    Retryable,
    PreviewChanged,
    Stale,
    Conflict(ProfileConflict),
}

impl From<SaveError> for AcpProposalSaveError {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Stale => Self::Stale,
            SaveError::PreviewChanged => Self::PreviewChanged,
            SaveError::Retryable(_) => Self::Retryable,
            SaveError::Conflict(conflict) => Self::Conflict(conflict),
        }
    }
}

/// The verified declaration for the final approval screen. It carries only environment names.
pub struct AcpProposalSavePreview {
    name: String,
    submitted_json: String,
    declaration: Declaration,
    environment_names: Vec<String>,
    requested_groups: Vec<ToolGroup>,
    icon: nexus_workbench::acp_profile::IconPreview,
}

impl AcpProposalSavePreview {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn submitted_json(&self) -> &str {
        &self.submitted_json
    }

    pub fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    pub fn environment_names(&self) -> &[String] {
        &self.environment_names
    }

    pub fn icon(&self) -> &nexus_workbench::acp_profile::IconPreview {
        &self.icon
    }

    pub fn requested_groups(&self) -> &[ToolGroup] {
        &self.requested_groups
    }
}

pub(super) struct Prepared {
    pub(super) profiles: Mutex<Option<Profiles>>,
    pub(super) review: SaveReview,
}

/// Keep a clone while the save runs so the person can retry a failed disk write.
#[derive(Clone)]
pub struct AcpProposalSave {
    authority: Authority,
    surface: Uuid,
    prepared: Arc<Prepared>,
    preview: Arc<AcpProposalSavePreview>,
}

impl AcpProposalSave {
    pub fn preview(&self) -> &AcpProposalSavePreview {
        &self.preview
    }
}

impl<A: Access> AcpProposalSurface<A> {
    pub async fn prepare_save(
        &self,
        review: &AcpProposalReview,
        values: BTreeMap<String, String>,
    ) -> Result<AcpProposalSave, String> {
        let review = review.clone();
        let wb = self.workbench.clone();
        self.work(move |adapter, surface| {
            adapter.checked_review(surface, &review)?;
            let AcpProposalReview {authority,review,..} = review;
            if !values.is_empty() || !review.preview().environment_names().is_empty() {
                return Err("Desktop cannot save this profile until local configuration for its environment values is available.");
            }
            let organization = adapter.organization(&authority)?;
            let path = adapter.setup.registry.profile_database()?;
            // Scope recovery uses Workbench's store. Complete it before taking the review queue.
            wb.restore_local_acp_scope(&path, &authority.scope, authority.local_scope, &organization)
                .map_err(|_| "Could not verify the local ACP profile scope.")?;
            let profiles = Profiles::open(&path, &authority.scope, authority.local_scope, |_, _| BTreeMap::new())?;
            let name = review.preview().name().to_owned();
            let submitted_json = review.preview().submitted_json().to_owned();
            let environment_names = review.preview().environment_names().to_vec();
            let requested_groups = review.preview().requested_groups().to_vec();
            let review = adapter.proposals.prepare_save(owner_epoch(&authority), &review, values, &profiles).map_err(message)?;
            adapter.check_save(surface, &authority, &review)?;
            let checked = review.review().declaration();
            let preview = Arc::new(AcpProposalSavePreview {
                name,
                submitted_json,
                declaration: Declaration {
                    command: checked.command.clone(),
                    resolved: checked.resolved.clone(),
                    args: checked.args.clone(),
                    environment: BTreeMap::new(),
                    tools_enabled: checked.tools_enabled,
                    tools: checked.tools.clone(),
                },
                environment_names,
                requested_groups,
                icon: review.review().icon().clone(),
            });
            Ok(AcpProposalSave {
                authority,
                surface,
                prepared: Arc::new(Prepared { profiles: Mutex::new(Some(profiles)), review }),
                preview,
            })
        })
        .await
    }

    pub async fn decline_prepared(&self, save: AcpProposalSave) -> Result<(), String> {
        self.work(move |adapter, surface| {
            if surface != save.surface {
                return Err(STALE);
            }
            let review = &save.prepared.review;
            adapter.decline(&save.authority, surface, review.ticket(), || {
                adapter.proposals.decline_prepared(owner_epoch(&save.authority), review)
            })
        })
        .await
    }

    pub async fn approve(&self, save: AcpProposalSave) -> Result<ProfileId, AcpProposalSaveError> {
        let adapter = self.adapter.clone();
        let surface = self.id;
        self.runtime
            .spawn_blocking_boxed(move || adapter.approve(surface, save))
            .await
            .map_err(|_| AcpProposalSaveError::Stale)?
    }
}

impl<A: Access> Adapter<A> {
    fn organization(&self, expected: &Authority) -> Result<String, &'static str> {
        let control = self.control.lock().map_err(|_| UNAVAILABLE)?;
        if control
            .current()
            .is_none_or(|(authority, _)| !authority.same_epoch(expected))
        {
            return Err(STALE);
        }
        Ok(control.account.as_ref().ok_or(STALE)?.organization.clone())
    }

    fn check_save(&self, surface: Uuid, authority: &Authority, review: &SaveReview) -> Result<(), &'static str> {
        if !self.surface_authority(surface)?.same_epoch(authority) || self.live_pending(authority)?.0 != review.ticket()
        {
            return Err(STALE);
        }
        Ok(())
    }

    fn approve(&self, surface: Uuid, save: AcpProposalSave) -> Result<ProfileId, AcpProposalSaveError> {
        if surface != save.surface {
            return Err(AcpProposalSaveError::Stale);
        }
        self.check_save(surface, &save.authority, &save.prepared.review)
            .map_err(|_| AcpProposalSaveError::Stale)?;
        self.setup
            .registry
            .existing_profile_database()
            .map_err(|_| AcpProposalSaveError::Retryable)?;
        self.commit(surface, &save.authority, &save.prepared)
    }

    pub(super) fn commit(
        &self,
        surface: Uuid,
        authority: &Authority,
        prepared: &Prepared,
    ) -> Result<ProfileId, AcpProposalSaveError> {
        // The registry instance belongs to this review. Borrow it across I/O without holding its mutex.
        let mut profiles = prepared
            .profiles
            .lock()
            .map_err(|_| AcpProposalSaveError::Stale)?
            .take()
            .ok_or(AcpProposalSaveError::Retryable)?;
        let mut accepted = None;
        let result = self.proposals.commit(
            owner_epoch(authority),
            &prepared.review,
            &mut profiles,
            |run, accept| {
                self.accept(authority, surface, run, || {
                    accept();
                    accepted = Some(run.clone());
                    Ok(())
                })
            },
        );
        // Acceptance binds the write to the original run. A replacement surface cannot undo it.
        let error = match result {
            Ok((id, run)) => {
                run.record(Outcome::Applied);
                return Ok(id);
            }
            Err(SaveError::Conflict(conflict)) => {
                if let Some(run) = accepted {
                    run.record(Outcome::ProfileConflict(conflict.clone()));
                }
                return Err(AcpProposalSaveError::Conflict(conflict));
            }
            Err(error) => error,
        };
        *prepared.profiles.lock().map_err(|_| AcpProposalSaveError::Stale)? = Some(profiles);
        let active = {
            let control = self.control.lock().map_err(|_| AcpProposalSaveError::Stale)?;
            let (current, active) = control.current().ok_or(AcpProposalSaveError::Stale)?;
            if !current.same_epoch(authority) {
                return Err(AcpProposalSaveError::Stale);
            }
            (active.id, active.signal.clone())
        };
        if active.0 != surface {
            if self.proposals.pending(owner_epoch(authority)).is_some() {
                super::notify_pending(Outcome::Pending, &active.1);
            }
            return Err(AcpProposalSaveError::Stale);
        }
        Err(error.into())
    }
}
