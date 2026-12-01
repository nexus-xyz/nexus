//! Read Grok billing without creating a conversation or sending a prompt.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::time::Instant;

use super::{from_acp, profile, read_log, signed_in};
use crate::event::SessionAgent;
use crate::harness::PlanProbe;
use crate::plans::PlanUsage;
use crate::process::{self, Spawn};

pub(crate) const METHOD: &str = "_x.ai/billing";
const DEADLINE: Duration = Duration::from_secs(10);
const INTERVAL: Duration = Duration::from_secs(300);

/// The installed build at this path. Replacing or updating the file invalidates method discovery.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Binary {
    path: PathBuf,
    file: Option<(SystemTime, u64)>,
}

impl Binary {
    fn new(path: PathBuf) -> Self {
        let file = std::fs::metadata(&path)
            .ok()
            .and_then(|metadata| Some((metadata.modified().ok()?, metadata.len())));
        Self { path, file }
    }
}

#[derive(Default)]
struct Cache {
    open: usize,
    next: Option<Instant>,
    last: HashMap<(PathBuf, Binary), PlanUsage>,
    // Keep the ACP version when the agent advertises one. The file identity avoids
    // launching the same installation just to rediscover its version.
    unsupported: HashMap<Binary, Option<String>>,
}

impl Cache {
    fn reserve(&mut self, binary: &Binary, now: Instant) -> bool {
        if self.open != 0 || self.unsupported.contains_key(binary) || self.next.is_some_and(|next| now < next) {
            return false;
        }
        self.next = Some(now + INTERVAL);
        true
    }
}

fn cache() -> MutexGuard<'static, Cache> {
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);
    CACHE.lock().unwrap_or_else(|error| error.into_inner())
}

/// Keep the background probe from starting a second Grok process while this session is open.
pub(crate) struct Session {
    profile: Option<PathBuf>,
    binary: Binary,
}

impl Session {
    pub(crate) fn open(spawn: &Spawn) -> Self {
        cache().open += 1;
        Self {
            profile: profile(&spawn.env),
            binary: Binary::new(spawn.program.clone()),
        }
    }

    /// Verify the existing login on a worker. This never delays opening a conversation.
    pub(crate) async fn can_poll(&self) -> bool {
        if cache().unsupported.contains_key(&self.binary) {
            return false;
        }
        let Some(profile) = self.profile.clone() else {
            return false;
        };
        tokio::time::timeout(DEADLINE, tokio::task::spawn_blocking(move || signed_in(&profile)))
            .await
            .is_ok_and(|result| result.unwrap_or(false))
    }

    pub(crate) fn record(&self, plan: PlanUsage) {
        if let Some(profile) = &self.profile {
            cache().last.insert((profile.clone(), self.binary.clone()), plan);
        }
    }

    pub(crate) fn method_missing(&self, version: Option<String>) {
        let mut cache = cache();
        cache.unsupported.insert(self.binary.clone(), version);
        if let Some(profile) = &self.profile {
            cache.last.remove(&(profile.clone(), self.binary.clone()));
        }
    }

    pub(crate) fn log_path(&self) -> Option<PathBuf> {
        self.profile.clone()
    }
}

/// Publish a complete reading without sending it through account rotation or turn history.
pub(crate) fn session_output(
    session: Option<&Session>,
    host: &std::sync::Arc<dyn crate::Host>,
    out: crate::driver::Out,
) -> Option<crate::driver::Out> {
    use crate::driver::Out;
    match out {
        Out::PlanUsage(plan) => {
            if let Some(session) = session {
                session.record(plan.clone());
                emit(host.as_ref(), plan);
            }
            None
        }
        Out::PlanMethodMissing { version } => {
            if let Some(session) = session {
                session.method_missing(version);
                if let Some(path) = session.log_path() {
                    let host = host.clone();
                    tokio::task::spawn_blocking(move || {
                        if signed_in(&path) {
                            emit(host.as_ref(), read_log(&path));
                        }
                    });
                }
            }
            None
        }
        other => Some(other),
    }
}

fn emit(host: &dyn crate::Host, plan: PlanUsage) {
    host.emit(crate::Emit::Plan(crate::plan_book::PlanReport {
        agent: SessionAgent::Grok,
        account: None,
        limits: plan.limits.clone(),
        at: crate::now_ms(),
        snapshot: Some(Box::new(plan)),
    }));
}

impl Drop for Session {
    fn drop(&mut self) {
        cache().open -= 1;
    }
}

enum Reply {
    Usage(PlanUsage),
    Missing(Option<String>),
}

pub(crate) async fn read_live(probe: PlanProbe) -> PlanUsage {
    let signed_out = || PlanUsage::signed_out(SessionAgent::Grok, None);
    let end = Instant::now() + DEADLINE;
    let checked_at = crate::now_ms();
    let Some(profile) = profile(&probe.env) else {
        return signed_out();
    };
    let binary = Binary::new(probe.program.clone());
    let path = profile.clone();
    let fallback = tokio::time::timeout_at(
        end,
        tokio::task::spawn_blocking(move || signed_in(&path).then(|| read_log(&path))),
    )
    .await;
    let Ok(Ok(Some(mut fallback))) = fallback else {
        cache().last.remove(&(profile, binary));
        return signed_out();
    };
    fallback.log_checked_at = Some(checked_at);
    let key = (profile.clone(), binary.clone());
    {
        let mut cache = cache();
        if cache.unsupported.contains_key(&binary) {
            return fallback;
        }
        if !cache.reserve(&binary, Instant::now()) {
            return cache.last.get(&key).cloned().unwrap_or(fallback);
        }
    }
    let cwd = probe.cwd.unwrap_or_else(std::env::temp_dir);
    let mut env = probe.env;
    nexus_local_agents::grok::subscription_env(&mut env);
    let program = probe.program;
    let result = tokio::time::timeout_at(end, async {
        crate::agent_launch::check_grok_subscription(program.clone(), cwd.clone(), env.clone())
            .await
            .ok()?;
        let child = {
            let cache = cache();
            if cache.open != 0 || cache.unsupported.contains_key(&binary) {
                return None;
            }
            process::spawn(&Spawn {
                program,
                args: crate::harness::grok::stdio_args(),
                env,
                cwd,
            })
            .ok()?
        };
        exchange(ProbeChild(child)).await
    })
    .await
    .ok()
    .flatten();
    let mut cache = cache();
    if let Some(Reply::Missing(version)) = result {
        cache.unsupported.insert(binary, version);
        cache.last.remove(&key);
        return fallback;
    }
    if cache.open != 0 || cache.unsupported.contains_key(&binary) {
        return cache.last.get(&key).cloned().unwrap_or(fallback);
    }
    let plan = match result {
        Some(Reply::Usage(plan)) => plan,
        _ => fallback,
    };
    cache.last.insert(key, plan.clone());
    plan
}

/// The deadline drops the exchange, also killing the whole process group.
struct ProbeChild(tokio::process::Child);

impl Drop for ProbeChild {
    fn drop(&mut self) {
        process::kill(self.0.id());
        let _ = self.0.start_kill();
    }
}

async fn exchange(mut child: ProbeChild) -> Option<Reply> {
    let mut stdin = child.0.stdin.take()?;
    let stdout = child.0.stdout.take()?;
    let mut stderr = child.0.stderr.take()?;
    let mut reader = crate::lines::Lines::new(BufReader::new(stdout), crate::lines::MAX_LINE, "Grok billing");
    let rpc = async {
        let mut buffer = Vec::new();
        let init = json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize",
            "params": crate::acp::initialize_params()
        });
        stdin.write_all(format!("{init}\n").as_bytes()).await.ok()?;
        let initialized = response(&mut reader, &mut buffer, 1).await?;
        if !crate::harness::grok::AUTH.accepts(&initialized["result"]["authMethods"]) {
            return None;
        }
        let request = json!({"jsonrpc":"2.0","id":2,"method":METHOD,"params":{}});
        stdin.write_all(format!("{request}\n").as_bytes()).await.ok()?;
        let reply = response(&mut reader, &mut buffer, 2).await?;
        if reply.pointer("/error/code").and_then(Value::as_i64) == Some(-32601) {
            let version = initialized
                .pointer("/result/agentInfo/version")
                .and_then(Value::as_str)
                .map(str::to_owned);
            return Some(Reply::Missing(version));
        }
        if reply.get("error").is_some() {
            return None;
        }
        from_acp(reply.get("result")?, crate::now_ms()).map(Reply::Usage)
    };
    tokio::pin!(rpc);
    // Drain stderr without collecting vendor output.
    tokio::select! {
        answer = &mut rpc => answer,
        _ = async { let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await; } => rpc.await,
    }
}

async fn response<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut crate::lines::Lines<R>,
    buffer: &mut Vec<u8>,
    id: u64,
) -> Option<Value> {
    loop {
        if reader.next(buffer).await.ok()? == 0 {
            return None;
        }
        let message = serde_json::from_slice::<Value>(buffer).ok();
        buffer.clear();
        if let Some(message) = message
            && message.get("method").is_none()
            && message.get("id").and_then(Value::as_u64) == Some(id)
        {
            return Some(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_probe_reserves_five_minutes_and_waits_for_open_sessions() {
        let mut cache = Cache::default();
        let binary = Binary::new("fake-grok".into());
        let now = Instant::now();
        cache.open = 1;
        assert!(!cache.reserve(&binary, now));
        cache.open = 0;
        assert!(cache.reserve(&binary, now));
        assert!(!cache.reserve(&binary, now + INTERVAL - Duration::from_secs(1)));
        assert!(cache.reserve(&binary, now + INTERVAL));
        cache.unsupported.insert(binary.clone(), Some("2.0.5".into()));
        assert!(!cache.reserve(&binary, now + 2 * INTERVAL));
    }
}
