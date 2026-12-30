//! `session.mark_read`: refused as `unsupported`. The engine stores no read or unread state for a session: each
//! Nexus app keeps its own marks (Desktop in its seen file, beside the store), and the sidebar works them out from
//! that and the session's last change. The action is in the catalog so Gateway's relay and agents get a clear answer.

use serde_json::{Map, Value};

use super::ids;
use crate::Workbench;
use crate::app_actions::{Outcome, Targets};
use crate::linked::{OrchCode, OrchError};

const UNSUPPORTED: &str =
    "Unread marks live in each Nexus app, not in the session store, so they can't be changed from here.";

pub(in crate::app_actions) fn session_mark_read(
    _: &Workbench,
    _: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    // A wrong call is still said as one first.
    ids(args, "session_ids")?;
    Err(OrchError::new(OrchCode::Unsupported, UNSUPPORTED))
}
