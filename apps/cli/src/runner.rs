//! `nexus runner <dispatch-script>`: the machine runner of "bring your own cloud". A company runs it in its own cloud
//! account, under systemd or as a container. It dials Gateway with the runner token (`NEXUS_RUNNER_TOKEN`) and waits.
//! For each job (start, sleep or delete a machine) it runs the dispatch script with the job's inputs as environment
//! variables. The engine is `nexus_client::runner`; this file reads the arguments and prints what happens.
//!
//! It never prompts: it takes a token from the environment, or stops and says how to get one. Nothing is read from
//! the person's `nexus auth login` sign-in: a runner is a machine's, not a person's.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Context;
use crate::args::Args;
use crate::error::{CliError, Result, usage};
use crate::json::pretty;
use crate::style::Style;

/// The runner token's environment variable.
pub const TOKEN_VAR: &str = "NEXUS_RUNNER_TOKEN";
/// Runner tokens start with this, so a leaked one is easy to spot.
const TOKEN_PREFIX: &str = "nxr_";
const DEFAULT_CONCURRENCY: usize = 8;
const MAX_CONCURRENCY: usize = 256;

pub const USAGE: &str = "nexus runner <dispatch-script> [--name N] [--concurrency N] [--url U] [--json]";

pub fn runner_help(style: &Style) -> Vec<String> {
    vec![
        format!("{}  {USAGE}", style.bold("Usage")),
        String::new(),
        "Runs your company's own machines from your cloud account. It dials Nexus and waits for jobs: start, sleep or"
            .to_string(),
        "delete a machine. For each job it runs <dispatch-script> once, with the job in environment variables."
            .to_string(),
        String::new(),
        format!("  {TOKEN_VAR}=nxr_… nexus runner /opt/nexus/dispatch.sh"),
        String::new(),
        format!("  {TOKEN_VAR}  the runner token, made in your organization's settings (required)"),
        "  --name         the name settings show for this runner (default: this computer's name)".to_string(),
        format!("  --concurrency  jobs at once (default {DEFAULT_CONCURRENCY})"),
        "  --url          Nexus's address (default: NEXUS_GATEWAY, else the one you logged in to)".to_string(),
        "  --json         one JSON object per line on stdout, for logs".to_string(),
        String::new(),
        "A job's output goes to this runner's log. A script exits 0 when done, 75 to try again later (no capacity,"
            .to_string(),
        "quota or rate limit), 64 when it does not understand the job, anything else on failure. It may print one"
            .to_string(),
        "line `nexus-result {\"ref\":\"i-0abc\"}` to report the cloud's id for the machine.".to_string(),
    ]
}

/// What the person typed, checked.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub script: PathBuf,
    pub token: String,
    pub name: String,
    pub concurrency: usize,
}

/// Reads and checks the arguments and the token. No network, no prompt.
pub fn plan(rest: &[String], ctx: &Context, args: &Args) -> Result<Plan> {
    let Some(script) = rest.first().filter(|script| !script.is_empty()) else {
        return usage(
            "Give the dispatch script to run for each job.",
            Some(&format!("Usage: {USAGE}")),
        );
    };
    if rest.len() > 1 {
        return usage(
            "The dispatch script takes no arguments: a job's inputs come as environment variables.",
            Some(&format!("Usage: {USAGE}")),
        );
    }
    let token = ctx
        .var(TOKEN_VAR)
        .map(|token| token.trim().to_string())
        .unwrap_or_default();
    if token.is_empty() {
        return Err(CliError::hint(
            format!("{TOKEN_VAR} is not set, so the runner cannot connect."),
            format!(
                "Create a runner token in your organization's settings, then run `{TOKEN_VAR}=nxr_… nexus runner {script}`. It is shown once."
            ),
        )
        .into());
    }
    if !token.starts_with(TOKEN_PREFIX) {
        return Err(CliError::hint(
            format!("{TOKEN_VAR} is not a runner token: they start with {TOKEN_PREFIX}."),
            "Create one in your organization's settings. An API key from `nexus auth login` does not work here.",
        )
        .into());
    }
    let concurrency = match args.flag("concurrency") {
        None if args.has("concurrency") => return usage("--concurrency needs a number.", None),
        None => DEFAULT_CONCURRENCY,
        Some(text) => match text.parse::<usize>() {
            Ok(n) if (1..=MAX_CONCURRENCY).contains(&n) => n,
            _ => {
                return usage(
                    format!("--concurrency must be a number from 1 to {MAX_CONCURRENCY}, not {text:?}."),
                    None,
                );
            }
        },
    };
    let name = args
        .flag_set("name")
        .map(str::to_string)
        .or_else(|| ctx.hostname.clone().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| "runner".to_string());
    let script = ctx.cwd.join(script);
    check_script(&script)?;
    Ok(Plan {
        script,
        token,
        name,
        concurrency,
    })
}

/// The script is a file this user can run.
fn check_script(script: &Path) -> Result<()> {
    let Ok(meta) = std::fs::metadata(script) else {
        return Err(CliError::hint(
            format!("There is no dispatch script at {}.", script.display()),
            "Give the path of your script, for example /opt/nexus/dispatch.sh.",
        )
        .into());
    };
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = true;
    if !meta.is_file() || !executable {
        return Err(CliError::hint(
            format!("{} is not an executable file.", script.display()),
            format!("Run `chmod +x {}`, and start it with a #! line.", script.display()),
        )
        .into());
    }
    Ok(())
}

pub fn runner_command(
    rest: &[String],
    ctx: &Context,
    gateway: &str,
    args: &Args,
    json: bool,
    style: &Style,
) -> Result<i32> {
    if rest.first().map(String::as_str) == Some("help") {
        if json {
            return Ok(print(ctx, &json!({ "usage": USAGE })));
        }
        for line in runner_help(style) {
            ctx.io.out(&line);
        }
        return Ok(0);
    }
    let plan = plan(rest, ctx, args)?;
    // `--url` wins; then NEXUS_GATEWAY or the saved sign-in's address, which the caller passes; then the default.
    serve(plan, args.flag_set("url").unwrap_or(gateway), json)
}

fn print(ctx: &Context, value: &serde_json::Value) -> i32 {
    ctx.io.out(&pretty(value));
    0
}

#[cfg(not(unix))]
fn serve(_: Plan, _: &str, _: bool) -> Result<i32> {
    Err(CliError::hint(
        "nexus runner runs on Linux and macOS.",
        "Run it on a Linux machine or in a Linux container in your cloud account.",
    )
    .into())
}

#[cfg(unix)]
fn serve(plan: Plan, gateway: &str, json: bool) -> Result<i32> {
    use nexus_client::runner::{self, Config, Event, Limits, Waits};

    let render: std::sync::Arc<dyn Fn(Event) + Send + Sync> = std::sync::Arc::new(move |event| {
        if json {
            if let Ok(line) = serde_json::to_string(&event) {
                println!("{line}");
            }
        } else if let Some(line) = describe(&event) {
            eprintln!("{line}");
        }
    });
    if !json {
        eprintln!(
            "nexus runner {}: {} runs up to {} jobs at once with {}",
            crate::VERSION,
            plan.name,
            plan.concurrency,
            plan.script.display()
        );
    }
    let config = Config {
        gateway: gateway.to_string(),
        token: plan.token,
        name: plan.name,
        concurrency: plan.concurrency,
        script: plan.script,
        version: crate::VERSION.to_string(),
        waits: Waits::default(),
        limits: Limits::default(),
        on_event: render,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| CliError::new(format!("Could not start the runner: {error}")))?;
    let outcome = runtime.block_on(async {
        use tokio::signal::unix::{SignalKind, signal};
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let mut term = signal(SignalKind::terminate())?;
        let mut int = signal(SignalKind::interrupt())?;
        tokio::spawn(async move {
            tokio::select! {
                _ = term.recv() => {}
                _ = int.recv() => {}
            }
            let _ = stop_tx.send(true);
        });
        Ok::<_, std::io::Error>(runner::run(config, stop_rx).await)
    });
    match outcome {
        Ok(Ok(())) => Ok(0),
        Ok(Err(runner::Error::Url(message))) => Err(CliError::hint(
            message,
            "Pass Nexus's https address with --url, or run `nexus auth login --url <address>` first.",
        )
        .into()),
        Ok(Err(runner::Error::Refused(error))) => Err(CliError::hint(
            format!("Nexus refused this runner: {error}"),
            format!(
                "Check {TOKEN_VAR}. A revoked token stops working: create a new one in your organization's settings. If Nexus says this runner is too old, install a newer nexus."
            ),
        )
        .into()),
        Err(error) => Err(CliError::new(format!("Could not listen for stop signals: {error}")).into()),
    }
}

/// One line of the runner's log for the person.
#[cfg(unix)]
fn describe(event: &nexus_client::runner::Event) -> Option<String> {
    use nexus_client::runner::Event;
    Some(match event {
        Event::Connected { url } => format!("Connected to {url}. Waiting for jobs."),
        Event::Disconnected {
            reason,
            retry_in_seconds,
        } => {
            format!("Disconnected: {reason}. Trying again in {retry_in_seconds} s.")
        }
        Event::JobStarted {
            job_id,
            job,
            machine_id,
            attempt,
        } => format!("[{job_id}] {} machine {machine_id} (attempt {attempt})", job.as_str()),
        Event::JobLine { job_id, line, .. } => format!("[{job_id}] {line}"),
        Event::JobDone {
            job_id,
            exit_code,
            timed_out,
        } => format!(
            "[{job_id}] exit {exit_code}{}",
            if *timed_out { " (timed out)" } else { "" }
        ),
        Event::JobIgnored { job_id, reason } if job_id.is_empty() => format!("Ignored a message: {reason}"),
        Event::JobIgnored { job_id, reason } => format!("[{job_id}] not run: {reason}"),
    })
}
