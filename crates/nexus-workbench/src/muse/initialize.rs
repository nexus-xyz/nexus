use std::sync::LazyLock;

use nexus_agents::{Agent, Muse};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::Connection;

const SCHEMA_VERSION: u64 = 1;
const COMPATIBILITY_EPOCH: u64 = 2;

pub async fn initialize<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut Connection<R, W>,
    requested_capabilities: &[&str],
) -> Result<(), String> {
    let info = connection
        .call("initialize", Some(params(requested_capabilities)))
        .await?;
    check(&info)?;
    connection
        .notify("initialized", None)
        .await
        .map_err(|error| error.to_string())
}

pub(super) fn params(requested_capabilities: &[&str]) -> Value {
    json!({
        "clientInfo": {"name": "nexus", "version": env!("CARGO_PKG_VERSION")},
        "capabilities": {"experimentalApi": true, "requestedCapabilities": requested_capabilities},
    })
}

pub(super) fn check(info: &Value) -> Result<&str, String> {
    let version = check_version(&info["serverInfo"]["version"])?;
    let schema = &info["schema"];
    check_schema("schema version", SCHEMA_VERSION, schema.get("version"))?;
    if let Some(epoch) = schema.get("compatibilityEpoch").filter(|epoch| !epoch.is_null()) {
        check_schema("compatibility epoch", COMPATIBILITY_EPOCH, Some(epoch))?;
    }
    Ok(version)
}

fn check_schema(field: &str, expected: u64, value: Option<&Value>) -> Result<(), String> {
    if value.and_then(Value::as_u64) == Some(expected) {
        return Ok(());
    }
    let received = match value {
        Some(Value::Number(value)) => value.to_string(),
        Some(_) => "invalid".into(),
        None => "missing".into(),
    };
    Err(format!(
        "Muse Code MSP {field} must be {expected}. Muse Code sent {received}. Update Nexus."
    ))
}

fn check_version(value: &Value) -> Result<&str, String> {
    static VERSION: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*)?(?:\+[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*)?$",
        )
        .expect("Muse version pattern")
    });
    let unreadable = "Nexus could not read serverInfo.version in the Muse Code initialize response.";
    let version = value
        .as_str()
        .map(str::trim)
        .filter(|version| VERSION.is_match(version))
        .ok_or(unreadable)?;
    let core = version.split(['-', '+']).next().unwrap_or_default();
    if core.split('.').any(|part| part.parse::<u64>().is_err()) {
        return Err(unreadable.into());
    }
    // Muse labels release builds like 1.5.1-R11278.1. The R suffix is a build number.
    let release = version
        .split('+')
        .next()
        .unwrap_or_default()
        .split_once("-R")
        .filter(|(_, build)| {
            build
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
        .map_or(version, |(release, _)| release);
    let (major, minor, patch) = Muse::MIN_VERSION;
    if nexus_local_agents::older_than(release, Muse::MIN_VERSION) {
        return Err(format!(
            "Muse Code {major}.{minor}.{patch} or later is required. Muse Code reported {version}. Run the Muse Code installer again with `{}`.",
            Agent::Muse.copy_install_command()
        ));
    }
    Ok(version)
}
