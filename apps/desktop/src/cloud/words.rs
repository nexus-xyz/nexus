//! The Nexus app's words and rules for its cloud screens (`workbench/cloud-state.ts`, `cloud-ui.tsx`, `archive.ts`):
//! how a cloud session's machine reads, its one line while it comes up and the queue's line, the setup's checks, the
//! repository picker's order, Settings › Cloud's lines, what ending a session says, and the session's Cloud panel
//! (`cloud-actions.tsx`).

use nexus_remote::machine::Status;
use nexus_workbench::cloud_agent::cloud_agent;
use nexus_workbench::event::{SessionAgent, Via};

use super::{CloudInfo, CloudProgress, CloudRepo, CloudState, CloudStep};
use crate::machine_view::{Action, StatusView, Tone, status_view};
use crate::machines::CloudView;

const DAY: i64 = 86_400_000;

/// How a cloud machine reads in the sidebar, the pickers and Settings: by its provider state first (asleep, waking),
/// then by its connection once it runs (`cloudView`).
pub fn cloud_view(info: &CloudInfo, status: &Status, now: i64) -> StatusView {
    let view = |label, tone, detail: Option<String>, action| StatusView {
        label,
        tone,
        detail,
        action,
    };
    if resizing(info) {
        return view(
            "Restarting on a bigger machine",
            Tone::Busy,
            Some("It ran out of memory. The session continues once it is back.".into()),
            None,
        );
    }
    match info.state {
        CloudState::Queued => view(
            "Waiting for a machine",
            Tone::Busy,
            Some(queue_line(info.queued_until, now)),
            None,
        ),
        CloudState::Creating => view("Creating…", Tone::Busy, None, None),
        CloudState::Starting => view("Waking…", Tone::Busy, Some("Waking takes a few seconds.".into()), None),
        CloudState::Stopping => view("Going to sleep…", Tone::Busy, None, None),
        // Asleep reads as a quiet mark only: the person never has to think about it. Sending a message wakes it.
        CloudState::Sleeping => view("Asleep", Tone::Off, None, None),
        CloudState::Failed => view(
            "Failed",
            Tone::Warn,
            Some(
                info.error
                    .clone()
                    .unwrap_or_else(|| "The cloud provider says this machine broke.".into()),
            ),
            Some(Action::Retry),
        ),
        CloudState::Gone => view(
            "Deleted",
            Tone::Off,
            Some(
                "It no longer exists at the cloud provider: its disk was deleted after 14 days asleep, or someone deleted it.".into(),
            ),
            None,
        ),
        CloudState::Ready => match status {
            Status::Connected { update: None, .. } => view("Ready", Tone::Ok, None, None),
            Status::Closed => view("Offline", Tone::Off, None, Some(Action::Retry)),
            other => status_view(other),
        },
    }
}

/// Whether Gateway is restarting it on a bigger size, after it ran out of memory.
pub fn resizing(info: &CloudInfo) -> bool {
    info.stop_reason.as_deref() == Some("resize")
        && !matches!(info.state, CloudState::Ready | CloudState::Failed | CloudState::Gone)
}

/// "Waiting for a machine (about 3 min)": the line a queued session shows. Without an estimate, no time.
pub fn queue_line(queued_until: Option<i64>, now: i64) -> String {
    match queued_until {
        None => "Waiting for a machine".into(),
        Some(until) => {
            let minutes = ((until - now) as f64 / 60_000.0).ceil().max(1.0) as i64;
            format!("Waiting for a machine (about {minutes} min)")
        }
    }
}

/// Whether the machine is asleep or going to sleep. Opening one of its sessions does not wake it; typing in its
/// composer or sending a message does (`workspace/cloud_view.rs`).
pub fn is_asleep(info: &CloudInfo) -> bool {
    matches!(info.state, CloudState::Sleeping | CloudState::Stopping)
}

/// Whether to show the step: something is being created or woken, or stopped on an error.
pub fn shows_steps(progress: Option<&CloudProgress>) -> bool {
    progress.is_some_and(|progress| progress.error.is_some() || progress.step != CloudStep::Ready)
}

/// A cloud session's machine on its way (`CloudMachineProgress`): its title, whether its step shows, and why it
/// failed. None once the machine runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coming {
    pub title: String,
    pub steps: bool,
    pub failed: Option<String>,
}

pub fn coming(machine: &CloudView, now: i64) -> Option<Coming> {
    let info = &machine.info;
    let progress = machine.progress.as_ref();
    let queued = info.state == CloudState::Queued;
    let restarting = resizing(info);
    let asleep = is_asleep(info);
    let failed = progress.is_some_and(|progress| progress.error.is_some()) || info.state == CloudState::Failed;
    // A sleeping machine is not on its way until something wakes it: its wake's steps show then.
    if !queued && !restarting && !failed && !shows_steps(progress) {
        return None;
    }
    let title = if queued {
        queue_line(info.queued_until, now)
    } else if restarting {
        "Restarting on a bigger machine".into()
    } else if asleep {
        "Waking the machine".into()
    } else if failed {
        "The machine did not start".into()
    } else {
        STARTING.into()
    };
    let error = progress
        .and_then(|progress| {
            let words = progress.code.as_deref().and_then(|code| refusal(0, code));
            words.map(String::from).or_else(|| progress.error.clone())
        })
        .or_else(|| cloud_view(info, &machine.status, now).detail);
    Some(Coming {
        title,
        steps: !queued && !restarting && shows_steps(progress),
        failed: failed.then(|| error.unwrap_or_default()),
    })
}

/// How a step reads in the one-line status of a session whose machine comes up: "Starting a machine · Connecting".
pub fn step_line(step: CloudStep) -> &'static str {
    match step {
        CloudStep::Create => "Creating",
        CloudStep::Start => "Starting",
        CloudStep::Ssh => "Connecting",
        CloudStep::Setup => "Preparing",
        CloudStep::Install => "Installing Nexus",
        CloudStep::Connect => "Starting Nexus",
        CloudStep::Ready => "Ready",
    }
}

/// The one line above a cloud session's composer while its machine comes up, in place of the steps' card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartLine {
    /// On its way: what it does now.
    Busy(String),
    /// Stopped: why. Try again and End follow it.
    Failed(String),
}

/// The line while it starts.
const STARTING: &str = "Starting a machine";

/// The line once the machine runs and the session is being made there.
const CLONING: &str = "Cloning the repository";

/// The line of a machine on its way (`coming`), in short: the queue's line, a wake or a restart, the step it is at,
/// or why it failed. None once it runs.
pub fn machine_line(machine: &CloudView, now: i64) -> Option<StartLine> {
    let coming = coming(machine, now)?;
    if let Some(failed) = coming.failed {
        return Some(StartLine::Failed(if failed.is_empty() { coming.title } else { failed }));
    }
    let step = machine.progress.as_ref().filter(|_| coming.steps);
    Some(StartLine::Busy(match step {
        Some(progress) => format!("{} · {}", coming.title, step_line(progress.step)),
        None => coming.title,
    }))
}

/// The line of a new cloud session while it starts: why its start failed (`failed`), else its machine's line; before
/// Gateway answered with a machine, that one is on its way, and once it runs, the repository is cloned, with git's
/// progress (`cloning`: its stage and percent) once the machine said it.
pub fn start_line(
    machine: Option<&CloudView>,
    failed: Option<&str>,
    cloning: Option<&(String, Option<u8>)>,
    now: i64,
) -> StartLine {
    if let Some(failed) = failed {
        return StartLine::Failed(failed.to_string());
    }
    match machine {
        None => StartLine::Busy(STARTING.into()),
        Some(machine) => machine_line(machine, now).unwrap_or_else(|| StartLine::Busy(clone_line(cloning))),
    }
}

/// The stage a cloud machine's host says while it takes its saved copy of the repository instead of a clone:
/// "Starting from a saved copy of acme/web".
const SAVED_COPY: &str = "Starting from a saved copy of ";

/// The stage a cloud machine's own setup says while the repository's `.agents/setup` runs.
pub const RUNNING_SETUP: &str = "Running setup";

/// "Cloning the repository · Receiving objects · 43%", the stage alone without a percentage, the title before either.
/// A saved copy's stage and the setup's are the line alone, so the person sees which path the session took.
fn clone_line(cloning: Option<&(String, Option<u8>)>) -> String {
    match cloning {
        None => CLONING.into(),
        Some((stage, _)) if stage.starts_with(SAVED_COPY) || stage == RUNNING_SETUP => stage.clone(),
        Some((stage, None)) => format!("{CLONING} · {stage}"),
        Some((stage, Some(percent))) => format!("{CLONING} · {stage} · {percent}%"),
    }
}

/// Under the first message of a session whose machine is not ready yet.
pub const SENDS_WHEN_READY: &str = "Sends when the machine is ready";

/// A setup token lasts a year (`claude setup-token`); the app warns from 11 months on.
const TOKEN_DAYS: i64 = 365;
const TOKEN_WARN_DAYS: i64 = 335;

/// When the saved Claude token needs replacing: None while it is fine.
pub fn token_warning(saved_at: Option<i64>, now: i64) -> Option<String> {
    let age = (now - saved_at?).div_euclid(DAY);
    if age < TOKEN_WARN_DAYS {
        return None;
    }
    let left = TOKEN_DAYS - age;
    Some(if left > 0 {
        format!(
            "Expires in {left} day{}, make a new one.",
            if left == 1 { "" } else { "s" }
        )
    } else {
        "Expired, make a new one.".into()
    })
}

/// The repositories matching `query` (in `owner/name`), most recently pushed first (`pickRepos`).
pub fn pick_repos(repos: &[CloudRepo], query: &str) -> Vec<CloudRepo> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut picked: Vec<CloudRepo> = repos
        .iter()
        .filter(|repo| {
            let name = repo.name.to_lowercase();
            words.iter().all(|word| name.contains(word))
        })
        .cloned()
        .collect();
    picked.sort_by(|a, b| {
        b.pushed_at
            .unwrap_or(-1)
            .cmp(&a.pushed_at.unwrap_or(-1))
            .then_with(|| a.name.cmp(&b.name))
    });
    picked
}

/// Settings › Cloud's steps: the sign-ins every new machine gets from this computer.
pub use nexus_workbench::cloud_agent::Check;

/// The steps a cloud session with `agent` needs (`checksFor`): its own file under nexus-workbench's `cloud_agent` says.
pub fn checks_for(agent: SessionAgent) -> &'static [Check] {
    cloud_agent(agent).checks()
}

/// The steps still to do for `agent`, from this computer's account.
pub fn missing(agent: SessionAgent, claude: bool, github: bool) -> Vec<Check> {
    checks_for(agent)
        .iter()
        .copied()
        .filter(|check| match check {
            Check::Claude => !claude,
            Check::Github => !github,
        })
        .collect()
}

/// True when `agent` paid by `via` can't run on a cloud machine (`cloudPlanRefused`).
pub fn plan_refused(agent: SessionAgent, via: Via) -> bool {
    plan_refused_line(agent, via).is_some()
}

/// Why a new cloud session with `agent` paid by `via` can't start; `None` when it can ([`plan_refused`]). Each
/// agent's own file under nexus-workbench's `cloud_agent` says.
pub fn plan_refused_line(agent: SessionAgent, via: Via) -> Option<&'static str> {
    cloud_agent(agent).refused(via)
}

/// Why the organization can't start a cloud machine: Gateway's 403 `cloud_not_enabled`.
const NOT_ENABLED: &str = "Cloud machines aren't turned on for this organization yet.";

/// Why the person's role can't use cloud machines: any other 403.
const ROLE: &str = "Your role in this organization can't use cloud machines. Ask an admin if you need one.";

include!(concat!(env!("OUT_DIR"), "/cloud_start_refusals.rs"));

/// A start refusal keeps the remedy for the Gateway code. An unknown code uses the HTTP status.
pub fn refused(error: &nexus_cloud::Error) -> String {
    match error {
        nexus_cloud::Error::Api { status, code, .. } => start_refusal(*status, Some(code)).into(),
        other => other.to_string(),
    }
}

/// The words used for a start on this computer, including a cloud subsession.
pub fn start_refusal(status: u16, code: Option<&str>) -> &'static str {
    refusal(status, code.unwrap_or_default())
        .unwrap_or("The cloud session could not start. Try again or contact Nexus support if it keeps failing.")
}

/// The refusal words used by starts and the wake progress line.
pub fn refusal(status: u16, code: &str) -> Option<&'static str> {
    if let Some(code) = CloudStartRefusal::from_code(code) {
        return Some(refusal_words(code));
    }
    match status {
        401 => Some("Sign in to Nexus again to start a cloud session."),
        403 => Some("Your role in this organization can't use cloud machines."),
        429 => Some("Cloud starts are busy right now. Try again in a moment."),
        500..=599 => Some("Cloud machines are having trouble right now. Try again later."),
        _ => None,
    }
}

fn refusal_words(code: CloudStartRefusal) -> &'static str {
    use CloudStartRefusal::*;

    match code {
        AgentModelMismatch => "This model runs on a different agent. Pick that agent or choose another model.",
        AgentRetired => "This agent has been retired. Pick another agent.",
        AgentSessionToken => {
            "This agent's session credential cannot start cloud sessions. Start the session from a signed-in Nexus app."
        }
        AmbiguousLocalDevice => "Several of your computers can run this session. Pick one to continue.",
        AssistantProofRefused => {
            "This request could not use the Assistant's access. Start the session from a signed-in Nexus app."
        }
        BrowserNotReady => "The cloud machine's browser is still starting. Try again in a moment.",
        BudgetExceeded => {
            "Your cloud budget or available hours cannot cover this start. Ask an organization admin for help."
        }
        CliTooOld => "Your Nexus CLI needs an update. Update it and try again.",
        ClientConcurrencyLimit => "Too many requests from this app are still running. Wait a moment and try again.",
        ClientRevoked => "This app's Nexus sign-in has been revoked. Sign in from a different Nexus app.",
        ClientScope => "This app's sign-in cannot start cloud sessions. Sign in from the Nexus desktop app.",
        CloudBusy => "The cloud provider is busy. Wait a few minutes and try again.",
        CloudCapacity => "All cloud machines are in use. Try again in a few minutes.",
        CloudDailyStarts => "You reached today's limit of cloud starts. Try again tomorrow.",
        CloudFeatureUnsupported => {
            "This cloud provider cannot run all the features this machine needs. Ask an organization admin for help."
        }
        CloudMachineLimit => "You have as many cloud machines as your plan allows. End one first.",
        CloudNotEnabled => "Cloud machines aren't turned on for this organization yet. Ask an admin if you need one.",
        CloudProviderError => "The cloud provider had trouble starting the machine. Try again in a moment.",
        CloudRefused => {
            "The cloud provider refused this start. Try again or contact Nexus support if it keeps failing."
        }
        CloudStopped => "New cloud machines are paused. Try again later.",
        CloudTrialBusy => "Every free cloud machine is in use. Try again in a few minutes.",
        CloudTrialLimit => "Your organization runs one cloud machine at a time. Put the other one to sleep.",
        CloudUnavailable => "Cloud machines aren't available on this Nexus yet.",
        ConcurrencyLimit => "Your organization has too many requests in progress. Wait for one to finish and retry.",
        Conflict => "The session or machine changed during the start. Refresh and try again.",
        ConnectionExpired => "Your GitHub connection expired. Reconnect it in Nexus and try again.",
        ConnectionRequired => {
            "The selected GitHub account is not connected in Nexus. Connect it or choose a connected account."
        }
        ConnectorDisabled => "Your organization has disabled the GitHub connection. Ask an admin if you need access.",
        ConnectorNotOffered => "The GitHub connection is unavailable on this Nexus. Ask an admin for help.",
        CredentialConflict => "The request supplied conflicting sign-in credentials. Sign in again and retry.",
        DatabaseBusy => "Nexus is busy saving session data. Try again in a moment.",
        DepthLimit => {
            "This session cannot start another subsession at its current depth. Continue here or ask the parent session to start one."
        }
        DesktopNotReady => "The cloud machine's desktop is not ready yet. Try again in a moment.",
        DesktopRevoked => "This desktop version can no longer connect to Nexus. Install the latest version.",
        DeviceNeedsLocal => {
            "A computer can only run a local session. Choose a local session or clear the computer selection."
        }
        DeviceUnavailable => {
            "This computer cannot run a local session for you. Pick another computer or start in the cloud."
        }
        Draining => "Nexus is restarting. Try the cloud start again in a moment.",
        FanOutLimit => "This session has reached its limit of running subsessions. Wait for one to finish or stop one.",
        Forbidden => "Your role in this organization can't use cloud machines. Ask an admin if you need one.",
        GatewayAccessDenied => {
            "This Nexus does not serve your organization. Switch to an organization that can use it."
        }
        GithubConnectionRequired => "Connect GitHub in Nexus first, so the cloud can clone the project.",
        IdempotencyInProgress => "This start is already in progress. Wait a moment and check your sessions.",
        IdempotencyInterrupted => "The previous start was interrupted. Check your sessions before starting another.",
        IdempotencyKeyRequired => "Nexus could not identify this start request. Start a new session.",
        IdempotencyKeyReused => "Another request already used this start. Start a new session.",
        IdempotencyResponseNotStored => {
            "Nexus could not recover the first start's result. Check your sessions before trying again."
        }
        IdentityUnknown => {
            "Nexus could not find your account. Sign in again with the account you use for this organization."
        }
        IncompleteIdentityHeaders => {
            "Nexus could not identify your account from this request. Sign in again and retry."
        }
        InvalidAgent => "This agent can't run in the cloud. Pick another in the model menu.",
        InvalidCredential => "Your Nexus sign-in is no longer valid. Sign in again to start the session.",
        InvalidDevice => "Nexus could not identify the computer you picked. Pick it again from your computers.",
        InvalidIdempotencyKey => "Nexus could not read this start's request key. Start a new session.",
        InvalidLocation => "Nexus could not use the selected session location. Choose Cloud or one of your computers.",
        InvalidModel => "This model can't run in the cloud. Pick another in the model menu.",
        InvalidOperatorGrant => "Nexus could not read the operator grant. Start from your own Nexus account.",
        InvalidPayer => "Nexus could not use the selected way to pay. Pick an available option in the model menu.",
        InvalidPort => "The cloud provider refused a machine port. Ask an organization admin for help.",
        InvalidProject => "Nexus could not identify the selected project. Pick the project again.",
        InvalidPrompt => "The first message is empty or too long. Enter a shorter message and try again.",
        InvalidProxySignature => "Nexus could not verify the request through the web app. Sign in again and retry.",
        InvalidRepo => "Nexus could not identify this GitHub repository. Choose it again from your repositories.",
        InvalidRequest => "Nexus could not read this start request. Choose your session settings again and retry.",
        InvalidSessionId => "Nexus could not identify the session for this machine. Start a new session.",
        InvalidSshKey => {
            "The cloud provider refused the machine's SSH key. Try again or contact Nexus support if it keeps failing."
        }
        InvalidStartedBy => {
            "Nexus could not find a parent session you own. Open the parent session again or start a new session."
        }
        InvalidUiSignature => "Nexus could not verify the request from the web app. Reload the app and sign in again.",
        LocalHostAsleep => "The selected computer is asleep or offline. Wake it or choose another computer.",
        MachineGone => "The cloud machine ended before it could start. Start a new session.",
        MachineNotRunning => "The cloud machine is not running yet. Wait a moment and try again.",
        MachineTokenScope => {
            "This machine can start subsessions only from its own session. Open that session and try again."
        }
        MissingCredential => "Sign in to Nexus before starting a cloud session.",
        MixedIdentityHeaders => "Nexus received two sets of sign-in details. Sign in again and retry.",
        ModelComingSoon => "This model is not available yet. Pick another in the model menu.",
        ModelRequired => "Pick a model or agent in the model menu before starting the session.",
        ModuleKey => {
            "This credential only has model and connector access. Sign in to the Nexus app to start the session."
        }
        NoLocalComputer => "No computer is set up to run your local sessions. Open Nexus on one or choose Cloud.",
        NoRunnerProvider => "Your organization has no cloud runner configured. Ask an admin to set one up.",
        NotAMember => {
            "Your account is not a member of this organization. Switch organizations or ask for an invitation."
        }
        NotFound => {
            "This session or cloud start is unavailable on this Nexus. Pick a different project or ask an admin for help."
        }
        NotInTeam => "You are not on the team selected for this session. Pick one of your teams.",
        NulInString => "The start contains an unsupported character. Edit the first message and try again.",
        OperatorGrantInvalid => "The operator grant is no longer valid. Ask the organization for a new grant.",
        OperatorHeaderRefused => {
            "This sign-in cannot use an operator grant. Sign in with the account that received the grant."
        }
        OperatorLogUnavailable => "Nexus could not record this operator action. Wait and try again.",
        OperatorScope => "The operator grant does not allow cloud starts. Ask the organization for access.",
        Overloaded => "Nexus is handling too many requests. Wait a moment and try again.",
        PayerMismatch => {
            "A subsession uses the same payment option as its parent. Choose the parent's option or leave it unset."
        }
        PayerUnsupported => {
            "This payment option cannot start a cloud session here. Pick Nexus credits in the model menu."
        }
        PaymentPastDue => {
            "Your organization's payment is past due, so cloud sessions are paused. Ask an organization owner for help."
        }
        PaymentRequired => {
            "Your organization must resolve a payment before this session can start. Ask an owner for help."
        }
        PersonOnly => "A cloud session needs your own Nexus sign-in. Sign in and try again.",
        PersonalConnectorsBlocked => {
            "Your organization blocks personal GitHub connections. Ask an admin for help accessing this repository."
        }
        PortReserved => {
            "The cloud provider reserves a port this machine requested. Ask an organization admin for help."
        }
        ProjectArchived => "This project is archived. Pick an active project to start a cloud session.",
        ProjectHasNoRepos => "This project has no repositories yet. Add one on its page first.",
        ProjectIdUnsupported => "Projects are off on this Nexus. Start from a repository instead.",
        ProjectNotFound => "This project is gone or you do not have access. Pick another project or ask for access.",
        ProxySignatureRequired => {
            "Nexus could not verify this request through the web app. Open Nexus again and retry."
        }
        RateLimited => "You have made too many requests. Wait a moment and try again.",
        RepoAndProject => "Choose either a project or a repository to start this session.",
        RepoSetupUnavailable => {
            "This project's setup can't run in the cloud yet. Check that you and the Nexus GitHub App can read the repository."
        }
        RequestBodyBudgetFull => "Nexus is busy receiving requests. Wait a moment and try again.",
        RequestTimeout => "Nexus did not receive the whole request in time. Check your connection and try again.",
        RequestTooLarge => "The start request is too large. Shorten the first message or remove attachments and retry.",
        RoleRequired => "Your role does not allow you to start cloud sessions. Ask an organization admin for access.",
        RunnerEgressUnsupported => {
            "Your organization's runner cannot enforce the required network rules. Ask an admin for help."
        }
        SandboxDirectFailed => "The cloud provider could not connect to the machine. Wait a moment and retry.",
        SandboxNotReady => "The cloud provider is still preparing the machine. Try again in a moment.",
        SandboxRestoring => "The cloud provider is restoring the machine. Wait a moment and try again.",
        SandboxSecuring => "The cloud provider is securing the machine's connection. Wait a moment and try again.",
        SandboxStarting => "The cloud provider is starting the machine. Wait a moment and try again.",
        SnapshotDataExpired => "This machine's saved disk is no longer available. Start a new cloud session.",
        SshHostKeyUnavailable => "The cloud machine's secure connection is not ready. Try again in a moment.",
        Timeout => "Nexus did not finish the cloud start in time. Check your sessions before trying again.",
        TreeSpendCap => {
            "These sessions reached their shared spending limit. Continue in an open session or report back to the parent."
        }
        UiSignatureRequired => "Nexus could not verify the web app's request. Reload the app and retry.",
        Unauthenticated => "Nexus could not verify your sign-in. Sign in again to start the session.",
        UnknownModel => "Nexus does not recognize this model. Pick another in the model menu.",
        UnknownTeam => "Nexus could not find the selected team. Pick a different team.",
        Unprocessable => "Nexus could not use these session settings. Choose the settings again and retry.",
        UnsupportedCloudModel => "No cloud agent runs this model. Pick a different model or start a local session.",
        UpstreamError => "A service Nexus needs did not answer. Try again in a moment.",
    }
}

/// The one line Settings › Cloud shows instead of the checklist when cloud machines are unavailable.
pub fn unavailable_line(reason: Option<&str>) -> &'static str {
    match reason {
        Some("not_enabled" | "cloud_not_enabled") => NOT_ENABLED,
        Some("not_allowed") => ROLE,
        Some("signed_out") => "Sign in to Nexus to use a cloud machine.",
        Some("degraded") => {
            "Cloud machines are having trouble right now. Nexus keeps trying, and this goes away when they're back."
        }
        _ => "Cloud machines aren't available on this Nexus yet.",
    }
}

/// The person's cloud sessions by where their machines stand: running (or on the way), and asleep.
pub fn session_counts(machines: &[CloudView]) -> (usize, usize) {
    machines
        .iter()
        .filter(|machine| !matches!(machine.info.state, CloudState::Gone | CloudState::Failed))
        .fold((0, 0), |(running, asleep), machine| {
            if is_asleep(&machine.info) && !resizing(&machine.info) {
                (running, asleep + 1)
            } else {
                (running + 1, asleep)
            }
        })
}

/// "2 sessions running, 1 asleep".
pub fn counts_line((running, asleep): (usize, usize)) -> String {
    format!(
        "{running} session{} running, {asleep} asleep",
        if running == 1 { "" } else { "s" }
    )
}

/// A new cloud session's title: its first message's first line, cut at 80 characters.
pub fn session_title(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    if line.is_empty() {
        return "Cloud session".into();
    }
    if line.chars().count() <= 80 {
        return line.to_string();
    }
    let cut: String = line.chars().take(79).collect();
    format!("{}…", cut.trim_end())
}

/// What ending a cloud session does: archive or delete. Both delete its machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Archive,
    Delete,
}

/// The one question before a machine goes with commits that are on no remote (`unpushedText`, for one session).
pub fn unpushed_text(title: &str, unpushed: &[String], end: End) -> String {
    let doing = match end {
        End::Archive => "Archiving deletes its machine and them",
        End::Delete => "Deleting it deletes its machine and them",
    };
    format!(
        "\u{201c}{title}\u{201d} has commits that aren\u{2019}t on GitHub: {}. {doing}.",
        unpushed.join("; ")
    )
}

/// The question's action: "Archive anyway" or "Delete anyway".
pub fn anyway(end: End) -> &'static str {
    match end {
        End::Archive => "Archive anyway",
        End::Delete => "Delete anyway",
    }
}

/// What the notice says once the cloud session called `title` is gone (`endedText`).
pub fn ended_text(title: &str, end: End) -> String {
    match end {
        End::Archive => format!("Archived \u{201c}{title}\u{201d}"),
        End::Delete => format!("Deleted \u{201c}{title}\u{201d}"),
    }
}

/// The Code top bar's Cloud button's tip (`CloudActions`).
pub fn panel_tip(label: &str) -> String {
    format!("Cloud · {label}. Preview, share and watch")
}

/// The Cloud panel's title while its machine does not run: "Cloud is asleep".
pub fn panel_waiting(label: &str) -> String {
    format!("Cloud is {}", label.to_lowercase())
}

/// The Cloud panel's line under that title.
pub const PANEL_WAITING_NOTE: &str = "Its ports and desktop show once it is running.";

/// The Cloud panel while it asks the machine for its ports.
pub const PANEL_CHECKING: &str = "Checking the machine…";

/// The Cloud panel when nothing listens on a port.
pub const PANEL_NO_PORTS: &str = "Nothing listens on a port yet. Ask the agent to start the dev server.";

/// The Cloud panel's line after a share link for `port` was made: "Link copied." while the copy is fresh.
pub fn shared_line(port: u16, copied: bool) -> String {
    let copied = if copied { "Link copied. " } else { "" };
    format!("{copied}Anyone with the link can open port {port}.")
}

#[cfg(test)]
mod refusal_tests {
    use super::*;

    #[test]
    fn every_contract_cloud_start_refusal_has_its_own_words() {
        let source = include_str!("../../../../crates/nexus-client/contract/openapi.json");
        let contract: serde_json::Value = serde_json::from_str(source).expect("Gateway contract");
        let mut messages = std::collections::BTreeMap::new();
        for path in ["/v1/sessions", "/v1/cloud/machines"] {
            let responses = contract["paths"][path]["post"]["responses"].as_object().expect(path);
            for codes in responses
                .values()
                .filter_map(|response| response["x-nexus-refusal-codes"].as_object())
            {
                for code in codes.keys() {
                    let parsed = CloudStartRefusal::from_code(code).unwrap_or_else(|| panic!("missing code {code}"));
                    let message = refusal_words(parsed);
                    assert!(!message.is_empty(), "{code}");
                    if let Some(previous) = messages.insert(message, code) {
                        assert_eq!(previous, code, "{message}");
                    }
                }
            }
        }
        assert!(!messages.is_empty());
    }

    #[test]
    fn cloud_start_refusals_show_specific_words_and_fall_back_for_new_codes() {
        let refuse = |code: &str| {
            refused(&nexus_cloud::Error::Api {
                status: 409,
                code: code.into(),
                message: code.into(),
            })
        };
        assert_eq!(
            refuse("github_connection_required"),
            "Connect GitHub in Nexus first, so the cloud can clone the project."
        );
        assert_eq!(
            refuse("tree_spend_cap"),
            "These sessions reached their shared spending limit. Continue in an open session or report back to the parent."
        );
        assert_eq!(
            refuse("future_refusal"),
            "The cloud session could not start. Try again or contact Nexus support if it keeps failing."
        );
    }
}
