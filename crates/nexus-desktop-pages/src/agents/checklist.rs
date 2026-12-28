use nexus_client::agent_entries::Agent;
use nexus_client::agent_setup::SetupStep;

pub(super) fn shows_one_step(agent: &str) -> bool {
    Agent::parse(agent) == Some(Agent::Opencode)
}

pub(super) fn next_step(steps: &[SetupStep]) -> Option<&SetupStep> {
    steps.iter().find(|step| step.done != Some(true))
}

pub(super) fn opencode_title(step: &SetupStep) -> String {
    let entry = Agent::Opencode.entry();
    let (name, plan) = (entry.identity.name, entry.identity.plan);
    match step.id {
        "install" => format!("Install {name}"),
        "plan_login" if step.done.is_none() => format!("Check your {name} sign-in"),
        "plan_login" => format!("Sign {name} in to your {plan} plan (once, on this machine)"),
        "plan_relogin" => format!("Switch {name} to your {plan} plan"),
        _ => step.text.clone(),
    }
}

pub(super) fn opencode_commands(step: &SetupStep) -> Vec<(&'static str, &'static str)> {
    let s = &Agent::Opencode.entry().sign_in;
    let check = ("Check sign-in", s.login_status);
    match step.id {
        "install" => vec![("Install", Agent::Opencode.copy_install_command())],
        "plan_login" if step.done.is_none() => vec![check, ("Sign in if needed", s.login)],
        "plan_login" => vec![("Sign in", s.login), check],
        "plan_relogin" => vec![("Sign out", s.logout), ("Sign in", s.login), check],
        _ => Vec::new(),
    }
}

pub(super) fn detail(step: &SetupStep, agent: &str, browser_sign_in: bool) -> String {
    let detail = if browser_sign_in {
        "Sign in using your browser."
    } else if step.id == "plan_login" && step.done.is_none() && Agent::parse(agent) == Some(Agent::Opencode) {
        "Nexus cannot check this sign-in. Check it in a terminal. Sign in only if needed."
    } else if step.done == Some(true) {
        "Done."
    } else if step.id == "plan_relogin" && Agent::parse(agent) == Some(Agent::Opencode) {
        let plan = Agent::Opencode.entry().identity.plan;
        return format!("This bills the API, not your {plan} plan. Sign out, then sign in with your {plan} account.");
    } else if step.who == "admin" {
        "An owner or admin of your organization does this step."
    } else if step.id == "route_unsupported" {
        "This route is unavailable, so this step stays open."
    } else if step.done.is_none() {
        "Nexus cannot check this step, so it stays open here even after you do it."
    } else {
        "You do this step on this computer."
    };
    detail.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unchecked_plan_step() -> SetupStep {
        SetupStep {
            id: "plan_login",
            who: "you",
            text: String::new(),
            command: None,
            done: None,
        }
    }

    #[test]
    fn unchecked_claude_plan_login_keeps_the_browser_note() {
        assert_eq!(
            detail(&unchecked_plan_step(), "claude", true),
            "Sign in using your browser."
        );
    }

    #[test]
    fn unchecked_antigravity_plan_login_keeps_the_manual_note() {
        assert_eq!(
            detail(&unchecked_plan_step(), "antigravity", false),
            "Nexus cannot check this step, so it stays open here even after you do it."
        );
    }

    #[test]
    fn an_unchecked_step_offers_no_skip_because_the_page_has_none() {
        let text = detail(&unchecked_plan_step(), "antigravity", false);
        assert!(!text.contains("Skip"), "{text}");
    }

    #[test]
    fn unchecked_opencode_title_asks_for_a_check_first() {
        assert_eq!(opencode_title(&unchecked_plan_step()), "Check your OpenCode sign-in");
    }

    #[test]
    fn unchecked_opencode_plan_login_keeps_manual_command_out_of_the_detail() {
        let mut step = unchecked_plan_step();
        assert_eq!(
            detail(&step, "opencode", false),
            "Nexus cannot check this sign-in. Check it in a terminal. Sign in only if needed."
        );
        step.id = "plan_relogin";
        step.done = Some(false);
        assert_eq!(
            detail(&step, "opencode", false),
            "This bills the API, not your configured provider plan. Sign out, then sign in with your configured provider account."
        );
        step.id = "install";
        step.done = None;
        assert_eq!(
            detail(&step, "opencode", false),
            "Nexus cannot check this step, so it stays open here even after you do it."
        );
    }
}
