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
        .unwrap_or("The cloud session could not start. Try again or contact Nexus support.")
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
        AgentSessionToken => "Sign in to Nexus to start a session outside this agent's own session.",
        AmbiguousLocalDevice => "Several of your computers can run this session. Pick one to continue.",
        AssistantProofRefused => "The Assistant can't start this session. Start it from the Nexus app.",
        BrowserNotReady => "The cloud machine's browser is still starting. Try again in a moment.",
        BudgetExceeded => "Your cloud budget or hours can't cover this start. Ask an admin for help.",
        CliTooOld => "Your Nexus CLI needs an update. Update it and try again.",
        ClientConcurrencyLimit => "Too many requests from this app are still running. Wait a moment and try again.",
        ClientRevoked => "This app's Nexus sign-in has been revoked. Sign in from a different Nexus app.",
        ClientScope => "This app's sign-in cannot start cloud sessions. Sign in from the Nexus desktop app.",
        CloudBusy => "The cloud provider is busy. Wait a few minutes and try again.",
        CloudCapacity => "All cloud machines are in use. Try again in a few minutes.",
        CloudDailyStarts => "You reached today's limit of cloud starts. Try again tomorrow.",
        CloudFeatureUnsupported => "This provider lacks a required cloud feature. Ask an admin for help.",
        CloudMachineLimit => "You have as many cloud machines as your plan allows. End one first.",
        CloudNotEnabled => "Cloud machines aren't turned on here yet. Ask an admin if you need one.",
        CloudProviderError => "The cloud provider had trouble starting the machine. Try again in a moment.",
        CloudRefused => "The provider refused the start. Try again or contact Nexus support.",
        CloudStopped => "New cloud machines are paused. Try again later.",
        CloudTrialBusy => "Every free cloud machine is in use. Try again in a few minutes.",
        CloudTrialLimit => "Your organization runs one cloud machine at a time. Put the other one to sleep.",
        CloudUnavailable => "Cloud machines aren't available on this Nexus yet.",
        ConcurrencyLimit => "Your organization has too many requests in progress. Wait and try again.",
        Conflict => "The session or machine changed during the start. Refresh and try again.",
        ConnectionExpired => "Your GitHub connection expired. Reconnect it in Nexus and try again.",
        ConnectionRequired => "The chosen GitHub account isn't connected. Connect it or pick another.",
        ConnectorDisabled => "Your organization disabled GitHub connections. Ask an admin for access.",
        ConnectorNotOffered => "The GitHub connection is unavailable on this Nexus. Ask an admin for help.",
        CredentialConflict => "The request supplied conflicting sign-in credentials. Sign in again and retry.",
        DatabaseBusy => "Nexus is busy saving session data. Try again in a moment.",
        DepthLimit => "This session can't nest another subsession. Continue here or ask the parent.",
        DesktopNotReady => "The cloud machine's desktop is not ready yet. Try again in a moment.",
        DesktopRevoked => "This desktop version can no longer connect to Nexus. Install the latest version.",
        DeviceNeedsLocal => "Choose a local session to use this computer, or clear your selection.",
        DeviceUnavailable => "This computer can't run your local session. Choose another or pick Cloud.",
        Draining => "Nexus is restarting. Try the cloud start again in a moment.",
        FanOutLimit => "Too many subsessions are running. Wait for one to finish or stop one.",
        Forbidden => "Your role can't use cloud machines. Ask an admin if you need one.",
        GatewayAccessDenied => "This Nexus doesn't serve your organization. Switch organizations and retry.",
        GithubConnectionRequired => "Connect GitHub in Nexus first, so the cloud can clone the project.",
        IdempotencyInProgress => "This start is already in progress. Wait a moment and check your sessions.",
        IdempotencyInterrupted => "The previous start was interrupted. Check your sessions before starting another.",
        IdempotencyKeyRequired => "Nexus could not identify this start request. Start a new session.",
        IdempotencyKeyReused => "Another request already used this start. Start a new session.",
        IdempotencyResponseNotStored => "Nexus lost the previous start result. Check your sessions before retrying.",
        IdentityUnknown => "Nexus couldn't find this account. Sign in with your organization account.",
        IncompleteIdentityHeaders => {
            "Nexus could not identify your account from this request. Sign in again and retry."
        }
        InvalidAgent => "This agent can't run in the cloud. Pick another in the model menu.",
        InvalidCredential => "Your Nexus sign-in is no longer valid. Sign in again to start the session.",
        InvalidDevice => "Nexus could not identify the computer you picked. Pick it again from your computers.",
        InvalidEffort => "This effort level can't run in the cloud. Pick another in the model menu.",
        InvalidIdempotencyKey => "Nexus could not read this start's request key. Start a new session.",
        InvalidLocation => "Nexus can't use this location. Choose Cloud or one of your computers.",
        InvalidModel => "This model can't run in the cloud. Pick another in the model menu.",
        InvalidOperatorGrant => "Nexus could not read the operator grant. Start from your own Nexus account.",
        InvalidPayer => "This payment option isn't available. Pick another in the model menu.",
        InvalidPermissionMode => "This permission mode can't run in the cloud. Choose another mode.",
        InvalidPort => "The cloud provider refused a machine port. Ask an organization admin for help.",
        InvalidProject => "Nexus could not identify the selected project. Pick the project again.",
        InvalidPrompt => "The first message is empty or too long. Enter a shorter message and try again.",
        InvalidProxySignature => "Nexus could not verify the request through the web app. Sign in again and retry.",
        InvalidRepo => "Nexus couldn't identify this GitHub repository. Choose it again.",
        InvalidRequest => "Nexus couldn't read the start request. Review your settings and try again.",
        InvalidSessionId => "Nexus could not identify the session for this machine. Start a new session.",
        InvalidSshKey => "The provider refused the machine's SSH key. Retry or contact Nexus support.",
        InvalidStartedBy => "The parent session isn't available. Reopen it or start a new session.",
        InvalidUiSignature => "Nexus couldn't verify the web app's request. Reload and sign in again.",
        LocalHostAsleep => "The selected computer is asleep or offline. Wake it or choose another computer.",
        MachineGone => "The cloud machine ended before it could start. Start a new session.",
        MachineNotRunning => "The cloud machine is not running yet. Wait a moment and try again.",
        MachineTokenScope => "Use this machine's own session and choose a restricted permission mode.",
        MissingCredential => "Sign in to Nexus before starting a cloud session.",
        MixedIdentityHeaders => "Nexus received two sets of sign-in details. Sign in again and retry.",
        ModelComingSoon => "This model is not available yet. Pick another in the model menu.",
        ModelRequired => "Pick a model or agent in the model menu before starting the session.",
        ModuleKey => "This key only reaches models and connectors. Sign in to start a session.",
        NoLocalComputer => "No computer is set up to run your local sessions. Open Nexus on one or choose Cloud.",
        NoRunnerProvider => "Your organization has no cloud runner configured. Ask an admin to set one up.",
        NotAMember => "You're not in this organization. Switch organizations or ask for an invite.",
        NotFound => "The cloud start is unavailable. Pick another project or ask an admin.",
        NotInTeam => "You are not on the team selected for this session. Pick one of your teams.",
        NulInString => "The start contains an unsupported character. Edit the first message and try again.",
        OperatorGrantInvalid => "The operator grant is no longer valid. Ask the organization for a new grant.",
        OperatorHeaderRefused => "Sign in with the account that received the operator grant.",
        OperatorLogUnavailable => "Nexus could not record this operator action. Wait and try again.",
        OperatorScope => "The operator grant does not allow cloud starts. Ask the organization for access.",
        Overloaded => "Nexus is handling too many requests. Wait a moment and try again.",
        PayerMismatch => "Use the parent's payment option for this subsession or leave it unset.",
        PayerUnsupported => "This payment option can't start here. Pick Nexus credits in the model menu.",
        PaymentPastDue => "Your organization's payment is past due. Ask an owner for help.",
        PaymentRequired => "Starting needs an organization payment. Ask an owner for help.",
        PersonOnly => "A cloud session needs your own Nexus sign-in. Sign in and try again.",
        PersonalConnectorsBlocked => "Your organization blocks personal GitHub connections. Ask an admin for access.",
        PortReserved => "The cloud provider reserves this port. Ask an admin for help.",
        ProjectArchived => "This project is archived. Pick an active project to start a cloud session.",
        ProjectHasNoRepos => "This project has no repositories yet. Add one on its page first.",
        ProjectIdUnsupported => "Projects are off on this Nexus. Start from a repository instead.",
        ProjectNotFound => "This project is gone or you lack access. Pick another or ask for access.",
        ProxySignatureRequired => {
            "Nexus could not verify this request through the web app. Open Nexus again and retry."
        }
        RateLimited => "You have made too many requests. Wait a moment and try again.",
        RepoAndProject => "Choose either a project or a repository to start this session.",
        RepoSetupUnavailable => "Cloud setup can't read this repository. Check access for the Nexus GitHub App.",
        RequestBodyBudgetFull => "Nexus is busy receiving requests. Wait a moment and try again.",
        RequestTimeout => "Nexus did not receive the whole request in time. Check your connection and try again.",
        RequestTooLarge => "The start is too large. Shorten the message or remove attachments.",
        RoleRequired => "Your role can't start cloud sessions. Ask an admin for access.",
        RunnerEgressUnsupported => "Your runner can't enforce the cloud network rules. Ask an admin for help.",
        SandboxDirectFailed => "The cloud provider could not connect to the machine. Wait a moment and retry.",
        SandboxNotReady => "The cloud provider is still preparing the machine. Try again in a moment.",
        SandboxRestoring => "The cloud provider is restoring the machine. Wait a moment and try again.",
        SandboxSecuring => "The cloud provider is securing the machine's connection. Wait a moment and try again.",
        SandboxStarting => "The cloud provider is starting the machine. Wait a moment and try again.",
        SnapshotDataExpired => "This machine's saved disk is no longer available. Start a new cloud session.",
        SshHostKeyUnavailable => "The cloud machine's secure connection is not ready. Try again in a moment.",
        StartOptionsNeedCloud => "This start's options need the cloud. Choose Cloud or clear those options.",
        Timeout => "Nexus didn't finish the start in time. Check your sessions before retrying.",
        TreeSpendCap => "These sessions reached their spending limit. Continue in an open session.",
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
            let statuses = contract["paths"][path]["post"]["x-nexus-refusal-codes"]
                .as_object()
                .expect(path);
            for codes in statuses
                .values()
                .map(|codes| codes.as_object().expect("refusal codes by status"))
            {
                for code in codes.keys() {
                    let parsed = CloudStartRefusal::from_code(code).unwrap_or_else(|| panic!("missing code {code}"));
                    let message = refusal_words(parsed);
                    assert!((1..=85).contains(&message.chars().count()), "{code}: {message}");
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
            "These sessions reached their spending limit. Continue in an open session."
        );
        assert_eq!(
            refuse("future_refusal"),
            "The cloud session could not start. Try again or contact Nexus support."
        );
    }
}
