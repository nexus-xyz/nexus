//! Muse Code runs on the person's local subscription.
//! Sessions use Muse Code's own profiles over MSP.

use nexus_agents::{AgentT, Muse};
use serde_json::Value;

use super::{
    AccountFolders, AppTools, Harness, Instructions, LauncherDelivery, Launching, LinkedPolicy, McpDelivery, McpStatus,
    ModeSettings, PayerCheck, PlanDepth, PlanFuture, PlanProbe, PlanSeen, RevertCursor, RunFacts, SessionFeatures,
    effort_under,
};
use crate::LaunchRequest;
use crate::driver::{Protocol, Start};
use crate::event::{AgentCapabilities, Effort, PermissionMode, SessionAgent, Via};
use crate::mcp_servers::{self, HttpEntry, McpServer, Values};
use crate::muse::Driver;

/// Muse Code's profile for each mode (https://dev.meta.ai/docs/muse-code/permissions). Ask me lets the person decide
/// every approval, so it is Manual. Muse has no profile that accepts edits alone: Accept edits asks too, as Codex's
/// does, so sessions saved in it still open.
pub(crate) fn permission_profile(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Plan => ":read-only",
        PermissionMode::Default | PermissionMode::AcceptEdits => ":ask-me",
        PermissionMode::Auto => ":auto-review",
        PermissionMode::BypassPermissions => ":unrestricted",
    }
}

/// `--reasoning-effort` and `turn/start`'s `reasoningEffort` (https://dev.meta.ai/docs/muse-code/configuration).
const EFFORTS: &[Effort] = &[
    Effort::Disabled,
    Effort::Minimal,
    Effort::Low,
    Effort::Medium,
    Effort::High,
    Effort::Xhigh,
    Effort::Max,
    Effort::Ultra,
];

impl Harness for Muse {
    fn args(&self, _start: &Start, _run: &RunFacts) -> Vec<String> {
        vec!["serve".into()]
    }

    fn titler(&self) -> crate::titler::Titler {
        crate::titler::Titler::OwnAnswer
    }

    fn protocol(&self, start: &Start) -> Box<dyn Protocol> {
        Box::new(Driver::new(start, Default::default()))
    }

    fn refuse_request(&self, request: &LaunchRequest) -> Result<(), String> {
        self.launch_refusal(request.via, None)?;
        if request.provider.is_some() {
            return Err("Muse Code runs on your local subscription only.".into());
        }
        crate::muse::check_payer(request.required_payer)
    }

    fn payer_check(&self) -> PayerCheck {
        PayerCheck::BeforeSpawn
    }

    fn mode_refusal(&self, mode: PermissionMode, offered: &[PermissionMode]) -> Option<String> {
        use nexus_session_types::mode_words::mode_words;
        let name = |mode| mode_words(SessionAgent::Muse, mode).0;
        let choices: Vec<_> = offered.iter().copied().map(name).collect();
        Some(format!(
            "{} does not offer {}. Choose {}.",
            self.label(),
            name(mode),
            choices.join(", ")
        ))
    }

    fn launch(&self, start: &Start) -> Launching {
        crate::muse::launching(start)
    }

    fn capabilities(&self, _version: Option<&str>) -> Option<AgentCapabilities> {
        None
    }

    fn live_capabilities(&self, version: Option<&str>, _commands: Option<&[String]>) -> AgentCapabilities {
        AgentCapabilities {
            version: version.map(String::from),
            ..AgentCapabilities::default()
        }
    }

    fn session_features(&self) -> SessionFeatures {
        SessionFeatures {
            native_commands: None,
            compact_instructions_refusal: None,
            live_rename: false,
            reads_account: false,
            skill_probe: None,
            uses_desktop_launch_setup: false,
            offers_workspace_choice: false,
            uses_simple_approvals: false,
            effort_selection: true,
            persistent_effort: false,
            cursor_starts_turn: false,
            local_only: true,
            deny_reason_as_message: false,
            steers_mid_turn: true,
        }
    }

    fn linked_policy(&self) -> LinkedPolicy {
        LinkedPolicy {
            owes_turn_after_task: false,
            children_ready_to_count: false,
        }
    }

    fn child_effort(&self, effort: Option<Effort>, ceiling: Option<Effort>) -> Option<Effort> {
        effort_under(effort, ceiling)
    }

    fn usual_efforts(&self) -> &'static [Effort] {
        EFFORTS
    }

    fn label(&self) -> &'static str {
        self.entry().identity.name
    }

    fn log_title(&self) -> &'static str {
        self.label()
    }

    fn fault_component(&self) -> &'static str {
        "agent_spawn.muse"
    }

    fn native_model(&self, id: &str) -> String {
        id.to_owned()
    }

    fn reads_model_catalog(&self) -> bool {
        false
    }

    fn uses_gateway_model_policy(&self) -> bool {
        false
    }

    fn answers_asks(&self) -> bool {
        false
    }

    fn switches(&self) -> bool {
        false
    }

    fn syncs(&self) -> bool {
        false
    }

    fn mode_settings(&self, mode: PermissionMode, _run: &RunFacts) -> ModeSettings {
        ModeSettings(vec![("permissionProfile", permission_profile(mode).into())])
    }

    fn no_auto_reason(&self) -> Option<&'static str> {
        None
    }

    fn offered_modes(&self) -> &'static [PermissionMode] {
        &[
            PermissionMode::Default,
            PermissionMode::AcceptEdits,
            PermissionMode::Plan,
            PermissionMode::Auto,
            PermissionMode::BypassPermissions,
        ]
    }

    fn default_mode(&self) -> PermissionMode {
        PermissionMode::Default
    }

    fn mode_change_requires_restart(&self, _started: PermissionMode, _next: PermissionMode) -> bool {
        false
    }

    fn reads_plan_usage(&self) -> bool {
        false
    }

    fn reads_plan_on_demand(&self) -> bool {
        false
    }

    fn uses_plan_limits_for_launch(&self) -> bool {
        false
    }

    fn plan_reading_updates_login(&self) -> bool {
        false
    }

    fn plan_reading_matches_email(&self) -> bool {
        false
    }

    fn reports_plan_snapshots(&self) -> bool {
        false
    }

    fn offers_local_plan(&self) -> bool {
        true
    }

    fn read_plan(&self, _probe: PlanProbe, _depth: PlanDepth) -> Option<PlanFuture> {
        None
    }

    fn plan_tier(&self, _name: &str) -> Option<&'static str> {
        None
    }

    fn observed_plan(&self, _observation: &Value) -> PlanSeen {
        PlanSeen::Keep
    }

    fn allows_subscription_fork(&self) -> bool {
        false
    }

    fn passes_only_named_env(&self) -> bool {
        false
    }

    fn mcp_servers(&self, servers: &[McpServer], values: &Values) -> McpDelivery {
        let mut session = mcp_servers::session_servers(servers, values);
        for (_, server) in mcp_servers::enabled(servers) {
            if let Some(seconds) = server.tool_timeout_sec {
                session.tool_timeouts.insert(server.name.clone(), seconds);
            }
            if let Some(url) = server.url.as_ref().filter(|_| server.command.is_none()) {
                let headers = server
                    .declared_values(values)
                    .map_or_else(Default::default, |(_, headers)| headers);
                session.http.insert(
                    server.name.clone(),
                    HttpEntry {
                        url: url.clone(),
                        headers,
                    },
                );
            }
        }
        session.remote.retain(|name| !session.http.contains_key(name));
        McpDelivery::Session(session)
    }

    fn mcp_launcher(&self, _program: &str, _servers: &[McpServer], _values: &Values) -> Option<LauncherDelivery> {
        None
    }

    fn app_tools(&self) -> AppTools {
        AppTools::SessionHttp
    }

    fn mcp_status(&self) -> McpStatus {
        McpStatus {
            page_key: "servers",
            status_keys: &["status"],
            reauthentication_failure: None,
        }
    }

    fn instructions(&self) -> Instructions {
        Instructions::SessionTools(super::ToolNames::McpQualified)
    }

    fn accounts(&self) -> Option<AccountFolders> {
        None
    }

    fn creates_account_dirs(&self) -> bool {
        false
    }

    fn plan_payer(&self) -> Option<&'static str> {
        Some(self.entry().identity.plan)
    }

    fn revert_cursor(&self) -> RevertCursor {
        RevertCursor::NotOffered
    }

    fn launch_refusal(&self, via: Via, _home: Option<&str>) -> Result<(), String> {
        match via {
            Via::Nexus => Err(self.entry().route_unsupported()),
            Via::Subscription => Ok(()),
        }
    }
}
