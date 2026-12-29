use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use nexus_agents::{Agent, Vibe};
use nexus_providers::{Credential, ProviderError};

use super::{CatalogFuture, LocalAgentT, ModelFuture};
use crate::Login;
use crate::launch::{CredentialEnv, LaunchOptions};

#[cfg(feature = "vibe")]
#[path = "vibe_models.rs"]
mod models;
#[cfg(feature = "vibe")]
pub use models::vibe_effort;

/// Resolve the ACP companion of the installed Vibe executable.
#[cfg(feature = "vibe")]
pub fn vibe_acp_program(vibe: &Path, env: &HashMap<String, String>, cwd: &Path) -> Result<PathBuf, String> {
    let vibe = vibe
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|_| cwd.join(vibe));
    let path = env.get("PATH").or_else(|| {
        cfg!(windows)
            .then(|| env.iter().find(|(key, _)| key.eq_ignore_ascii_case("PATH")))
            .flatten()
            .map(|(_, value)| value)
    });
    let name = if cfg!(windows) { "vibe-acp.exe" } else { "vibe-acp" };
    vibe.as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .into_iter()
        .chain(
            std::iter::once_with(|| {
                vibe.as_ref()?
                    .canonicalize()
                    .ok()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .flatten(),
        )
        .chain(
            path.into_iter()
                .flat_map(std::env::split_paths)
                .filter(|entry| !entry.as_os_str().is_empty()),
        )
        .map(|dir| cwd.join(dir).join(name))
        .find(|candidate| executable(candidate))
        .ok_or_else(|| "Mistral Vibe's vibe-acp is missing. Update or reinstall Mistral Vibe, then try again.".into())
}

#[cfg(feature = "vibe")]
fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

fn subscription_env(env: &mut HashMap<String, String>) {
    crate::remove_env_var(env, "MISTRAL_API_KEY");
    // Vibe ignores case in VIBE_* names on every platform.
    env.retain(|name, _| !name.eq_ignore_ascii_case("VIBE_AUTH_MECHANISM"));
}

impl LocalAgentT for Vibe {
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
        #[cfg(feature = "vibe")]
        {
            Box::pin(models::discover(program, path, env))
        }
        #[cfg(not(feature = "vibe"))]
        {
            let _ = (program, path, env);
            Box::pin(async { Ok(None) })
        }
    }

    fn models_are_complete(&self, _version: Option<&str>) -> bool {
        false
    }

    fn settled_login(&self, _home: Option<&str>) -> Option<Login> {
        None
    }

    fn read_status(&self, _stdout: &str, _stderr: &str) -> (Login, Option<String>) {
        (Login::Unknown, None)
    }

    fn read_account(&self, _stdout: &str) -> Option<String> {
        None
    }

    fn launch(&self, mut options: LaunchOptions) -> (Vec<String>, HashMap<String, String>) {
        subscription_env(&mut options.env);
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
                remove: Agent::Vibe.entry().billing.plan_overrides.to_vec(),
                args: Vec::new(),
            }),
            other => Err(ProviderError::NotOffered {
                agent: Agent::Vibe,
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

    /// Vibe ends each MCP call after 60 seconds and drops its answer. 50 seconds leaves time for the answer to reach it.
    fn tool_wait_limit(&self) -> Option<Duration> {
        Some(Duration::from_secs(50))
    }

    /// Vibe's 60 second limit also covers the wait for the person's approval, and it sends no cancel when it ends.
    /// 55 seconds lets an answer reach Vibe before it gives up.
    fn approval_deadline(&self) -> Option<Duration> {
        Some(Duration::from_secs(55))
    }
}
