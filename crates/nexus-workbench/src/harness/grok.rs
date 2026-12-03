//! Grok sessions use the shared ACP protocol on the person's Grok plan.
//! The reasoning level is Grok's `reasoning_effort` option. The session sets it as it opens, and again when it changes.

use std::borrow::Cow;
use std::time::Duration;

use nexus_agents::{AgentT, Grok};
use serde_json::{Value, json};

use super::{
    AccountFolders, AppTools, Harness, Instructions, LinkedPolicy, McpDelivery, McpStatus, ModeSettings, PlanDepth,
    PlanFuture, PlanProbe, PlanSeen, RevertCursor, RunFacts, SessionFeatures, TaskControlHints, effort_under,
};
use crate::acp::{Driver, ModeMapping, Profile, ThinkingLevels};
use crate::driver::{Protocol, Start};
use crate::event::{AgentCapabilities, Effort, PermissionMode, Via};
use crate::mcp_servers::{McpServer, Values};

pub(crate) const AUTH: crate::acp::SubscriptionAuth = crate::acp::SubscriptionAuth {
    required: "grok.com",
    optional: &["cached_token"],
};

pub(crate) fn stdio_args() -> Vec<String> {
    vec!["agent".into(), "--no-leader".into(), "stdio".into()]
}

pub(crate) const ACP_PROFILE: Profile = Profile {
    name: Cow::Borrowed("Grok"),
    sign_in: None,
    subscription_auth: Some(AUTH),
    #[cfg(feature = "grok")]
    plan_usage: Some(crate::plans::grok::from_acp),
    sign_in_help: Cow::Borrowed("Run `grok login` in a terminal"),
    gateway_provider: None,
    meta: |mode| match auto_setting(mode) {
        Some((key, enabled)) => json!({key: enabled}),
        None => json!({}),
    },
    modes: Some(ModeMapping {
        native: mode_id,
        observed: |id| match id {
            Some("ask" | "default") => Some(PermissionMode::Default),
            Some("plan") => Some(PermissionMode::Plan),
            _ => None,
        },
        requested: |mode, _| mode_id(mode),
        at_start: mode_requires_restart,
        opening_notice: |mode| {
            auto_setting(mode).map(|_| {
                "Grok's Auto-review decides which commands run without asking. If Auto-review is off, Grok asks first. \
                 To enable it, set `enabled = true` under `[auto_mode]` in `~/.grok/config.toml`."
            })
        },
        confirm_opening: true,
        accepts_unreported_opening: true,
    }),
    auto: None,
    reports_auto_offered: false,
    levels: Some(ThinkingLevels {
        option: "reasoning_effort",
        value: reasoning_effort,
        unsupported: Cow::Borrowed("Grok takes only the reasoning levels its model lists."),
    }),
    tool_presentation: None,
    own_turn_quiet: Duration::from_secs(30),
};

/// Auto uses Grok's base `ask` mode. Confirming `ask` leaves the opening Auto-review setting in effect.
fn mode_id(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Default | PermissionMode::Auto => Some("ask"),
        PermissionMode::Plan => Some("plan"),
        _ => None,
    }
}

/// Grok reads this flag when it opens a session. Changing the base mode cannot turn Auto-review on or off.
fn auto_setting(mode: PermissionMode) -> Option<(&'static str, bool)> {
    (mode == PermissionMode::Auto).then_some(("autoMode", true))
}

fn mode_requires_restart(started: PermissionMode, mode: PermissionMode) -> bool {
    auto_setting(started) != auto_setting(mode)
}

/// The `reasoning_effort` value Grok sets for a level.
/// Its models list low, medium and high, and some list xhigh. Grok has no max, ultra, minimal or none.
fn reasoning_effort(effort: Effort) -> Option<&'static str> {
    match effort {
        Effort::Low => Some("low"),
        Effort::Medium => Some("medium"),
        Effort::High => Some("high"),
        Effort::Xhigh => Some("xhigh"),
        _ => None,
    }
}

impl Harness for Grok {
    fn args(&self, _start: &Start, _run: &RunFacts) -> Vec<String> {
        stdio_args()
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
            compact_instructions_refusal: Some("Grok does not offer compaction in Nexus."),
            live_rename: false,
            reads_account: false,
            discovers_skills: false,
            effort_selection: true,
            cursor_starts_turn: false,
            local_only: true,
            deny_reason_as_message: true,
            steers_mid_turn: false,
        }
    }

    fn task_control_hints(&self) -> TaskControlHints {
        TaskControlHints {
            update_to_stop: "Grok does not offer task stop in Nexus.",
            cannot_background: "Grok does not offer background controls in Nexus.",
        }
    }

    fn linked_policy(&self) -> LinkedPolicy {
        LinkedPolicy {
            owes_turn_after_task: false,
            children_ready_to_count: false,
        }
    }

    /// Grok's levels run from low to xhigh ([`reasoning_effort`]). A ceiling below them (`none` or `minimal`) becomes
    /// low: no listed model takes anything lower. A ceiling above them (`max` or `ultra`) becomes xhigh, the highest
    /// level Grok sets, so a child never asks for a level Grok refuses.
    fn child_effort(&self, effort: Option<Effort>, ceiling: Option<Effort>) -> Option<Effort> {
        let ceiling = match ceiling {
            Some(Effort::Disabled | Effort::Minimal) => Some(Effort::Low),
            Some(Effort::Max | Effort::Ultra) => Some(Effort::Xhigh),
            ceiling => ceiling,
        };
        effort_under(effort, ceiling)
    }

    /// Offered when the model's own list is unknown: low, medium and high, the levels every listed Grok model takes.
    /// Only some models take xhigh.
    fn usual_efforts(&self) -> &'static [Effort] {
        &[Effort::Low, Effort::Medium, Effort::High]
    }

    fn label(&self) -> &'static str {
        self.entry().identity.name
    }

    fn log_title(&self) -> &'static str {
        self.label()
    }

    fn fault_component(&self) -> &'static str {
        "agent_spawn.grok"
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
        ModeSettings(
            mode_id(mode)
                .map(|id| ("modeId", id.to_owned()))
                .into_iter()
                .chain(auto_setting(mode).map(|(key, value)| (key, value.to_string())))
                .collect(),
        )
    }

    fn offered_modes(&self) -> &'static [PermissionMode] {
        &[PermissionMode::Default, PermissionMode::Plan, PermissionMode::Auto]
    }

    fn default_mode(&self) -> PermissionMode {
        PermissionMode::Default
    }

    fn mode_change_requires_restart(&self, current: PermissionMode, next: PermissionMode) -> bool {
        mode_requires_restart(current, next)
    }

    fn reads_plan_usage(&self) -> bool {
        cfg!(feature = "grok")
    }

    fn reads_plan_on_demand(&self) -> bool {
        true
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
        true
    }

    fn offers_local_plan(&self) -> bool {
        true
    }

    fn read_plan(&self, probe: PlanProbe, depth: PlanDepth) -> Option<PlanFuture> {
        #[cfg(feature = "grok")]
        match depth {
            PlanDepth::Limits => Some(Box::pin(crate::plans::grok::read_live(probe))),
            PlanDepth::CachedOnly => Some(Box::pin(crate::plans::grok::read(probe.env))),
            PlanDepth::TierOnly => None,
        }
        #[cfg(not(feature = "grok"))]
        {
            let _ = (probe, depth);
            None
        }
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
mod tests {
    use super::*;
    use crate::harness::Harness;

    #[test]
    fn reasoning_levels_are_groks_reasoning_effort() {
        let levels = ACP_PROFILE.levels.expect("levels");
        assert_eq!(levels.option, "reasoning_effort");
        assert_eq!((levels.value)(Effort::Low), Some("low"));
        assert_eq!((levels.value)(Effort::Medium), Some("medium"));
        assert_eq!((levels.value)(Effort::High), Some("high"));
        assert_eq!((levels.value)(Effort::Xhigh), Some("xhigh"));
        assert_eq!((levels.value)(Effort::Max), None);
        assert_eq!((levels.value)(Effort::Ultra), None);
        assert_eq!((levels.value)(Effort::Disabled), None);
        assert_eq!((levels.value)(Effort::Minimal), None);
        assert!(nexus_agents::Grok.session_features().effort_selection);
        assert_eq!(
            nexus_agents::Grok.usual_efforts(),
            &[Effort::Low, Effort::Medium, Effort::High]
        );
    }

    #[test]
    fn a_child_stays_inside_low_through_xhigh() {
        let grok = nexus_agents::Grok;
        assert_eq!(grok.child_effort(None, Some(Effort::Disabled)), Some(Effort::Low));
        assert_eq!(grok.child_effort(None, Some(Effort::Minimal)), Some(Effort::Low));
        assert_eq!(
            grok.child_effort(Some(Effort::High), Some(Effort::Minimal)),
            Some(Effort::Low)
        );
        assert_eq!(
            grok.child_effort(Some(Effort::High), Some(Effort::Medium)),
            Some(Effort::Medium)
        );
        assert_eq!(
            grok.child_effort(Some(Effort::Low), Some(Effort::High)),
            Some(Effort::Low)
        );
        assert_eq!(grok.child_effort(None, Some(Effort::Medium)), Some(Effort::Medium));
        assert_eq!(grok.child_effort(None, Some(Effort::Max)), Some(Effort::Xhigh));
        assert_eq!(grok.child_effort(None, Some(Effort::Ultra)), Some(Effort::Xhigh));
        assert_eq!(
            grok.child_effort(Some(Effort::High), Some(Effort::Max)),
            Some(Effort::High)
        );
        assert_eq!(
            grok.child_effort(Some(Effort::Xhigh), Some(Effort::Ultra)),
            Some(Effort::Xhigh)
        );
        assert_eq!(grok.child_effort(None, None), None);
        assert_eq!(grok.child_effort(Some(Effort::Low), None), Some(Effort::Low));
        assert_eq!(grok.child_effort(Some(Effort::Medium), None), Some(Effort::Medium));
        assert_eq!(grok.child_effort(Some(Effort::High), None), None);
    }
}
