use serde::{Deserialize, Serialize};

/// The reason a plan read returned no usage limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoReading {
    /// The probe found no plan login and could not identify another sign-in method.
    SignedOut,
    /// The agent uses an API key and has no plan limits.
    ApiKey,
    /// The installed build or platform does not support the usage read.
    Unsupported,
    /// The probe failed to read the plan or its limits.
    Failed,
}
