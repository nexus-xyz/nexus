//! The newest version of a coding agent, as its maker lists it: the address that the agent's own installer reads. The
//! request names no person and no computer. What it found stays in a file, so an app that starts again asks nobody.

use std::path::Path;
use std::time::Duration;

use nexus_client::agent_entries::Agent;
use nexus_client::local_agents::{older_than, version_triple};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const HOUR: i64 = 60 * 60 * 1000;
/// How long an answer serves.
const FRESH: i64 = 6 * HOUR;
/// How long one serves when the person asks.
const FRESH_ENOUGH: i64 = HOUR / 6;
/// How long the maker's server rests after it did not answer.
const RESTS: i64 = HOUR;
const TIMEOUT: Duration = Duration::from_secs(10);
const LONGEST: usize = 512 * 1024;

/// Where `agent`'s installer finds the newest version. None: this computer updates it no other way than by hand.
fn source(agent: Agent) -> Option<String> {
    let url = match agent {
        Agent::Claude => "https://downloads.claude.ai/claude-code-releases/latest",
        Agent::Codex => "https://releases.openai.com/codex/channels/latest",
        Agent::Opencode => "https://opencode.ai/update/api/latest/cli/npm",
        Agent::Antigravity => return antigravity(std::env::consts::OS, std::env::consts::ARCH),
        #[cfg(feature = "grok")]
        Agent::Grok => "https://x.ai/cli/stable",
        _ => return None,
    };
    Some(url.to_owned())
}

/// Its versions differ from one system to another.
fn antigravity(os: &str, arch: &str) -> Option<String> {
    let os = match os {
        "macos" => "darwin",
        "linux" | "windows" => os,
        _ => return None,
    };
    let arch = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(format!(
        "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{os}_{arch}.json"
    ))
}

/// The version in the answer of [`source`]: a plain line, or a field of an object.
fn version_in(body: &str) -> Option<String> {
    let version = match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(release)) => {
            let version = release.get("version").or_else(|| release.get("tag_name"))?.as_str()?;
            version.trim_start_matches("rust-v").to_owned()
        }
        _ => body.trim().to_owned(),
    };
    let plain = version.chars().all(|c| c.is_ascii_digit() || c == '.');
    (plain && version.len() < 40 && version_triple(&version).is_some()).then_some(version)
}

/// Whether `latest` is an update of `current`.
pub(crate) fn updates(agent: Agent, current: &str, latest: &str) -> bool {
    let (Some(now), Some(then)) = (version_triple(current), version_triple(latest)) else {
        return false;
    };
    // OpenCode's versions 1 and 2 are two packages, and its updater stays on its own.
    older_than(current, then) && (agent != Agent::Opencode || now.0 == then.0)
}

/// What the last look found.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    version: Option<String>,
    at: i64,
    #[serde(default)]
    failed: bool,
}

/// The newest version of `agent`. `folder` keeps the answer. `asked`: the person wants it now. None: nobody said.
pub(crate) async fn latest(folder: &Path, agent: Agent, asked: bool) -> Option<String> {
    let url = source(agent)?;
    let file = folder.join(format!("{agent}.json"));
    let now = chrono::Utc::now().timestamp_millis();
    look(&file, now, asked, fetch(&url)).await
}

async fn look(file: &Path, now: i64, asked: bool, fetch: impl Future<Output = Option<String>>) -> Option<String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let kept: Kept = serde_json::from_str(&text).unwrap_or_default();
    let serves = match (asked, kept.failed) {
        (true, _) => FRESH_ENOUGH,
        (false, true) => RESTS,
        (false, false) => FRESH,
    };
    if (0..serves).contains(&(now - kept.at)) {
        return kept.version;
    }
    let found = fetch.await.and_then(|body| version_in(&body));
    let kept = Kept {
        failed: found.is_none(),
        version: found.or(kept.version),
        at: now,
    };
    // Not kept, it is asked again the next time.
    let _ = save(file, &kept);
    kept.version
}

fn save(file: &Path, kept: &Kept) -> std::io::Result<()> {
    let folder = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let staged = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer(&staged, kept)?;
    staged.persist(file)?;
    Ok(())
}

async fn fetch(url: &str) -> Option<String> {
    nexus_client::install_tls();
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(3))
        .timeout(TIMEOUT)
        .build()
        .ok()?;
    let mut answer = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > LONGEST {
            return None;
        }
    }
    String::from_utf8(body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_makers_answer_has_its_version() {
        for (body, version) in [
            ("2.1.358\n", Some("2.1.358")),
            (r#"{"assets": [], "tag_name": "rust-v0.180.0"}"#, Some("0.180.0")),
            (r#"{"version": "1.6.4", "url": "https://x.invalid"}"#, Some("1.6.4")),
            ("<!doctype html>", None),
            ("", None),
            ("2.0.0-beta.1", None),
        ] {
            assert_eq!(version_in(body).as_deref(), version, "{body}");
        }
    }

    #[test]
    fn only_a_newer_version_of_the_same_package_is_an_update() {
        assert!(updates(Agent::Codex, "0.169.0", "0.170.0"));
        assert!(!updates(Agent::Codex, "0.170.0", "0.170.0"));
        assert!(!updates(Agent::Codex, "0.171.0", "0.170.0"));
        assert!(updates(Agent::Codex, "0.170.0-alpha.2", "0.170.0"));
        assert!(!updates(Agent::Codex, "of my own", "0.170.0"));
        assert!(!updates(Agent::Opencode, "1.19.3", "2.6.7"));
        assert!(updates(Agent::Opencode, "2.5.1", "2.6.7"));
    }

    #[test]
    fn an_address_names_nothing_but_the_system() {
        for agent in Agent::ALL {
            if let Some(url) = source(agent) {
                assert!(url.starts_with("https://") && !url.contains(['?', '#', '@']), "{url}");
            }
        }
        assert!(antigravity("macos", "aarch64").is_some_and(|url| url.ends_with("/darwin_arm64.json")));
        assert_eq!(antigravity("freebsd", "x86_64"), None);
    }

    #[tokio::test]
    async fn an_answer_serves_for_hours_and_a_failure_says_nothing() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("releases").join("codex.json");
        let nobody = || async { panic!("nobody is asked") };
        let start = 100 * HOUR;
        let first = look(&file, start, false, async { Some("1.0.0".into()) }).await;
        assert_eq!(first.as_deref(), Some("1.0.0"));
        let again = look(&file, start + FRESH - 1, false, nobody()).await;
        assert_eq!(again.as_deref(), Some("1.0.0"));
        // The person asks, and the maker does not answer: the last version stays, and the next look waits.
        let failed = look(&file, start + FRESH_ENOUGH, true, async { None }).await;
        assert_eq!(failed.as_deref(), Some("1.0.0"));
        look(&file, start + FRESH_ENOUGH + RESTS - 1, false, nobody()).await;
        let next = look(&file, start + FRESH_ENOUGH + RESTS, false, async {
            Some("1.1.0".into())
        })
        .await;
        assert_eq!(next.as_deref(), Some("1.1.0"));
    }
}
