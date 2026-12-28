use nexus_desktop_core::settings::Settings;
use nexus_workbench::agent_login::{Way, way};
use nexus_workbench::event::SessionAgent;

use super::Mode;
use super::{AgentUi, ServerSetup};

/// OpenAI's Codex.
pub(super) struct Codex;

impl Codex {
    fn way(&self) -> Way {
        way(SessionAgent::Codex).expect("Nexus keeps its accounts")
    }
}

impl AgentUi for Codex {
    fn settings_anchor(&self) -> &'static str {
        "agent-codex"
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

    fn plan_usage_details(
        &self,
        _plan: &nexus_workbench::plans::PlanUsage,
        _now: i64,
    ) -> Option<super::PlanUsageDetails> {
        None
    }

    fn short_name(&self) -> &'static str {
        "Codex"
    }

    fn interrupt_title(&self) -> &'static str {
        "Stop this turn (Esc). Codex may stop its sub-agents too."
    }

    fn plan_usage_help(&self) -> Option<&'static str> {
        None
    }

    fn sign_in_hint(&self) -> &'static str {
        "Sign in with ChatGPT, not an API key."
    }

    /// Its terminal sign-in asks how to sign in, so the card says which to pick.
    fn hint_in_terminal(&self) -> bool {
        true
    }

    /// Codex names only the tier (`plus`), shown as `ChatGPT Plus`.
    fn plan_name(&self, plan: Option<&str>) -> String {
        match plan.filter(|tier| !tier.is_empty()) {
            Some(tier) => format!("ChatGPT {}", super::tier_name(tier)),
            None => "ChatGPT".into(),
        }
    }

    fn chosen_account(&self, settings: &Settings) -> Option<String> {
        settings.codex_account.clone()
    }

    fn choose_account(&self, settings: &mut Settings, account: Option<String>) -> Result<(), String> {
        settings.codex_account = account;
        Ok(())
    }

    /// Off unless Settings turned it on.
    fn switches_accounts(&self, settings: &Settings) -> bool {
        settings.rotate_codex_accounts.unwrap_or(false)
    }

    fn set_switches_accounts(&self, settings: &mut Settings, on: bool) {
        settings.rotate_codex_accounts = Some(on);
    }

    fn sign_out_args(&self) -> Option<&'static [&'static str]> {
        Some(self.way().sign_out)
    }

    fn banks_resets(&self) -> bool {
        self.way().banks_resets
    }

    fn login_args(&self, email: Option<&str>, mode: Mode) -> Result<Vec<String>, String> {
        Ok((self.way().args)(email, mode))
    }

    fn device_code(&self) -> bool {
        self.way().device_code
    }

    fn pastes_code(&self) -> bool {
        self.way().pastes_code
    }

    fn plan_needs_tier(&self) -> bool {
        self.way().needs_tier
    }

    fn extra_account_starts(&self) -> bool {
        false
    }

    fn windows_plan_note(&self) -> Option<&'static str> {
        None
    }

    fn signs_in_itself(&self, _api_key: bool, _name: &str, _plan: &str) -> Option<(String, String)> {
        None
    }

    fn server_setup(&self, ssh: &str) -> Option<ServerSetup> {
        let commands = nexus_desktop_ui::machine_view::server_commands(ssh);
        Some(ServerSetup {
            install: commands.codex_install,
            login: commands.codex_login,
            how: "To use your ChatGPT plan there, run this and follow its link:",
        })
    }
}
