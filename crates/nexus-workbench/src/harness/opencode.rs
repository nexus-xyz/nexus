//! OpenCode sessions use the shared ACP protocol with OpenCode's provider configuration.
//!
//! The picker's controls map to what OpenCode's ACP server offers. The model is its `model` option. The reasoning level
//! is its `effort` option, whose levels are the picked model's variants. Plan only is its `plan` agent, which
//! `session/set_mode` switches to at any time. The other modes are permission rules that OpenCode reads only as it
//! starts ([`with_mode`]), so a running session goes back from Plan only to the mode it started in, and changes to
//! another only by starting again.

use std::borrow::Cow;
#[cfg(feature = "opencode")]
use std::collections::HashMap;
use std::time::Duration;

use nexus_agents::{AgentT, Opencode};
#[cfg(feature = "opencode")]
use serde_json::Map;
use serde_json::{Value, json};

use super::{
    AccountFolders, AppTools, Harness, Instructions, LinkedPolicy, McpDelivery, McpStatus, ModeSettings, PlanDepth,
    PlanFuture, PlanProbe, PlanSeen, RevertCursor, RunFacts, SessionFeatures, TaskControlHints, effort_under,
};
use crate::acp::{Driver, ModeMapping, Profile, ThinkingLevels};
use crate::driver::{Protocol, Start};
use crate::event::{AgentCapabilities, Effort, PermissionMode, Via};
use crate::mcp_servers::{McpServer, Values};

/// The variable OpenCode reads extra config from, over the person's own files.
#[cfg(feature = "opencode")]
const CONFIG_VAR: &str = "OPENCODE_CONFIG_CONTENT";

const MODES: [PermissionMode; 4] = [
    PermissionMode::Default,
    PermissionMode::AcceptEdits,
    PermissionMode::BypassPermissions,
    PermissionMode::Plan,
];

pub(crate) const ACP_PROFILE: Profile = Profile {
    name: Cow::Borrowed("OpenCode"),
    sign_in: None,
    subscription_auth: None,
    #[cfg(feature = "grok")]
    plan_usage: None,
    sign_in_help: Cow::Borrowed("Configure a provider with `opencode auth login` in a terminal"),
    gateway_provider: Some("nexus"),
    meta: |_| json!({}),
    modes: Some(ModeMapping {
        native: agent_of,
        observed: |id| match id {
            Some("build") => Some(PermissionMode::Default),
            Some("plan") => Some(PermissionMode::Plan),
            _ => None,
        },
        requested: |mode, _| agent_of(mode),
        confirm_opening: false,
        accepts_unreported_opening: false,
        // Plan only always switches live: its agent changes nothing, whatever rules the session started with.
        at_start: |started, mode| mode != PermissionMode::Plan && rules(started) != rules(mode),
        opening_notice: |_| None,
    }),
    auto: None,
    reports_auto_offered: false,
    levels: Some(ThinkingLevels {
        option: "effort",
        value: |effort| match effort {
            Effort::Ultra => None,
            effort => Some(effort.as_str()),
        },
        unsupported: Cow::Borrowed("OpenCode takes only the reasoning levels its model lists."),
    }),
    tool_presentation: None,
    own_turn_quiet: Duration::from_secs(30),
};

/// The OpenCode agent a mode runs: its read-only `plan` agent for Plan only, else its default `build` agent.
fn agent_of(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Plan => Some("plan"),
        PermissionMode::Default | PermissionMode::AcceptEdits | PermissionMode::BypassPermissions => Some("build"),
        PermissionMode::Auto => None,
    }
}

/// OpenCode's `permission` rules for a mode: what it asks before. Plan only keeps Ask first's rules, since its agent
/// changes nothing. OpenCode asks before `.env` files whatever these say.
fn rules(mode: PermissionMode) -> [(&'static str, &'static str); 4] {
    let (edit, rest) = match mode {
        PermissionMode::Default | PermissionMode::Plan | PermissionMode::Auto => ("ask", "ask"),
        PermissionMode::AcceptEdits => ("allow", "ask"),
        PermissionMode::BypassPermissions => ("allow", "allow"),
    };
    [
        ("edit", edit),
        ("bash", rest),
        ("webfetch", rest),
        ("external_directory", rest),
    ]
}

/// The config `mode` adds for OpenCode: its permission rules and the agent it opens on.
#[cfg(feature = "opencode")]
fn mode_config(mode: PermissionMode) -> Map<String, Value> {
    let permission: Map<String, Value> = rules(mode)
        .into_iter()
        .map(|(tool, effect)| (tool.to_owned(), Value::String(effect.to_owned())))
        .collect();
    let mut config = Map::new();
    config.insert("permission".into(), Value::Object(permission));
    if let Some(agent) = agent_of(mode) {
        config.insert("default_agent".into(), Value::String(agent.into()));
    }
    config
}

/// Puts `mode`'s config into the launch's `OPENCODE_CONFIG_CONTENT`, keeping what the launch already put there (Gateway's
/// provider). OpenCode merges it over the person's own config, so its rules win over theirs for these tools.
#[cfg(feature = "opencode")]
pub fn with_mode(env: &mut HashMap<String, String>, mode: PermissionMode) {
    let mut config = env
        .get(CONFIG_VAR)
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    config.extend(mode_config(mode));
    env.insert(CONFIG_VAR.into(), Value::Object(config).to_string());
}

impl Harness for Opencode {
    fn args(&self, _start: &Start, _run: &RunFacts) -> Vec<String> {
        vec!["acp".into()]
    }

    fn protocol(&self, start: &Start) -> Box<dyn Protocol> {
        Box::new(Driver::new(start, ACP_PROFILE))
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
            compact_instructions_refusal: Some("OpenCode does not offer compaction in Nexus."),
            live_rename: false,
            reads_account: false,
            discovers_skills: false,
            effort_selection: true,
            cursor_starts_turn: false,
            local_only: false,
            deny_reason_as_message: false,
            steers_mid_turn: false,
        }
    }

    fn task_control_hints(&self) -> TaskControlHints {
        TaskControlHints {
            update_to_stop: "OpenCode does not offer task stop in Nexus.",
            cannot_background: "OpenCode does not offer background controls in Nexus.",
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

    /// None: each model lists its own levels, which the picker reads from the model list.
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
        "agent_spawn.opencode"
    }

    fn native_model(&self, id: &str) -> String {
        id.to_owned()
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
        let mut settings: Vec<(&'static str, String)> = rules(mode)
            .into_iter()
            .map(|(tool, effect)| (tool, effect.to_owned()))
            .collect();
        if let Some(agent) = agent_of(mode) {
            settings.push(("default_agent", agent.to_owned()));
        }
        ModeSettings(settings)
    }

    fn offered_modes(&self) -> &'static [PermissionMode] {
        &MODES
    }

    fn mode_change_requires_restart(&self, _current: PermissionMode, _next: PermissionMode) -> bool {
        false
    }

    fn default_mode(&self) -> PermissionMode {
        PermissionMode::Default
    }

    fn reads_plan_usage(&self) -> bool {
        false
    }

    fn reads_plan_on_demand(&self) -> bool {
        false
    }

    fn uses_plan_limits_for_launch(&self) -> bool {
        true
    }

    fn plan_reading_updates_login(&self) -> bool {
        true
    }

    fn plan_reading_matches_email(&self) -> bool {
        true
    }

    fn reports_plan_snapshots(&self) -> bool {
        false
    }

    fn offers_local_plan(&self) -> bool {
        false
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

    fn mcp_servers(&self, _servers: &[McpServer], _values: &Values) -> McpDelivery {
        McpDelivery::NotOffered
    }

    fn mcp_launcher(
        &self,
        _program: &str,
        _servers: &[McpServer],
        _values: &Values,
    ) -> Option<super::LauncherDelivery> {
        None
    }

    fn app_tools(&self) -> AppTools {
        AppTools::NotOffered
    }

    fn mcp_status(&self) -> McpStatus {
        McpStatus::RUNTIME
    }

    fn instructions(&self) -> Instructions {
        Instructions::OwnPrompt
    }

    fn accounts(&self) -> Option<AccountFolders> {
        None
    }

    fn plan_payer(&self) -> Option<&'static str> {
        None
    }

    fn revert_cursor(&self) -> RevertCursor {
        RevertCursor::NotOffered
    }

    fn launch_refusal(&self, _via: Via, _home: Option<&str>) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "opencode")]
    fn config(env: &HashMap<String, String>) -> Value {
        serde_json::from_str(env.get(CONFIG_VAR).expect("config")).expect("json")
    }

    #[cfg(feature = "opencode")]
    #[test]
    fn each_mode_sends_its_permission_rules_and_agent() {
        let mut env = HashMap::new();
        with_mode(&mut env, PermissionMode::Default);
        assert_eq!(
            config(&env),
            json!({
                "permission": {"edit": "ask", "bash": "ask", "webfetch": "ask", "external_directory": "ask"},
                "default_agent": "build",
            })
        );
        with_mode(&mut env, PermissionMode::AcceptEdits);
        assert_eq!(config(&env)["permission"]["edit"], "allow");
        assert_eq!(config(&env)["permission"]["bash"], "ask");
        with_mode(&mut env, PermissionMode::BypassPermissions);
        assert_eq!(
            config(&env)["permission"],
            json!({"edit": "allow", "bash": "allow", "webfetch": "allow", "external_directory": "allow"})
        );
        with_mode(&mut env, PermissionMode::Plan);
        assert_eq!(config(&env)["default_agent"], "plan");
        assert_eq!(config(&env)["permission"]["edit"], "ask");
    }

    #[cfg(feature = "opencode")]
    #[test]
    fn the_mode_keeps_the_gateway_provider_already_in_the_config() {
        let gateway = json!({"enabled_providers": ["nexus"], "model": "nexus/zai/glm-5.3", "provider": {"nexus": {}}});
        let mut env = HashMap::from([(CONFIG_VAR.to_string(), gateway.to_string())]);
        with_mode(&mut env, PermissionMode::AcceptEdits);
        let config = config(&env);
        assert_eq!(config["enabled_providers"], json!(["nexus"]));
        assert_eq!(config["model"], "nexus/zai/glm-5.3");
        assert_eq!(config["permission"]["edit"], "allow");
        // A config that is not a JSON object is replaced, not merged.
        let mut env = HashMap::from([(CONFIG_VAR.to_string(), "not json".to_string())]);
        with_mode(&mut env, PermissionMode::Default);
        assert_eq!(config_keys(&env), ["default_agent", "permission"]);
    }

    #[cfg(feature = "opencode")]
    fn config_keys(env: &HashMap<String, String>) -> Vec<String> {
        let mut keys: Vec<String> = config(env).as_object().expect("object").keys().cloned().collect();
        keys.sort();
        keys
    }

    #[test]
    fn plan_switches_live_and_the_rule_modes_need_a_new_start() {
        let modes = ACP_PROFILE.modes.expect("modes");
        assert_eq!((modes.requested)(PermissionMode::Plan, None), Some("plan"));
        assert_eq!((modes.requested)(PermissionMode::AcceptEdits, None), Some("build"));
        assert_eq!((modes.requested)(PermissionMode::Auto, None), None);
        assert!(!(modes.at_start)(PermissionMode::Default, PermissionMode::Plan));
        assert!(!(modes.at_start)(PermissionMode::Plan, PermissionMode::Default));
        assert!(!(modes.at_start)(PermissionMode::AcceptEdits, PermissionMode::Plan));
        assert!(!(modes.at_start)(
            PermissionMode::BypassPermissions,
            PermissionMode::Plan
        ));
        // Back from Plan only, the session runs the rules it started with: only its own mode is live.
        assert!(!(modes.at_start)(
            PermissionMode::AcceptEdits,
            PermissionMode::AcceptEdits
        ));
        assert!((modes.at_start)(PermissionMode::AcceptEdits, PermissionMode::Default));
        assert!((modes.at_start)(PermissionMode::Default, PermissionMode::AcceptEdits));
        assert!((modes.at_start)(
            PermissionMode::AcceptEdits,
            PermissionMode::BypassPermissions
        ));
    }

    #[test]
    fn reasoning_levels_are_opencodes_variant_ids() {
        let levels = ACP_PROFILE.levels.expect("levels");
        assert_eq!(levels.option, "effort");
        assert_eq!((levels.value)(Effort::Disabled), Some("none"));
        assert_eq!((levels.value)(Effort::Xhigh), Some("xhigh"));
        assert_eq!((levels.value)(Effort::Max), Some("max"));
        assert_eq!((levels.value)(Effort::Ultra), None);
    }
}
