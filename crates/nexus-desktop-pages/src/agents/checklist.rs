use nexus_client::agent_entries::Agent;
use nexus_client::agent_setup::SetupStep;

pub(super) fn detail(step: &SetupStep, agent: &str, browser_sign_in: bool) -> String {
    if step.id == "plan_login"
        && step.done.is_none()
        && let Some(agent) = Agent::parse(agent)
    {
        let command = agent.entry().sign_in.login_status;
        return format!("Run `{command}`. If it lists a sign-in, this step is done.");
    }
    let detail = if browser_sign_in {
        "Sign in using your browser."
    } else if step.done == Some(true) {
        "Done."
    } else if step.who == "admin" {
        "An owner or admin of your organization does this step."
    } else if step.done.is_none() {
        "Nexus cannot check this step. Skip it if you did it already."
    } else {
        "You do this step on this computer."
    };
    detail.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchecked_opencode_plan_login_names_its_check_command() {
        let mut step = SetupStep {
            id: "plan_login",
            who: "you",
            text: String::new(),
            command: None,
            done: None,
        };
        assert_eq!(
            detail(&step, "opencode", false),
            "Run `opencode auth list`. If it lists a sign-in, this step is done."
        );
        step.id = "install";
        assert_eq!(
            detail(&step, "opencode", false),
            "Nexus cannot check this step. Skip it if you did it already."
        );
    }
}
