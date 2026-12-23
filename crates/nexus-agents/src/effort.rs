//! A model's reasoning effort, as sessions and the models catalog name it.

use serde::{Deserialize, Serialize};

/// The agent's reasoning effort. None on a session is the model's own default.
/// Ordered as declared, lowest first: a linked session runs at the lower of its own and its parent's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[serde(rename = "none")]
    Disabled,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Ultra,
    /// Codex's long-running mode. Only models that advertise it can use it.
    Persistent,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Disabled => "none",
            Effort::Minimal => "minimal",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
            Effort::Ultra => "ultra",
            Effort::Persistent => "persistent",
        }
    }

    pub fn parse(value: &str) -> Option<Effort> {
        match value {
            "none" => Some(Effort::Disabled),
            "minimal" => Some(Effort::Minimal),
            "low" => Some(Effort::Low),
            "medium" => Some(Effort::Medium),
            "high" => Some(Effort::High),
            "xhigh" => Some(Effort::Xhigh),
            "max" => Some(Effort::Max),
            "ultra" => Some(Effort::Ultra),
            "persistent" => Some(Effort::Persistent),
            _ => None,
        }
    }
}
