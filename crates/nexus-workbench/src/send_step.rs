//! What a message sent to a session waits on before the workbench logs it (`wb:send_step`). The person's message can
//! wait seconds before its `User` row: for a first start or a revert, a plan-usage read, a stopping agent or the
//! checkpoints of the session's subsessions. The app shows the latest step on the session's now line until the row
//! lands. A step is told only when the message really waits on it, so a quick send tells nothing. Never stored.

pub use nexus_session_types::send_step::{SendStep, Step};

use crate::{Emit, Workbench};

impl Workbench {
    /// Tells the windows that the message to `thread_id` waits on `step`.
    pub(crate) fn send_step(&self, thread_id: &str, step: Step) {
        self.inner.host.emit(Emit::SendStep(SendStep {
            thread_id: thread_id.to_string(),
            step,
        }));
    }
}
