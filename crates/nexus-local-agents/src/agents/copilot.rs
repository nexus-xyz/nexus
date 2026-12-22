#[cfg(feature = "copilot")]
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nexus_agents::{Agent, Copilot};
use nexus_providers::{Credential, ProviderError};
#[cfg(feature = "copilot")]
use serde::Deserialize;

use super::{CatalogFuture, LocalAgentT, ModelFuture};
use crate::Login;
use crate::launch::{CredentialEnv, LaunchOptions};

#[cfg(feature = "copilot")]
#[path = "copilot_models.rs"]
mod models;

#[cfg(feature = "copilot")]
pub(crate) const APPROVAL_ENV: [&str; 2] = ["COPILOT_ALLOW_ALL", "COPILOT_ASSISTED_APPROVAL"];
#[cfg(feature = "copilot")]
const REGISTRY_VAR: &str = "COPILOT_PROVIDERS_CONFIG";

#[cfg(feature = "copilot")]
fn subscription_env(env: &mut HashMap<String, String>) {
    for name in Agent::Copilot
        .entry()
        .billing
        .plan_overrides
        .iter()
        .copied()
        .chain(APPROVAL_ENV)
    {
        crate::remove_env_var(env, name);
    }
}

#[cfg(feature = "copilot")]
/// The empty registry lives with the run and leaves the person's saved providers alone.
pub fn prepare_copilot_run(env: &mut HashMap<String, String>) -> std::io::Result<tempfile::TempDir> {
    subscription_env(env);
    let dir = tempfile::Builder::new().prefix("nexus-copilot-").tempdir()?;
    write_registry(dir.path(), env)?;
    Ok(dir)
}

#[cfg(feature = "copilot")]
fn write_registry(dir: &Path, env: &mut HashMap<String, String>) -> std::io::Result<()> {
    let registry = dir.canonicalize()?.join("providers.json");
    std::fs::write(&registry, "{}")?;
    env.insert(REGISTRY_VAR.into(), registry.to_string_lossy().into_owned());
    Ok(())
}

#[cfg(feature = "copilot")]
/// Probes share the run's registry and do not start the CLI updater.
pub fn prepare_copilot_probe(env: &mut HashMap<String, String>) {
    let registry = env.get(REGISTRY_VAR).cloned();
    subscription_env(env);
    env.extend(registry.map(|path| (REGISTRY_VAR.into(), path)));
    crate::remove_env_var(env, "COPILOT_AUTO_UPDATE");
    env.insert("COPILOT_AUTO_UPDATE".into(), "false".into());
}

#[cfg(feature = "copilot")]
const INSTRUCTION_DIRS: &str = "COPILOT_CUSTOM_INSTRUCTIONS_DIRS";

#[cfg(feature = "copilot")]
/// Append Nexus's run directory to the person's Copilot instruction directories.
pub fn extend_copilot_instruction_dirs(env: &mut HashMap<String, String>, dir: &Path) {
    let previous = env.get(INSTRUCTION_DIRS).or_else(|| {
        if cfg!(windows) {
            env.iter()
                .find_map(|(key, value)| key.eq_ignore_ascii_case(INSTRUCTION_DIRS).then_some(value))
        } else {
            None
        }
    });
    let path = dir.to_string_lossy();
    let dirs = match previous.filter(|dirs| !dirs.is_empty()) {
        Some(previous) => format!("{previous},{path}"),
        None => path.into_owned(),
    };
    CredentialEnv {
        set: vec![(INSTRUCTION_DIRS, Cow::Owned(dirs))],
        remove: Vec::new(),
        args: Vec::new(),
    }
    .apply(env);
}

#[cfg(feature = "copilot")]
#[derive(Deserialize)]
struct User {
    login: String,
}

#[cfg(feature = "copilot")]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignIn {
    #[serde(default)]
    logged_in_users: Vec<User>,
    last_logged_in_user: Option<User>,
}

#[cfg(feature = "copilot")]
pub(crate) fn login_in(home: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> Option<Login> {
    if ["GH_TOKEN", "GITHUB_TOKEN"]
        .into_iter()
        .any(|key| env(key).is_some_and(|value| !value.is_empty()))
    {
        return None;
    }
    let profile = env("COPILOT_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|home| !home.is_empty())
                .map(|home| Path::new(home).join(".copilot"))
        })?;
    let sign_in: SignIn = serde_json::from_reader(std::fs::File::open(profile.join("config.json")).ok()?).ok()?;
    sign_in
        .logged_in_users
        .into_iter()
        .chain(sign_in.last_logged_in_user)
        .any(|user| !user.login.trim().is_empty())
        .then_some(Login::Plan)
}

impl LocalAgentT for Copilot {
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
        program: &'a Path,
        path: &'a str,
        _version: Option<&'a str>,
        env: Option<&'a HashMap<String, String>>,
    ) -> ModelFuture<'a> {
        #[cfg(feature = "copilot")]
        {
            Box::pin(models::discover(program, path, env))
        }
        #[cfg(not(feature = "copilot"))]
        {
            let _ = (program, path, env);
            Box::pin(async { Ok(None) })
        }
    }

    fn models_are_complete(&self, _version: Option<&str>) -> bool {
        false
    }

    fn settled_login(&self, home: Option<&str>) -> Option<Login> {
        #[cfg(feature = "copilot")]
        {
            login_in(home, &|_| None)
        }
        #[cfg(not(feature = "copilot"))]
        {
            let _ = home;
            None
        }
    }

    fn read_status(&self, _stdout: &str, _stderr: &str) -> (Login, Option<String>) {
        (Login::Unknown, None)
    }

    fn read_account(&self, _stdout: &str) -> Option<String> {
        None
    }

    fn launch(&self, mut options: LaunchOptions) -> (Vec<String>, HashMap<String, String>) {
        #[cfg(feature = "copilot")]
        subscription_env(&mut options.env);
        #[cfg(not(feature = "copilot"))]
        for name in Agent::Copilot.entry().billing.plan_overrides {
            options.env.remove(*name);
        }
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
        let remove = Agent::Copilot.entry().billing.plan_overrides.to_vec();
        #[cfg(feature = "copilot")]
        let remove = remove.into_iter().chain(APPROVAL_ENV).collect();
        match credential {
            Credential::AgentLogin { account_dir: None, .. } => Ok(CredentialEnv {
                set: Vec::new(),
                remove,
                args: Vec::new(),
            }),
            other => Err(ProviderError::NotOffered {
                agent: Agent::Copilot,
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

#[cfg(all(test, feature = "copilot"))]
mod tests {
    use super::*;

    #[test]
    fn the_run_and_probe_clear_vendor_overrides_but_keep_git_authentication() {
        let mut env: HashMap<String, String> = Agent::Copilot
            .entry()
            .billing
            .plan_overrides
            .iter()
            .copied()
            .chain(APPROVAL_ENV)
            .chain(["GH_TOKEN", "GITHUB_TOKEN", "COPILOT_AUTO_UPDATE"])
            .map(|name| (name.into(), "fixture".into()))
            .collect();
        for name in [
            "copilot_allow_all",
            "copilot_assisted_approval",
            "copilot_providers_config",
        ] {
            env.insert(name.into(), "different case".into());
        }
        let files = prepare_copilot_run(&mut env).expect("write a run registry");
        let registry = PathBuf::from(&env[REGISTRY_VAR]);
        assert_eq!(
            registry.parent(),
            Some(files.path().canonicalize().expect("run directory").as_path())
        );
        assert_eq!(std::fs::read_to_string(&registry).expect("read the registry"), "{}");
        for probe in [false, true] {
            if probe {
                prepare_copilot_probe(&mut env);
            }
            for name in Agent::Copilot
                .entry()
                .billing
                .plan_overrides
                .iter()
                .copied()
                .chain(APPROVAL_ENV)
            {
                assert!(name == REGISTRY_VAR || !env.contains_key(name), "{name}");
            }
            for name in [
                "copilot_allow_all",
                "copilot_assisted_approval",
                "copilot_providers_config",
            ] {
                assert_eq!(env.contains_key(name), cfg!(not(windows)), "{name}");
            }
            assert_eq!(env["GH_TOKEN"], "fixture");
            assert_eq!(env["GITHUB_TOKEN"], "fixture");
            assert_eq!(env["COPILOT_AUTO_UPDATE"], if probe { "false" } else { "fixture" });
            assert_eq!(Path::new(&env[REGISTRY_VAR]), registry);
        }
    }

    #[test]
    fn instructions_extend_an_inherited_directory_with_the_platform_case_rule() {
        let mixed_case = "Copilot_Custom_Instructions_Dirs";
        let mut env = HashMap::from([(mixed_case.into(), "person".into())]);
        extend_copilot_instruction_dirs(&mut env, Path::new("nexus"));
        if cfg!(windows) {
            assert_eq!(env, HashMap::from([(INSTRUCTION_DIRS.into(), "person,nexus".into())]));
        } else {
            assert_eq!(env[INSTRUCTION_DIRS], "nexus");
            assert_eq!(env[mixed_case], "person");
        }
    }

    #[test]
    fn a_registry_write_failure_supplies_no_provider_path() {
        let dir = tempfile::tempdir().expect("fixture directory");
        std::fs::create_dir(dir.path().join("providers.json")).expect("occupy the registry path");
        let mut env = HashMap::from([(REGISTRY_VAR.into(), "user-registry".into())]);
        subscription_env(&mut env);
        assert!(write_registry(dir.path(), &mut env).is_err());
        assert!(!env.contains_key(REGISTRY_VAR));
    }

    #[test]
    fn the_sign_in_uses_the_selected_home_and_leaves_token_overrides_unchecked() {
        let home = tempfile::tempdir().expect("fixture home");
        let home_string = home.path().to_str().expect("UTF-8 fixture home");
        let profile = home.path().join("custom");
        std::fs::create_dir(&profile).expect("fixture profile");
        std::fs::write(
            profile.join("config.json"),
            r#"{"loggedInUsers":[{"host":"github.com","login":"fixture"}],"lastLoggedInUser":null}"#,
        )
        .expect("write fixture sign-in");
        let lookup = |name: &str| (name == "COPILOT_HOME").then(|| profile.to_string_lossy().into_owned());
        assert_eq!(login_in(Some(home_string), &|_| None), None);
        assert_eq!(login_in(Some(home_string), &lookup), Some(Login::Plan));
        for token in ["GH_TOKEN", "GITHUB_TOKEN"] {
            assert_eq!(
                login_in(Some(home_string), &|name| {
                    (name == token).then(String::new).or_else(|| lookup(name))
                }),
                Some(Login::Plan)
            );
            assert_eq!(
                login_in(Some(home_string), &|name| {
                    (name == token).then(|| "fixture".into()).or_else(|| lookup(name))
                }),
                None
            );
        }
    }
}
