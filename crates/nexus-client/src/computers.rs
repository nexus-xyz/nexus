//! Gateway's routes for the person's computers as session runners. Each path is named once here. The caller sends
//! the call with its own transport.

use serde::{Deserialize, Serialize};

/// `GET`: the person's computers, each with its signed presence.
pub const LIST: &str = "/v1/computers";

/// `GET` and `PUT` [`DefaultComputer`]: the computer that runs the local children a cloud session starts. One value
/// per person per organization. `PUT` with a computer that is not the person's answers 404 `computer_not_found`.
pub const DEFAULT: &str = "/v1/computers/default";

/// The person's default computer for local children. `None`: Gateway picks by its rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultComputer {
    pub computer_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::DefaultComputer;
    use serde_json::json;

    #[test]
    fn the_default_computer_reads_and_writes_gateways_shape() {
        let picked = DefaultComputer {
            computer_id: Some("0f0c1d1e-0000-4000-8000-000000000001".into()),
        };
        assert_eq!(
            serde_json::to_value(&picked).expect("body"),
            json!({"computerId": "0f0c1d1e-0000-4000-8000-000000000001"})
        );
        assert_eq!(
            serde_json::to_value(DefaultComputer::default()).expect("body"),
            json!({"computerId": null}),
            "a clear sends null"
        );
        let read: DefaultComputer = serde_json::from_value(json!({"computerId": null})).expect("answer");
        assert_eq!(read, DefaultComputer::default());
    }
}
