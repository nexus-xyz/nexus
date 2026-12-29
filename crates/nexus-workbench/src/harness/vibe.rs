//! Mistral Vibe sessions use its local ACP executable and the person's own sign-in.

use std::{borrow::Cow, time::Duration};

use nexus_agents::{AgentT, Vibe};
use serde_json::Value;

use super::{
    AccountFolders, AppTools, Harness, Instructions, LauncherDelivery, Launching, LinkedPolicy, McpDelivery, McpStatus,
    ModeSettings, PlanDepth, PlanFuture, PlanProbe, PlanSeen, RevertCursor, RunFacts, SessionFeatures, ToolNames,
    effort_under,
};
use crate::LaunchRequest;
use crate::acp::{AppHttp, Driver, ModeMapping, Profile, ProfileKind, Steering, ThinkingLevels, UsageCounts};
use crate::driver::{Protocol, Start};
use crate::event::{AgentCapabilities, Effort, PermissionMode, Via};
use crate::mcp_servers::{McpServer, Values, session_servers};

#[path = "vibe_launch.rs"]
pub(crate) mod launch;
#[path = "vibe_mcp.rs"]
mod mcp;
#[path = "vibe_plan.rs"]
mod plan;
#[path = "vibe_trust.rs"]
mod trust;

static APP_HTTP: AppHttp = AppHttp {
    prepare: Some(|_, spawn| {
        Box::pin(async move {
            super::acp_http::check_http(crate::event::SessionAgent::Vibe, &super::acp_http::probe_spawn(spawn))
                .await?
                .ok_or_else(|| crate::acp::app_http_unchecked("Mistral Vibe"))
        })
    }),
    tool_access: |_| crate::orchestra::AppToolAccess::Full,
    shell: "bash",
    shell_aliases: &[],
    supports: crate::acp::requires_http_advertisement,
    shell_disabled_at_launch: true,
    discovery_notification: None,
};

const SMART_APPROVE: &str = "smart-approve";

const MODES: [(PermissionMode, &str); 4] = [
    (PermissionMode::Default, "ask"),
    (PermissionMode::AcceptEdits, "accept-edits"),
    (PermissionMode::Auto, SMART_APPROVE),
    (PermissionMode::BypassPermissions, "auto-approve"),
];

fn native_mode(mode: PermissionMode) -> Option<&'static str> {
    MODES.into_iter().find_map(|(each, id)| (each == mode).then_some(id))
}

pub(crate) fn profile() -> Profile {
    Profile {
        kind: ProfileKind::BuiltIn {
            meta: |_, _, _, _| Value::Null,
            #[cfg(feature = "grok")]
            plan_usage: None,
        },
        usage: UsageCounts {
            running_total: false,
            input_includes_cached: true,
        },
        steering: Steering::None,
        context_from_usage_update: true,
        name: Cow::Borrowed(Vibe.entry().identity.name),
        sign_in: None,
        subscription_auth: None,
        sign_in_help: Cow::Owned(format!("Run `{}` in a terminal", Vibe.entry().sign_in.login)),
        gateway_provider: None,
        app_http: Some(&APP_HTTP),
        modes: Some(ModeMapping {
            native: native_mode,
            observed: |id| {
                MODES
                    .into_iter()
                    .find_map(|(mode, name)| (Some(name) == id).then_some(mode))
            },
            confirm_opening: true,
            listed_only: true,
            accepts_unreported_opening: false,
            requested: |mode, _| native_mode(mode),
            at_start: |_, _| false,
            opening_notice: |_| None,
        }),
        mode_option: None,
        auto: None,
        reports_auto_offered: false,
        levels: Some(ThinkingLevels {
            option: "thinking",
            listed_only: true,
            observed: Some(nexus_local_agents::agents::vibe_effort),
            value: |effort| {
                Some(if effort == Effort::Disabled {
                    "off"
                } else {
                    effort.as_str()
                })
            },
            unsupported: Cow::Borrowed("The current Mistral Vibe model did not list that thinking level."),
        }),
        tool_presentation: None,
        mcp_tool_name: Some(mcp::tool_name),
        permission_presentation: None,
        mcp_tool_output: None,
        tool_session_failure: None,
        wait_for_tool_kind: false,
        lists_every_change: true,
        mcp_result_wrapper: None,
        own_turn_quiet: Duration::ZERO,
        approval_deadline: nexus_local_agents::agents::LocalAgentT::approval_deadline(&Vibe),
    }
}

impl Harness for Vibe {
    fn args(&self, _start: &Start, _run: &RunFacts) -> Vec<String> {
        Vec::new()
    }

    fn titler(&self) -> crate::titler::Titler {
        crate::titler::Titler::OwnAnswer
    }

    fn protocol(&self, start: &Start) -> Box<dyn Protocol> {
        Box::new(
            Driver::new(start, profile())
                .with_local_model_selection()
                .with_project_admission(trust::check)
                .with_first_prompt_check(plan::CHECK),
        )
    }

    fn refuse_request(&self, request: &LaunchRequest) -> Result<(), String> {
        self.launch_refusal(request.via, None)
    }

    fn launch(&self, start: &Start) -> Launching {
        Launching {
            protocol: self.protocol(start),
            steps: Some(Box::new(launch::Steps::default())),
        }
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
            deny_reason_as_message: true,
            steers_mid_turn: false,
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
        &[]
    }

    fn label(&self) -> &'static str {
        self.entry().identity.name
    }

    fn log_title(&self) -> &'static str {
        self.label()
    }

    fn fault_component(&self) -> &'static str {
        "agent_spawn.vibe"
    }

    fn native_model(&self, id: &str) -> String {
        id.to_owned()
    }

    fn reads_model_catalog(&self) -> bool {
        true
    }

    fn uses_gateway_model_policy(&self) -> bool {
        false
    }

    fn answers_asks(&self) -> bool {
        false
    }

    fn switches(&self) -> bool {
        true
    }

    fn syncs(&self) -> bool {
        false
    }

    fn mode_settings(&self, _mode: PermissionMode, _run: &RunFacts) -> ModeSettings {
        ModeSettings(Vec::new())
    }

    fn no_auto_reason(&self) -> Option<&'static str> {
        None
    }

    fn offered_modes(&self) -> &'static [PermissionMode] {
        &[
            PermissionMode::Default,
            PermissionMode::AcceptEdits,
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

    fn mcp_servers(&self, servers: &[McpServer], values: &Values) -> McpDelivery {
        let mut session = session_servers(servers, values);
        session.launchable.retain(|name, _| {
            let skip = mcp::reserved_namespace(name);
            if skip {
                session.invalid_names.push(name.clone());
            }
            !skip
        });
        McpDelivery::Session(session)
    }

    fn mcp_launcher(&self, _program: &str, _servers: &[McpServer], _values: &Values) -> Option<LauncherDelivery> {
        None
    }

    fn app_tools(&self) -> AppTools {
        AppTools::AcpHttp(&APP_HTTP)
    }

    fn mcp_status(&self) -> McpStatus {
        McpStatus {
            page_key: "data",
            status_keys: &[],
            reauthentication_failure: None,
        }
    }

    fn instructions(&self) -> Instructions {
        Instructions::SessionFile(ToolNames::Bare)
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

#[cfg(test)]
#[path = "vibe_tests.rs"]
mod tests;
