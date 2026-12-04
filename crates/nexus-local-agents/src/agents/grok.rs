//! Grok uses the person's own login. Model selection for ACP stays in the session protocol.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nexus_agents::{Agent, Grok};
use nexus_providers::{Credential, ProviderError};

use super::{CatalogFuture, LocalAgentT, ModelFuture};
use crate::Login;
use crate::launch::{CredentialEnv, LaunchOptions};

/// Whether `grok login` left a sign-in in `<profile>/auth.json`, read without running `grok` or the token.
/// `profile` is Grok's folder: `GROK_HOME`, else `~/.grok`.
/// A saved browser (OIDC) sign-in with a refresh token is [`Login::Plan`]. A missing or unreadable file is `None`:
/// Nexus cannot call that signed out, because Grok may keep its sign-in elsewhere.
pub fn grok_login(profile: &Path) -> Option<Login> {
    let text = std::fs::read_to_string(profile.join("auth.json")).ok()?;
    let saved: serde_json::Value = serde_json::from_str(&text).ok()?;
    saved
        .as_object()?
        .values()
        .any(|entry| {
            entry["auth_mode"] == "oidc" && entry["refresh_token"].as_str().is_some_and(|token| !token.is_empty())
        })
        .then_some(Login::Plan)
}

impl LocalAgentT for Grok {
    fn model_catalog<'a>(
        &self,
        _program: &'a Path,
        _env: &'a HashMap<String, String>,
        _dir: &'a Path,
    ) -> CatalogFuture<'a> {
        Box::pin(async { None })
    }

    /// The profile cache omits hidden models and can lag the models Grok accepts.
    fn models_are_complete(&self, _version: Option<&str>) -> bool {
        false
    }

    fn models<'a>(
        &self,
        _program: &'a Path,
        _path: &'a str,
        _version: Option<&'a str>,
        env: Option<&'a HashMap<String, String>>,
    ) -> ModelFuture<'a> {
        Box::pin(crate::grok_models::discover(env))
    }

    /// [`Login::Plan`] when `grok login` saved a sign-in under `home`. Grok has no status command.
    /// Callers that know the environment use [`crate::settled_login_in`], which honors `GROK_HOME`.
    fn settled_login(&self, home: Option<&str>) -> Option<Login> {
        let home = home.filter(|home| !home.is_empty())?;
        grok_login(&crate::shell::profile_under(Agent::Grok, Path::new(home)))
    }

    fn read_status(&self, _stdout: &str, _stderr: &str) -> (Login, Option<String>) {
        (Login::Unknown, None)
    }

    fn read_account(&self, _stdout: &str) -> Option<String> {
        None
    }

    fn launch(&self, mut options: LaunchOptions) -> (Vec<String>, HashMap<String, String>) {
        crate::grok::subscription_env(&mut options.env);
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
                set: vec![("GROK_DISABLE_API_KEY_AUTH", "true".into())],
                remove: Agent::Grok.entry().billing.plan_overrides.to_vec(),
                args: Vec::new(),
            }),
            other => Err(ProviderError::NotOffered {
                agent: Agent::Grok,
                kind: other.kind(),
            }),
        }
    }

    fn shell_variable(&self, _name: &str, _value: &str) -> Option<[String; 2]> {
        None
    }

    fn takes_short_model_flags(&self) -> bool {
        true
    }

    fn provider_model_id(&self, id: &str) -> String {
        id.to_string()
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
        true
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

    const SIGNED_IN: &str = r#"{"https://auth.x.ai::a":{"auth_mode":"oidc","refresh_token":"r","key":"k"}}"#;

    /// A folder that goes away with the test, even when an assertion fails.
    struct Folder(PathBuf);

    impl Folder {
        fn new(auth: Option<&str>) -> Self {
            let dir = std::env::temp_dir().join(format!("nexus-grok-login-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(dir.join(".grok")).expect("create the test Grok folder");
            if let Some(auth) = auth {
                std::fs::write(dir.join(".grok/auth.json"), auth).expect("write the test auth file");
            }
            Self(dir)
        }

        fn profile(&self) -> PathBuf {
            self.0.join(".grok")
        }

        fn home(&self) -> &str {
            self.0.to_str().expect("a UTF-8 temporary folder")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_saved_browser_sign_in_is_the_plan() {
        let folder = Folder::new(Some(SIGNED_IN));
        assert_eq!(grok_login(&folder.profile()), Some(Login::Plan));
        assert_eq!(
            crate::settled_login(Agent::Grok, Some(folder.home())),
            Some(Login::Plan)
        );
    }

    #[test]
    fn no_file_an_unreadable_file_or_no_usable_sign_in_stays_unchecked() {
        for auth in [
            None,
            Some("not json"),
            Some("{}"),
            Some("[]"),
            Some(r#"{"x":"not an object"}"#),
            Some(r#"{"x":[1,2]}"#),
            Some(r#"{"x":{"auth_mode":"oidc"}}"#),
            Some(r#"{"x":{"auth_mode":"oidc","refresh_token":5}}"#),
            Some(r#"{"x":{"auth_mode":"oidc","refresh_token":""}}"#),
            Some(r#"{"x":{"auth_mode":"key","refresh_token":"r"}}"#),
        ] {
            let folder = Folder::new(auth);
            assert_eq!(grok_login(&folder.profile()), None, "{auth:?}");
        }
        assert_eq!(crate::settled_login(Agent::Grok, None), None);
        assert_eq!(crate::settled_login(Agent::Grok, Some("")), None);
    }

    #[test]
    fn grok_home_decides_which_folder_is_read() {
        let default = Folder::new(Some(SIGNED_IN));
        let moved = Folder::new(None);
        let moved_signed_in = Folder::new(Some(SIGNED_IN));
        let env =
            |grok_home: Option<String>| move |name: &str| (name == "GROK_HOME").then(|| grok_home.clone()).flatten();
        let read =
            |grok_home: Option<String>| crate::settled_login_in(Agent::Grok, Some(default.home()), &env(grok_home));
        // Unset or empty: `~/.grok` under the home folder.
        assert_eq!(read(None), Some(Login::Plan));
        assert_eq!(read(Some(String::new())), Some(Login::Plan));
        // Set: a stale sign-in under `~/.grok` does not count.
        assert_eq!(read(Some(moved.profile().display().to_string())), None);
        assert_eq!(
            read(Some(moved_signed_in.profile().display().to_string())),
            Some(Login::Plan)
        );
    }
}
