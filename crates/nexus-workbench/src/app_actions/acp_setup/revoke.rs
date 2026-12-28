use serde::Deserialize;
use serde_json::{Value, json};

use super::{Authority, Owner, Review, eligible_caller};
use crate::Workbench;
use crate::acp_profile::{LocalScope, ProfileId, Profiles};
use crate::linked::{OrchCode, OrchError};

pub const REVOKE_PROFILE: &str = "acp.profiles.revoke";
const UNKNOWN: &str = "No custom ACP profile has that id.";
/// The profile is there, and the person approves it no more.
pub const NOT_APPROVED: &str = "This custom ACP profile has no approval to revoke.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args<'a> {
    profile_id: &'a str,
}

/// The saved profile shown on the standard confirmation card.
#[derive(PartialEq, Eq)]
pub struct RevokeTarget {
    id: ProfileId,
    name: String,
    command: String,
}

impl RevokeTarget {
    pub fn id(&self) -> ProfileId {
        self.id
    }

    pub fn lookup(profiles: &Profiles, owner: LocalScope, id: ProfileId) -> Result<Option<Self>, &'static str> {
        if let Some((_, profile)) = profiles.approved_profiles(owner).find(|(approved, _)| *approved == id) {
            return Ok(Some(Self {
                id,
                name: profile.name().into(),
                command: profile.command_text().into(),
            }));
        }
        if profiles.get(id, owner).is_some() {
            return Err(NOT_APPROVED);
        }
        Ok(None)
    }

    pub fn revoke(&self, profiles: &mut Profiles, owner: LocalScope) -> Result<(), &'static str> {
        if Self::lookup(profiles, owner, self.id)?.ok_or(UNKNOWN)? != *self {
            return Err("The custom ACP profile changed. Ask the person to confirm again.");
        }
        profiles.revoke(self.id, owner)
    }
}

pub(crate) struct Revocation {
    authority: Authority,
    choice_identity: Option<String>,
    target: RevokeTarget,
}

impl Revocation {
    pub(crate) fn scope(&self) -> &str {
        &self.authority.scope
    }

    pub(crate) fn args() -> Value {
        json!({
            "type": "object", "required": ["profile_id"], "additionalProperties": false,
            "properties": {"profile_id": {"type": "string", "description": "The ID from acp.profiles.list."}}
        })
    }

    pub(crate) fn card(&self) -> (String, String) {
        (
            format!("Revoke “{}”?", self.target.name),
            format!(
                "{}\nRevocation blocks launches and stops running sessions of this agent. Past sessions stay readable.",
                self.target.command
            ),
        )
    }

    pub(crate) fn apply(self, wb: &Workbench, caller: &str) -> Result<super::super::Outcome, OrchError> {
        let unavailable = || OrchError::new(OrchCode::BadInput, "Custom ACP setup is unavailable in this session.");
        if !eligible_caller(wb, caller, &self.authority, self.choice_identity.as_deref()) {
            return Err(unavailable());
        }
        let review = wb.inner.host.acp_setup().map_err(|_| unavailable())?;
        review
            .revoke_profile(wb, &self.authority, &self.target)
            .map_err(OrchError::from)?;
        Ok(super::super::Outcome {
            result: json!({"profile_id": self.target.id.to_string(), "name": self.target.name}),
            undo: Vec::new(),
        })
    }
}

pub(super) fn ask(wb: &Workbench, owner: Owner, review: &dyn Review, args: Option<&Value>) -> Result<Value, OrchError> {
    let Args { profile_id } = Args::deserialize(args.unwrap_or(&Value::Null))
        .map_err(|_| OrchError::new(OrchCode::BadInput, "Supply profile_id from acp.profiles.list."))?;
    let id = ProfileId::parse(profile_id).ok_or_else(|| OrchError::new(OrchCode::BadInput, UNKNOWN))?;
    let target = review
        .revoke_target(&owner.authority, id)
        .map_err(OrchError::from)?
        .ok_or_else(|| OrchError::new(OrchCode::BadInput, UNKNOWN))?;
    let revocation = Revocation {
        authority: owner.authority,
        choice_identity: owner.choice_identity,
        target,
    };
    wb.ask_acp_profile_revoke(&owner.session, revocation)
}
