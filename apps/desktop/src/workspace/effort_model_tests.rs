use super::{effort_after_model_change, tests::model};
use nexus_workbench::event::{Effort, SessionAgent};

#[test]
fn keeps_a_level_the_new_model_offers() {
    let models = [model("reasoner", &[Effort::High])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), Some(Effort::High), None),
        Some(Effort::High)
    );
}

#[test]
fn drops_a_level_the_new_model_omits() {
    let models = [model("reasoner", &[Effort::Low, Effort::Medium, Effort::High])];
    assert_eq!(
        effort_after_model_change(
            SessionAgent::Codex,
            &models,
            Some("reasoner"),
            Some(Effort::Xhigh),
            None
        ),
        None
    );
}

#[test]
fn drops_effort_when_the_model_has_no_levels() {
    let models = [model("plain", &[])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("plain"), Some(Effort::High), None),
        None
    );
}

#[test]
fn an_unknown_model_uses_the_agents_usual_levels() {
    let models = [model("known", &[])];
    for (level, expected) in [(Effort::High, Some(Effort::High)), (Effort::Xhigh, None)] {
        assert_eq!(
            effort_after_model_change(SessionAgent::Antigravity, &models, Some("unknown"), Some(level), None),
            expected
        );
    }
}

#[test]
fn default_stays_default_even_when_the_model_offers_levels() {
    let models = [model("reasoner", &[Effort::High])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), None, None),
        None
    );
}

#[test]
fn model_ids_with_the_same_leaf_keep_their_own_levels() {
    let models = [
        model("github-copilot/gpt-5", &[Effort::High]),
        model("openai/gpt-5", &[Effort::Xhigh]),
    ];
    assert_eq!(
        super::options(SessionAgent::Opencode, &models, Some("openai/gpt-5")),
        [(Effort::Xhigh, "XHigh")]
    );
}

#[test]
fn auto_does_not_inherit_usual_levels() {
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &[], Some("auto"), Some(Effort::High), None),
        None
    );
}

#[test]
fn a_linked_switch_uses_the_highest_supported_level_below_the_limit() {
    let models = [
        model("reasoner", &[Effort::Low, Effort::High, Effort::Ultra]),
        model("plain", &[]),
    ];
    let picked = Some(Effort::Xhigh);
    let limit = Some(Effort::Xhigh);
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), picked, limit),
        Some(Effort::High)
    );
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("plain"), picked, limit),
        None
    );
}
