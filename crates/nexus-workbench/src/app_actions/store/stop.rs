//! `session.stop`: the person's Stop on each target that runs a turn ([`Workbench::stop`]). The session stays, and
//! the next message starts it again. A stop has no undo: nothing puts a turn back.

use serde_json::{Map, Value, json};

use super::sessions;
use crate::Workbench;
use crate::app_actions::{Outcome, Targets};
use crate::event::ThreadStatus;
use crate::linked::{OrchCode, OrchError};

/// Whether a session with `status` has a turn to stop.
fn runs(status: ThreadStatus) -> bool {
    matches!(
        status,
        ThreadStatus::Starting | ThreadStatus::Running | ThreadStatus::Approval
    )
}

pub(in crate::app_actions) fn session_stop(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    let records = sessions(targets, args)?;
    let mut stopped = Vec::new();
    let mut idle = Vec::new();
    for record in &records {
        let id = &record.summary.id;
        if !runs(record.summary.status) {
            idle.push(id.clone());
            continue;
        }
        if let Err(error) = workbench.stop(id) {
            return Err(OrchError::new(
                OrchCode::Failed,
                format!("{} of the sessions stopped, then: {error}", stopped.len()),
            ));
        }
        stopped.push(id.clone());
    }
    Ok(Outcome {
        result: json!({"stopped": stopped, "not_running": idle}),
        undo: Vec::new(),
    })
}
