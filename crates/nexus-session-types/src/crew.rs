//! The plain data of a session's agent tree (`nexus_workbench::crew_fold`, which folds it from the session's log).

/// How an agent stands. `Needs`: it holds at least one open approval; it wins over every other live state. `Waiting`:
/// the lead between turns while its agents work. `Done`, `Failed`, `Stopped`: it ended. `Idle`: a linked session is
/// between turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentStatus {
    Running,
    Needs,
    Waiting,
    Idle,
    Done,
    Failed,
    Stopped,
}

impl AgentStatus {
    /// Running, needs or waiting.
    pub fn is_live(self) -> bool {
        matches!(self, AgentStatus::Running | AgentStatus::Needs | AgentStatus::Waiting)
    }
}
