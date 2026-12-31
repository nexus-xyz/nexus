//! The project's repositories that the setup could not get ([`LeftOut`]), as the machine's first session tells them, to
//! its agent and to the person. The machine is `ready` without them.

use super::changes::plain_line;
use super::{LeftOut, Setup};
use crate::event::WbEvent;

/// The repositories that are not on the machine: at least one.
pub(crate) struct Missing(Vec<LeftOut>);

impl Setup {
    /// The repositories left out, until a session told them.
    pub(crate) fn untold_missing(&self) -> Option<Missing> {
        let inner = self.inner();
        (!inner.left_out_told && !inner.left_out.is_empty()).then(|| Missing(inner.left_out.clone()))
    }

    /// A session told them.
    pub(crate) fn missing_told(&self) {
        let mut inner = self.inner();
        inner.left_out_told = true;
        super::save_ended(&inner);
    }
}

impl Missing {
    /// One line for each. Git and GitHub wrote part of the reason, so it is made plain.
    fn lines(&self) -> String {
        let line = |out: &LeftOut| format!("- {}: {}", plain_line(&out.repo), plain_line(out.reason.trim()));
        self.0.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// For the agent, with its first message.
    pub(crate) fn for_agent(&self) -> String {
        format!(
            "The setup could not get these repositories of the project, so they are not on this machine:\n{}\nIf the \
             task needs one of them, tell the person that it is missing.",
            self.lines()
        )
    }

    /// For the person, in the session.
    pub(crate) fn for_person(&self) -> WbEvent {
        WbEvent::notice(format!(
            "The setup could not get these repositories, so this session started without them:\n{}",
            self.lines()
        ))
    }
}
