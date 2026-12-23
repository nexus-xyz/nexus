use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nexus_agents::{Agent, Muse};
use nexus_providers::{Credential, ProviderError};
use serde_json::Value;

use super::{CatalogFuture, LocalAgentT, ModelFuture};
use crate::Login;
use crate::launch::{CredentialEnv, LaunchOptions};

impl LocalAgentT for Muse {
    fn model_catalog<'a>(
        &self,
        _program: &'a Path,
        _env: &'a HashMap<String, String>,
        _dir: &'a Path,
    ) -> CatalogFuture<'a> {
        Box::pin(async { None })
    }

    fn models<'a>(
        &self,
        _program: &'a Path,
        _path: &'a str,
        _version: Option<&'a str>,
        _env: Option<&'a HashMap<String, String>>,
    ) -> ModelFuture<'a> {
        Box::pin(async { Ok(None) })
    }

    fn models_are_complete(&self, _version: Option<&str>) -> bool {
        false
    }

    fn settled_login(&self, _home: Option<&str>) -> Option<Login> {
        None
    }

    fn read_status(&self, stdout: &str, stderr: &str) -> (Login, Option<String>) {
        // A subscription needs a Meta login. Only the MSP check can identify a keyless cloud endpoint.
        if stdout.trim().is_empty() && stderr.trim() == "muse usage: not logged in: run `muse login` first" {
            return (Login::SignedOut, None);
        }
        let Ok(reply) = serde_json::from_str::<Value>(stdout) else {
            return (Login::Unknown, None);
        };
        if reply["schemaVersion"].as_u64() != Some(1) {
            return (Login::Unknown, None);
        }
        match (reply.get("allowance"), reply.get("reason")) {
            (Some(Value::Null), Some(reason)) if reason == "api_key" => (Login::ApiKey, None),
            // Muse can report no allowance before first use. MSP checks whether the login has an active plan.
            (Some(Value::Null), Some(reason)) if reason.is_null() || reason == "no_allowance" => (Login::Plan, None),
            (Some(allowance), Some(Value::Null)) if allowance.is_object() => {
                let tier = allowance["tier"]
                    .as_str()
                    .filter(|tier| !tier.trim().is_empty() && !tier.bytes().all(|byte| byte.is_ascii_digit()));
                (Login::Plan, tier.map(str::to_owned))
            }
            _ => (Login::Unknown, None),
        }
    }

    fn read_account(&self, _stdout: &str) -> Option<String> {
        None
    }

    fn launch(&self, mut options: LaunchOptions) -> (Vec<String>, HashMap<String, String>) {
        let overrides = Agent::Muse.entry().billing.plan_overrides;
        options.env.retain(|name, _| {
            !overrides
                .iter()
                .any(|&key| name == key || cfg!(windows) && name.eq_ignore_ascii_case(key))
        });
        (options.args, options.env)
    }

    fn launch_with_credential(
        &self,
        options: LaunchOptions,
        _credential: Credential,
    ) -> (Vec<String>, HashMap<String, String>) {
        self.launch(options)
    }

    fn credential_env<'c>(&self, credential: &'c Credential) -> Result<CredentialEnv<'c>, ProviderError> {
        match credential {
            Credential::AgentLogin { account_dir: None, .. } => Ok(CredentialEnv {
                set: Vec::new(),
                remove: Agent::Muse.entry().billing.plan_overrides.to_vec(),
                args: Vec::new(),
            }),
            other => Err(ProviderError::NotOffered {
                agent: Agent::Muse,
                kind: other.kind(),
            }),
        }
    }

    fn shell_variable(&self, _name: &str, _value: &str) -> Option<[String; 2]> {
        None
    }

    fn takes_short_model_flags(&self) -> bool {
        false
    }

    fn provider_model_id(&self, id: &str) -> String {
        id.to_owned()
    }

    fn takes_instructions(&self) -> bool {
        false
    }

    fn with_instructions(&self, args: &[String], _text: &str) -> Vec<String> {
        args.to_vec()
    }

    fn takes_recording(&self) -> bool {
        false
    }

    fn takes_prompt_argument(&self) -> bool {
        false
    }

    fn with_recording(&self, args: &[String], _prompt: &str, _sheet: &Path) -> Vec<String> {
        args.to_vec()
    }

    fn memory(&self, _home: &Path, _repo: &Path) -> std::io::Result<Vec<nexus_agent_memory::NativeEntry>> {
        crate::native_memory::unsupported()
    }

    fn write_memory(&self, _home: &Path, _repo: &Path, _entries: &[nexus_agent_memory::Entry]) -> std::io::Result<()> {
        crate::native_memory::unsupported()
    }

    fn keeps_transcript(&self) -> bool {
        false
    }

    fn newest_conversation(&self, _home: &Path, _cwd: &Path, _since: SystemTime) -> Option<String> {
        None
    }

    fn transcript(&self, _home: &Path, _cwd: &Path, _id: &str) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_key_and_plan_without_requiring_usage() {
        let saved_key = r#"{"schemaVersion":1,"allowance":null,"reason":"api_key","hint":null}"#;
        let plan = r#"{"schemaVersion":1,"allowance":{"tier":"Muse Code Everyday Usage"},"reason":null,"hint":null}"#;
        let unused = r#"{"schemaVersion":1,"allowance":null,"reason":"no_allowance","hint":"server_sent_no_usage"}"#;
        assert_eq!(Muse.read_status(saved_key, ""), (Login::ApiKey, None));
        assert_eq!(
            Muse.read_status(plan, ""),
            (Login::Plan, Some("Muse Code Everyday Usage".into()))
        );
        assert_eq!(Muse.read_status(unused, ""), (Login::Plan, None));
    }

    #[test]
    fn reports_signed_out_only_for_the_exact_cli_answer() {
        let signed_out = "muse usage: not logged in: run `muse login` first\n";
        assert_eq!(Muse.read_status("", signed_out), (Login::SignedOut, None));
        for error in ["request timed out", &format!("could not reach service\n{signed_out}")] {
            assert_eq!(Muse.read_status("", error), (Login::Unknown, None));
        }
    }

    #[test]
    fn leaves_an_unrecognized_answer_unknown_and_omits_numeric_tier_ids() {
        let unknown = r#"{"schemaVersion":1,"allowance":null,"reason":"network_error"}"#;
        let tier_id = r#"{"schemaVersion":1,"allowance":{"tier":"12345"},"reason":null}"#;
        assert_eq!(Muse.read_status(unknown, ""), (Login::Unknown, None));
        assert_eq!(Muse.read_status(tier_id, ""), (Login::Plan, None));
    }

    #[cfg(unix)]
    #[test]
    fn only_checks_sign_in_with_a_supported_muse_binary() {
        let dir = tempfile::tempdir().expect("Muse status fixture");
        let bin = dir.path().join("muse");
        crate::output::write_fake_script(
            &bin,
            r#"#!/bin/sh
case "$*" in
  --version) printf '%s\n' "$VERSION" ;;
  'usage --json') printf '%s\n' '{"schemaVersion":1,"allowance":null,"reason":"api_key","hint":null}' ;;
  *) exit 2 ;;
esac
"#,
        );
        for (version, expected) in [
            ("Muse Code 1.5.0", None),
            ("Muse Code 1.5.1 (1.5.1-R11278.1)", Some((Login::ApiKey, None, None))),
        ] {
            let env = HashMap::from([("VERSION".into(), version.into())]);
            assert_eq!(crate::login_with(Agent::Muse, &bin, &env, dir.path()), expected);
        }
    }
}
