//! Read weekly plan usage from Grok's own interactive log.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use nexus_client::local_agents::{self, Login};
use serde::Deserialize;

use super::{Limit, PlanUsage};
use crate::event::SessionAgent;

const TAIL_BYTES: u64 = 1024 * 1024;
const BILLING_MESSAGE: &str = "billing: fetched credits config";

#[derive(Deserialize)]
struct Line<'a> {
    msg: &'a str,
    ts: &'a str,
    ctx: Billing,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Billing {
    config: Config,
    subscription_tier: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    #[serde(default)]
    credit_usage_percent: f64,
    current_period: Option<Period>,
}

#[derive(Deserialize)]
struct Period {
    #[serde(rename = "type")]
    kind: String,
    end: String,
}

/// Search the last MiB of Grok's own log, using the existing local sign-in check.
/// Keep the reset time so callers can tell an expired reading from a missing reading.
pub(crate) async fn read(env: HashMap<String, String>) -> PlanUsage {
    tokio::task::spawn_blocking(move || {
        let Some(profile) = local_agents::grok::profile_dir(&|key| env.get(key).cloned()) else {
            return usage(None, None);
        };
        read_profile(&profile, local_agents::agents::grok_login(&profile))
    })
    .await
    .unwrap_or_else(|_| usage(None, None))
}

fn read_profile(profile: &Path, login: Option<Login>) -> PlanUsage {
    if login == Some(Login::SignedOut) {
        return PlanUsage::signed_out(SessionAgent::Grok, None);
    }
    let tail = read_tail(&profile.join("logs/unified.jsonl"));
    usage(login, tail.as_deref())
}

fn read_tail(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    let start = metadata.len().saturating_sub(TAIL_BYTES);
    let mut at_line_start = true;
    if start > 0 {
        file.seek(SeekFrom::Start(start - 1)).ok()?;
        let mut preceding = [0];
        file.read_exact(&mut preceding).ok()?;
        at_line_start = preceding[0] == b'\n';
    }
    let mut tail = Vec::new();
    file.take(metadata.len() - start).read_to_end(&mut tail).ok()?;
    if !at_line_start {
        let start = tail.iter().position(|byte| *byte == b'\n')? + 1;
        tail.drain(..start);
    }
    Some(tail)
}

fn usage(login: Option<Login>, tail: Option<&[u8]>) -> PlanUsage {
    let mut plan = PlanUsage::signed_out(SessionAgent::Grok, None);
    plan.signed_in = login != Some(Login::SignedOut);
    if plan.signed_in
        && let Some((tier, at, limit)) = tail.and_then(|tail| tail.rsplit(|byte| *byte == b'\n').find_map(read_line))
    {
        plan.plan = tier;
        plan.fetched_at = Some(at);
        plan.limits.extend(limit);
    }
    plan
}

fn read_line(bytes: &[u8]) -> Option<(Option<String>, i64, Option<Limit>)> {
    let line: Line<'_> = serde_json::from_slice(bytes).ok()?;
    if line.msg != BILLING_MESSAGE {
        return None;
    }
    let at = chrono::DateTime::parse_from_rfc3339(line.ts).ok()?.timestamp_millis();
    let config = line.ctx.config;
    let limit = match config.current_period {
        Some(period) if period.kind == "USAGE_PERIOD_TYPE_WEEKLY" => Some(Limit {
            models: Vec::new(),
            label: "Weekly".into(),
            used_percent: config.credit_usage_percent.clamp(0., 100.),
            resets_at: Some(
                chrono::DateTime::parse_from_rfc3339(&period.end)
                    .ok()?
                    .timestamp_millis(),
            ),
        }),
        _ => None,
    };
    Some((line.ctx.subscription_tier.filter(|tier| !tier.is_empty()), at, limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(std::path::PathBuf);

    impl Fixture {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("nexus-grok-usage-{}", uuid::Uuid::new_v4())))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const AT: i64 = 1_796_139_801_818;
    const RESET: i64 = 1_796_328_330_101;
    const WEEK: &str = r#""currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":"2026-12-03T20:05:30.101+00:00"}"#;

    fn billing(config: &str) -> String {
        format!(
            r#"{{"ts":"2026-12-01T15:43:21.818Z","msg":"{BILLING_MESSAGE}","ctx":{{"config":{{{config}}},"subscriptionTier":"Free","account":"ignored"}}}}"#
        )
    }

    fn write_log(profile: &Path, contents: impl AsRef<[u8]>) {
        let logs = profile.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("unified.jsonl"), contents).unwrap();
    }

    #[test]
    fn newest_valid_billing_line_wins() {
        let first = billing(&format!(r#"{WEEK},"creditUsagePercent":2"#));
        let latest = billing(&format!(r#"{WEEK},"creditUsagePercent":6.0"#));
        let malformed = billing(&format!(r#"{WEEK},"creditUsagePercent":"bad""#));
        let bad_date = latest.replace("2026-12-01", "2026-99-01");
        let unrelated = latest.replace(BILLING_MESSAGE, "other message");
        let log = format!("{first}\n{latest}\n{malformed}\n{bad_date}\n{unrelated}\n{{");
        let plan = usage(None, Some(log.as_bytes()));
        assert!(plan.signed_in);
        assert_eq!(plan.agent, SessionAgent::Grok);
        assert_eq!(plan.email, None);
        assert_eq!(plan.account, None);
        assert_eq!(plan.plan.as_deref(), Some("Free"));
        assert_eq!(plan.fetched_at, Some(AT));
        assert_eq!(
            plan.limits,
            [Limit {
                models: Vec::new(),
                label: "Weekly".into(),
                used_percent: 6.,
                resets_at: Some(RESET),
            }]
        );
    }

    #[test]
    fn omitted_percent_is_zero_and_only_a_known_period_has_a_limit() {
        let zero = billing(WEEK);
        assert_eq!(usage(None, Some(zero.as_bytes())).limits[0].used_percent, 0.);
        for newest in [billing(""), billing(&WEEK.replace("WEEKLY", "UNKNOWN"))] {
            let log = format!("{zero}\n{newest}");
            let plan = usage(None, Some(log.as_bytes()));
            assert!(plan.signed_in);
            assert_eq!(plan.fetched_at, Some(AT));
            assert!(plan.limits.is_empty());
        }
    }

    #[test]
    fn the_tail_excludes_old_entries_and_mid_line_fragments() {
        let profile = Fixture::new();
        let entry = billing(WEEK);
        let mut log = format!("{entry}\n").into_bytes();
        log.resize(log.len() + TAIL_BYTES as usize, b'x');
        write_log(profile.path(), &log);
        assert!(read_profile(profile.path(), None).limits.is_empty());

        // A matching JSON object inside an oversized line is not a log record.
        let mut fragment = format!("skip{entry}\n").into_bytes();
        fragment.resize(4 + TAIL_BYTES as usize, b'x');
        write_log(profile.path(), &fragment);
        assert!(read_profile(profile.path(), None).limits.is_empty());

        fragment[3] = b'\n';
        write_log(profile.path(), fragment);
        assert_eq!(read_profile(profile.path(), None).limits.len(), 1);
    }

    #[test]
    fn missing_usage_leaves_sign_in_unknown_and_a_known_sign_out_wins() {
        let profile = Fixture::new();
        let missing = read_profile(profile.path(), Some(Login::Unknown));
        assert!(missing.signed_in, "absence must not be shown as signed out");
        assert!(missing.limits.is_empty());
        assert!(missing.fetched_at.is_none());

        write_log(profile.path(), billing(WEEK));
        assert_eq!(
            read_profile(profile.path(), Some(Login::SignedOut)),
            PlanUsage::signed_out(SessionAgent::Grok, None)
        );
        assert_eq!(read_profile(profile.path(), None).limits.len(), 1);
    }

    #[tokio::test]
    async fn absolute_grok_home_then_home_then_userprofile() {
        let home = Fixture::new();
        let user = Fixture::new();
        let override_dir = Fixture::new();
        for (profile, percent) in [
            (home.path().join(".grok"), 1),
            (user.path().join(".grok"), 2),
            (override_dir.path().to_owned(), 3),
        ] {
            write_log(&profile, billing(&format!(r#"{WEEK},"creditUsagePercent":{percent}"#)));
        }
        let mut env = HashMap::from([
            ("HOME".into(), home.path().to_str().unwrap().into()),
            ("USERPROFILE".into(), user.path().to_str().unwrap().into()),
            ("GROK_HOME".into(), override_dir.path().to_str().unwrap().into()),
        ]);
        assert_eq!(read(env.clone()).await.limits[0].used_percent, 3.);
        env.insert("GROK_HOME".into(), "relative".into());
        assert_eq!(read(env.clone()).await.limits[0].used_percent, 1.);
        env.insert("GROK_HOME".into(), String::new());
        env.insert("HOME".into(), String::new());
        assert_eq!(read(env).await.limits[0].used_percent, 2.);
    }
}
