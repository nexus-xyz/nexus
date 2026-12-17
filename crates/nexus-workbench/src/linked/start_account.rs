use crate::Workbench;
use crate::accounts;
use crate::event::{SessionAgent, Via};
use crate::harness::harness;
use crate::store::ThreadRecord;

use super::{OrchCode, OrchError, refuse};

pub(crate) fn check_support(agent: SessionAgent) -> Result<(), OrchError> {
    if harness(agent).accounts().is_none() {
        return refuse(
            OrchCode::AccountSelectionUnsupported,
            format!("{} does not support account selection.", harness(agent).label()),
        );
    }
    Ok(())
}

pub(crate) fn route_refusal(route: &str) -> OrchError {
    OrchError::new(
        OrchCode::AccountRouteUnsupported,
        format!("{route} does not support account selection."),
    )
}

/// Claude can rotate when the agent starts, after the initial reply.
pub(super) fn reported(record: &ThreadRecord, pinned: bool) -> Option<String> {
    let folders = Workbench::plan_accounts(&record.summary)?;
    (pinned || record.native_started || !folders.moves_running_session)
        .then(|| accounts::public_id(record.summary.account.as_deref()))
}

impl Workbench {
    pub(crate) fn select_start_account(
        &self,
        agent: SessionAgent,
        via: Via,
        selector: &str,
    ) -> Result<Option<String>, OrchError> {
        check_support(agent)?;
        if via != Via::Subscription {
            return Err(route_refusal("The Nexus Gateway route"));
        }
        let unavailable = || {
            OrchError::new(
                OrchCode::AccountUnavailable,
                format!(
                    "That {} account is unavailable on this computer.",
                    harness(agent).label()
                ),
            )
        };
        let account = if selector == accounts::OWN {
            None
        } else if accounts::valid_id(selector) && self.account_dir(agent, selector).is_ok() {
            Some(selector.to_owned())
        } else {
            return Err(unavailable());
        };
        if self.account_known_signed_out(agent, &account) {
            return Err(unavailable());
        }
        Ok(account)
    }

    pub(crate) fn retry_start_account(
        &self,
        existing: &ThreadRecord,
        agent: SessionAgent,
        selector: Option<&str>,
    ) -> Result<Option<String>, OrchError> {
        let pinned = self.reader().account_is_pinned(&existing.summary.id)?;
        if let Some(selector) = selector {
            let account = self.select_start_account(agent, existing.summary.via, selector)?;
            if !pinned || existing.summary.agent != agent || existing.summary.account != account {
                return refuse(
                    OrchCode::BadInput,
                    "That key already names a session with a different account selection.",
                );
            }
        }
        Ok(reported(existing, pinned))
    }
}
