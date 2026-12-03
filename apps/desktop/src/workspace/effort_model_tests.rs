use super::{effort_after_model_change, tests::model};
use nexus_workbench::event::{Effort, SessionAgent};

#[test]
fn keeps_a_level_the_new_model_offers() {
    let models = [model("reasoner", &[Effort::High])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), Some(Effort::High)),
        Some(Effort::High)
    );
}

#[test]
fn drops_a_level_the_new_model_omits() {
    let models = [model("reasoner", &[Effort::Low, Effort::Medium, Effort::High])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), Some(Effort::Xhigh)),
        None
    );
}

#[test]
fn drops_effort_when_the_model_has_no_levels() {
    let models = [model("plain", &[])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("plain"), Some(Effort::High)),
        None
    );
}

#[test]
fn an_unknown_model_uses_the_agents_usual_levels() {
    let models = [model("known", &[])];
    for (level, expected) in [(Effort::High, Some(Effort::High)), (Effort::Xhigh, None)] {
        assert_eq!(
            effort_after_model_change(SessionAgent::Antigravity, &models, Some("unknown"), Some(level)),
            expected
        );
    }
}

#[test]
fn default_stays_default_even_when_the_model_offers_levels() {
    let models = [model("reasoner", &[Effort::High])];
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), None),
        None
    );
}
