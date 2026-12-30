//! GitHub Copilot sessions on the person's local subscription.

use std::{borrow::Cow, time::Duration};

use nexus_agents::{AgentT, Copilot};
use serde_json::{Value, json};

use super::{
    AccountFolders, AppTools, Harness, Instructions, LauncherDelivery, Launching, LinkedPolicy, McpDelivery, McpStatus,
    ModeSettings, PlanDepth, PlanFuture, PlanProbe, PlanSeen, RevertCursor, RunFacts, SessionFeatures, effort_under,
};
use crate::acp::{
    AppHttp, ApprovalCall, ApprovalPresentation, Driver, ModeMapping, ModeOption, PermissionPresentation, Profile,
    ProfileKind, Steering, ThinkingLevels, UsageCounts,
};
use crate::driver::{Protocol, Start};
use crate::event::{AgentCapabilities, Effort, PermissionMode, Via};
use crate::mcp_servers::{BROWSER, BUILTIN, McpServer, SessionMcp, Values, session_servers};
use crate::orchestra::{self, AppToolAccess};

#[path = "copilot_launch.rs"]
mod launch;

const AGENT: &str = "https://agentclientprotocol.com/protocol/session-modes#agent";
const PLAN: &str = "https://agentclientprotocol.com/protocol/session-modes#plan";
const MODES: &[PermissionMode] = &[
    PermissionMode::Default,
    PermissionMode::Plan,
    PermissionMode::Auto,
    PermissionMode::BypassPermissions,
];

fn native(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Plan => Some(PLAN),
        PermissionMode::Default | PermissionMode::Auto | PermissionMode::BypassPermissions => Some(AGENT),
        PermissionMode::AcceptEdits => None,
    }
}

fn allow_all(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Default | PermissionMode::Plan => Some("off"),
        PermissionMode::Auto => Some("auto"),
        PermissionMode::BypassPermissions => Some("on"),
        PermissionMode::AcceptEdits => None,
    }
}

fn restart(current: PermissionMode, next: PermissionMode) -> bool {
    // Plan runs without sub-agents.
    (current == PermissionMode::Plan) != (next == PermissionMode::Plan)
}

static APP_HTTP: AppHttp = AppHttp {
    prepare: Some(|_, spawn| {
        Box::pin(async {
            let mut probe = super::acp_http::probe_spawn(spawn);
            probe.args = vec!["--acp".into()];
            // App tools are checked before the session gets its registry.
            let _registry = launch::prepare_registry(&mut probe)?;
            nexus_local_agents::prepare_copilot_probe(&mut probe.env);
            super::acp_http::check_http(crate::event::SessionAgent::Copilot, &probe)
                .await?
                .ok_or_else(|| crate::acp::app_http_unchecked("GitHub Copilot"))
        })
    }),
    tool_access: |_| AppToolAccess::Full,
    shell: "bash",
    shell_aliases: &[],
    supports: crate::acp::requires_http_advertisement,
    shell_disabled_at_launch: true,
    discovery_notification: None,
};

pub(crate) const ACP_PROFILE: Profile = Profile {
    kind: ProfileKind::BuiltIn {
        meta: |_, _, _, _| json!({}),
        #[cfg(feature = "grok")]
        plan_usage: None,
    },
    steering: Steering::Extension,
    name: Cow::Borrowed("GitHub Copilot"),
    sign_in: None,
    subscription_auth: None,
    sign_in_help: Cow::Borrowed("Run `copilot login` in a terminal"),
    gateway_provider: None,
    app_http: Some(&APP_HTTP),
    modes: Some(ModeMapping {
        native,
        observed: |reported| match reported {
            Some(AGENT) => Some(PermissionMode::Default),
            Some(PLAN) => Some(PermissionMode::Plan),
            _ => None,
        },
        confirm_opening: true,
        listed_only: false,
        accepts_unreported_opening: false,
        requested: |mode, _| native(mode),
        at_start: restart,
        opening_notice: |_| None,
    }),
    mode_option: Some(ModeOption {
        option: "allow_all",
        value: allow_all,
    }),
    usage: UsageCounts {
        running_total: true,
        input_includes_cached: true,
    },
    context_from_usage_update: true,
    auto: None,
    reports_auto_offered: false,
    levels: Some(ThinkingLevels {
        option: "reasoning_effort",
        listed_only: true,
        observed: None,
        value: |effort| Some(effort.as_str()),
        unsupported: Cow::Borrowed("GitHub Copilot accepts the reasoning levels its model lists."),
    }),
    tool_presentation: None,
    mcp_tool_name: None,
    lists_every_change: false,
    permission_presentation: Some(PermissionPresentation {
        identify: Some(configured_tool),
        present: present_permission,
    }),
    mcp_tool_output: None,
    tool_session_failure: None,
    wait_for_tool_kind: false,
    mcp_result_wrapper: None,
    own_turn_quiet: Duration::ZERO,
};

const APP_ACTION: &str = "mcp__nexus_app__do_app_action";

fn app_action_input(kind: &str, raw: &Value) -> bool {
    kind == "other"
        && raw["id"].as_str().is_some_and(|id| !id.trim().is_empty())
        && raw.get("args").is_none_or(Value::is_object)
        && raw
            .as_object()
            .is_some_and(|fields| fields.keys().all(|key| matches!(key.as_str(), "id" | "args")))
}

fn configured_tool(frame: &Value, mcp: &SessionMcp) -> Option<String> {
    if frame.get("sessionUpdate").is_some() && frame["sessionUpdate"] != "tool_call" {
        return None;
    }
    let title = frame["title"].as_str()?;
    if frame["kind"] == "execute" && frame["rawInput"]["command"] == title {
        return None;
    }
    let match_tool =
        |server: &str, tool: &str| (title == format!("{server}-{tool}")).then(|| format!("mcp__{server}__{tool}"));
    if mcp.has_builtin_nexus()
        && let Some(tool) = crate::driver::builtin_tool_names().find_map(|tool| match_tool(BUILTIN, tool))
    {
        return Some(tool);
    }
    let mounted = |name: &str| mcp.servers.iter().any(|server| server["name"] == name);
    if mcp.app_servers.browser
        && mounted(BROWSER)
        && let Some(tool) = crate::browser_routing::tool_definitions()
            .iter()
            .filter_map(|entry| entry["name"].as_str())
            .find_map(|tool| match_tool(BROWSER, tool))
    {
        return Some(tool);
    }
    let toolsets = mcp.app_servers.session_tools.filter(|_| mounted(orchestra::SERVER))?;
    orchestra::definitions(toolsets, true, crate::linked::SubsessionAgents::all())
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .find_map(|tool| match_tool(orchestra::SERVER, tool))
        .filter(|name| {
            name != APP_ACTION
                || app_action_input(frame["kind"].as_str().unwrap_or_default(), &frame["rawInput"])
                || (frame["sessionUpdate"] == "tool_call"
                    && frame["kind"] == "other"
                    && frame["rawInput"].as_object().is_some_and(serde_json::Map::is_empty))
        })
}

fn present_permission(call: ApprovalCall<'_>) -> ApprovalPresentation {
    let raw = call.input;
    let request = call.frame;
    let kind = request
        .get("kind")
        .map_or(call.kind, |kind| kind.as_str().unwrap_or_default());
    let Some(title) = request["title"].as_str().filter(|title| !title.trim().is_empty()) else {
        return incomplete_permission();
    };
    let retained = call.retained_tool.filter(|name| {
        name.strip_prefix("mcp__")
            .and_then(|name| name.split_once("__"))
            .is_some_and(|(server, tool)| tool == title || title == format!("{server}-{tool}"))
    });
    let tool = call
        .identified_tool
        .or(retained)
        .filter(|name| *name != APP_ACTION || app_action_input(kind, raw));
    if raw.is_null()
        || raw.as_object().is_some_and(serde_json::Map::is_empty)
        || raw.as_array().is_some_and(Vec::is_empty)
        || raw.as_str().is_some_and(|text| text.trim().is_empty())
    {
        return incomplete_permission();
    }

    let mut input = raw.clone();
    let has_field = |name| raw[name].as_str().is_some_and(|text| !text.trim().is_empty());
    if kind == "execute" {
        use crate::tool_rows::{RequestFolder, request_folder};

        if !has_field("command") {
            return incomplete_permission();
        }
        match request_folder(raw) {
            RequestFolder::Reported(folder) if !folder.trim().is_empty() => {}
            RequestFolder::Absent => {
                let Some(folder) = call
                    .working_directory
                    .and_then(std::path::Path::to_str)
                    .filter(|p| !p.trim().is_empty())
                else {
                    return incomplete_permission();
                };
                input["cwd"] = json!(folder);
            }
            _ => return incomplete_permission(),
        }
    } else if tool.is_none() && kind == "edit" && !(has_field("fileName") && has_field("diff")) {
        return incomplete_permission();
    }
    ApprovalPresentation {
        name: tool.unwrap_or("Copilot tool").into(),
        input,
        deny_only: false,
    }
}

fn incomplete_permission() -> ApprovalPresentation {
    ApprovalPresentation {
        name: "Copilot tool".into(),
        input: json!("Copilot did not send what will run."),
        deny_only: true,
    }
}

impl Harness for Copilot {
    fn args(&self, _start: &Start, _run: &RunFacts) -> Vec<String> {
        vec!["--acp".into()]
    }

    fn titler(&self) -> crate::titler::Titler {
        crate::titler::Titler::OwnAnswer
    }

    fn protocol(&self, start: &Start) -> Box<dyn Protocol> {
        let mut driver = Driver::new(start, ACP_PROFILE);
        if let Some(model) = start.model {
            driver.require_launch_model(model);
        }
        Box::new(driver)
    }

    fn launch(&self, start: &Start) -> Launching {
        Launching {
            protocol: self.protocol(start),
            steps: Some(Box::new(launch::Steps::new(start.mode))),
        }
    }

    fn capabilities(&self, _version: Option<&str>) -> Option<AgentCapabilities> {
        None
    }

    fn live_capabilities(&self, version: Option<&str>, commands: Option<&[String]>) -> AgentCapabilities {
        AgentCapabilities {
            version: version.map(String::from),
            commands: commands.map(<[_]>::to_vec),
            ..AgentCapabilities::default()
        }
    }

    fn session_features(&self) -> SessionFeatures {
        SessionFeatures {
            native_commands: Some(super::NativeCommands { compact: None }),
            compact_instructions_refusal: None,
            live_rename: false,
            reads_account: false,
            skill_probe: None,
            uses_desktop_launch_setup: true,
            offers_workspace_choice: false,
            uses_simple_approvals: false,
            effort_selection: true,
            persistent_effort: false,
            cursor_starts_turn: false,
            local_only: true,
            deny_reason_as_message: true,
            steers_mid_turn: ACP_PROFILE.steering.supports_steering(),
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
        "agent_spawn.copilot"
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
        false
    }

    fn syncs(&self) -> bool {
        false
    }

    fn mode_settings(&self, mode: PermissionMode, _run: &RunFacts) -> ModeSettings {
        ModeSettings(
            [("modeId", native(mode)), ("allow_all", allow_all(mode))]
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key, value.into())))
                .collect(),
        )
    }

    fn no_auto_reason(&self) -> Option<&'static str> {
        None
    }

    fn offered_modes(&self) -> &'static [PermissionMode] {
        MODES
    }

    fn default_mode(&self) -> PermissionMode {
        PermissionMode::Default
    }

    fn mode_change_requires_restart(&self, started: PermissionMode, next: PermissionMode) -> bool {
        restart(started, next)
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
        McpDelivery::Session(session_servers(servers, values))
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
        Instructions::OwnPrompt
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
