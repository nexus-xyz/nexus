use nexus_client::agent_entries::Agent;
use nexus_desktop_core::settings::Settings;

use super::{AgentUi, Mode, PlanUsageDetails, ServerSetup};

pub(super) struct Muse;

impl AgentUi for Muse {
    fn brand_slug(&self) -> &'static str {
        "meta"
    }

    fn settings_anchor(&self) -> &'static str {
        "agent-muse"
    }

    fn plan_usage_section_title(&self) -> Option<&'static str> {
        None
    }

    fn plan_usage_starts_open(&self) -> bool {
        false
    }

    fn plan_sign_in_note(&self) -> Option<&'static str> {
        None
    }

    fn plan_usage_details(&self, _plan: &nexus_workbench::plans::PlanUsage, _now: i64) -> Option<PlanUsageDetails> {
        None
    }

    fn short_name(&self) -> &'static str {
        Agent::Muse.entry().identity.name
    }

    fn interrupt_title(&self) -> &'static str {
        "Stop this turn (Esc). The sub-agents it started may stop too."
    }

    fn plan_usage_help(&self) -> Option<&'static str> {
        Some("Check usage with Meta for the `muse` CLI.")
    }

    fn sign_in_hint(&self) -> &'static str {
        Agent::Muse.entry().sign_in.login
    }

    fn hint_in_terminal(&self) -> bool {
        true
    }

    fn plan_name(&self, plan: Option<&str>) -> String {
        plan.unwrap_or(Agent::Muse.entry().identity.plan).into()
    }

    fn chosen_account(&self, _settings: &Settings) -> Option<String> {
        None
    }

    fn choose_account(&self, _settings: &mut Settings, _account: Option<String>) -> Result<(), String> {
        Err(format!("{} uses its own sign-in.", self.short_name()))
    }

    fn switches_accounts(&self, _settings: &Settings) -> bool {
        false
    }

    fn set_switches_accounts(&self, _settings: &mut Settings, _on: bool) {}

    fn sign_out_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn banks_resets(&self) -> bool {
        false
    }

    fn login_args(&self, _email: Option<&str>, _mode: Mode) -> Result<Vec<String>, String> {
        Err(format!("Run `{}` in your terminal.", self.sign_in_hint()))
    }

    fn device_code(&self) -> bool {
        false
    }

    fn pastes_code(&self) -> bool {
        false
    }

    fn plan_needs_tier(&self) -> bool {
        false
    }

    fn extra_account_starts(&self) -> bool {
        false
    }

    fn windows_plan_note(&self) -> Option<&'static str> {
        None
    }

    fn signs_in_itself(&self, api_key: bool, _name: &str, _plan: &str) -> Option<(String, String)> {
        if api_key {
            let sign_in = &Agent::Muse.entry().sign_in;
            return Some((
                "Muse Code has a saved API key".into(),
                format!(
                    "Muse Code bills runs to the saved key. Run `{}`, then `{}` to use your subscription.",
                    sign_in.logout, sign_in.login
                ),
            ));
        }
        Some((
            format!("Sign in to {}", self.short_name()),
            format!("Run `{}` in your terminal.", self.sign_in_hint()),
        ))
    }

    fn server_setup(&self, _ssh: &str) -> Option<ServerSetup> {
        None
    }
}
