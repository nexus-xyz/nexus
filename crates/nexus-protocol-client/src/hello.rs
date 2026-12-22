//! Reads the server's hello, and makes the timings it states safe to use.

use std::time::Duration;

use nexus_protocol::ServerFrame;
use nexus_protocol::hello::Limits;
use serde_json::{Map, Value};

/// No timing from a server counts for more: a wrong value must not keep an app offline, or on a dead connection, for
/// days.
pub(crate) const LONGEST: Duration = Duration::from_secs(600);

/// A timing from the server's limits, no shorter than `least`: a server that says 0 gets no storm.
pub(crate) fn timing(ms: u32, least: Duration) -> Duration {
    Duration::from_millis(ms.into()).clamp(least, LONGEST)
}

/// The frame that answers the app's hello. A limit that is missing or is not a number gets the spec's value: a server
/// that leaves one out must not keep its apps offline.
pub(crate) fn read_answer(text: &str) -> serde_json::Result<ServerFrame> {
    let mut frame: Value = serde_json::from_str(text)?;
    if let Some(Value::Object(hello)) = frame.get_mut("hello") {
        fill_limits(hello);
    }
    serde_json::from_value(frame)
}

fn fill_limits(hello: &mut Map<String, Value>) {
    let spec = Limits::default();
    let stated = hello.entry("limits").or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(stated) = stated else { return };
    for (name, value) in [
        ("frameBytes", spec.frame_bytes),
        ("pingIntervalMs", spec.ping_interval_ms),
        ("quietTimeoutMs", spec.quiet_timeout_ms),
        ("reconnectBaseMs", spec.reconnect_base_ms),
        ("reconnectMaxMs", spec.reconnect_max_ms),
    ] {
        let limit = stated.get(name).and_then(Value::as_u64);
        let limit = limit.map_or(value, |limit| u32::try_from(limit).unwrap_or(u32::MAX));
        stated.insert(name.to_owned(), limit.into());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn limits(limits: Value) -> Limits {
        let hello = json!({"hello": {
            "protocol": 2, "server": {"kind": "engine", "version": "1", "connection": "co_1"},
            "now": "2026-12-21T07:00:00Z", "limits": limits,
        }});
        match read_answer(&hello.to_string()) {
            Ok(ServerFrame::Hello { hello }) => hello.limits,
            other => panic!("expected a hello, got {other:?}"),
        }
    }

    #[test]
    fn a_limit_that_is_missing_or_wrong_gets_the_specs_value() {
        let spec = Limits::default();
        let filled = |limits: &Limits| {
            [
                limits.frame_bytes,
                limits.ping_interval_ms,
                limits.quiet_timeout_ms,
                limits.reconnect_base_ms,
                limits.reconnect_max_ms,
            ]
        };
        assert_eq!(filled(&limits(json!({}))), filled(&spec));
        let wrong =
            json!({"frameBytes": 5, "pingIntervalMs": -1, "reconnectBaseMs": "1", "reconnectMaxMs": 1u64 << 40});
        let read = limits(wrong);
        assert_eq!((read.frame_bytes, read.ping_interval_ms), (5, spec.ping_interval_ms));
        assert_eq!(
            (read.reconnect_base_ms, read.reconnect_max_ms),
            (spec.reconnect_base_ms, u32::MAX)
        );
    }
}
