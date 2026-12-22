use super::{ModelEffort, effort_after_model_change, tests::model};
use nexus_workbench::event::{Effort, SessionAgent};

#[test]
fn persistent_requires_a_codex_model_that_lists_it() {
    let models = [
        model("astra", &[Effort::Ultra, Effort::Persistent]),
        model("sol", &[Effort::High]),
    ];
    for selected in [None, Some("openai/astra")] {
        assert_eq!(
            super::options(SessionAgent::Codex, &models, selected),
            [(Effort::Ultra, "Ultra"), (Effort::Persistent, "Persistent")]
        );
    }
    for (agent, id) in [
        (SessionAgent::Codex, "sol"),
        (SessionAgent::Codex, "unknown"),
        (SessionAgent::Codex, "auto"),
        (SessionAgent::Claude, "astra"),
    ] {
        assert_eq!(
            effort_after_model_change(
                agent,
                &models,
                Some(id),
                ModelEffort::Unlinked(Some(Effort::Persistent))
            ),
            None
        );
    }
}

#[test]
fn keeps_a_level_the_new_model_offers() {
    let models = [model("reasoner", &[Effort::High])];
    assert_eq!(
        effort_after_model_change(
            SessionAgent::Codex,
            &models,
            Some("reasoner"),
            ModelEffort::Unlinked(Some(Effort::High))
        ),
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
            ModelEffort::Unlinked(Some(Effort::Xhigh)),
        ),
        None
    );
}

#[test]
fn an_unknown_model_uses_the_agents_usual_levels() {
    let models = [model("known", &[])];
    for (level, expected) in [(Effort::High, Some(Effort::High)), (Effort::Xhigh, None)] {
        assert_eq!(
            effort_after_model_change(
                SessionAgent::Antigravity,
                &models,
                Some("unknown"),
                ModelEffort::Unlinked(Some(level))
            ),
            expected
        );
    }
}

#[test]
fn an_unknown_claude_model_offers_low_through_max() {
    assert_eq!(
        super::options(SessionAgent::Claude, &[], Some("unknown")),
        [
            (Effort::Low, "Low"),
            (Effort::Medium, "Medium"),
            (Effort::High, "High"),
            (Effort::Xhigh, "XHigh"),
            (Effort::Max, "Max"),
        ]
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
fn opencode_checks_the_full_id_before_the_resolved_id_and_the_default() {
    let mut default = model("default", &[Effort::Low]);
    default.synthetic_default = true;
    default.resolved_id = Some("openai/gpt-5".into());
    let models = [
        model("github-copilot/gpt-5", &[Effort::High]),
        default,
        model("openai/gpt-5", &[Effort::Medium]),
    ];
    let options = |models: &[_], selected| super::options(SessionAgent::Opencode, models, selected);
    assert_eq!(options(&models, None), [(Effort::Low, "Low")]);
    assert_eq!(options(&models, Some("openai/gpt-5")), [(Effort::Medium, "Medium")]);
    assert_eq!(options(&models[..2], Some("openai/gpt-5")), [(Effort::Low, "Low")]);
    assert!(options(&models, Some("missing/gpt-5")).is_empty());
    assert!(options(&models[1..2], Some("missing/gpt-5")).is_empty());
}

#[test]
fn opencode_accepts_a_short_id_only_for_one_provider() {
    let options = |models: &[_], id| super::options(SessionAgent::Opencode, models, Some(id));
    let mut alias = model("default", &[Effort::Low]);
    alias.resolved_id = Some("openai/gpt-5".into());
    let models = [
        alias,
        model("openai/gpt-5", &[Effort::Low]),
        model("github-copilot/gpt-5", &[Effort::High]),
    ];
    for rows in [&models[..1], &models[1..2], &models[..2]] {
        assert_eq!(options(rows, "gpt-5"), [(Effort::Low, "Low")]);
    }
    assert!(options(&models, "gpt-5").is_empty());
    assert!(options(&models[1..], "gpt-5").is_empty());
    let mixed = [models[0].clone(), models[2].clone()];
    assert!(options(&mixed, "gpt-5").is_empty());
    let bare = [model("gpt-5", &[Effort::Low])];
    assert_eq!(options(&bare, "openai/gpt-5"), [(Effort::Low, "Low")]);
    assert!(options(&bare, "other/openai/gpt-5").is_empty());
    let mut alias = model("default", &[Effort::High]);
    alias.resolved_id = Some("gpt-5".into());
    assert_eq!(options(&[alias], "openai/gpt-5"), [(Effort::High, "High")]);
    let mut alias = model("gpt-5", &[Effort::High]);
    alias.resolved_id = Some("github-copilot/gpt-5".into());
    assert!(options(&[alias], "openai/gpt-5").is_empty());
}

#[test]
fn opencode_keeps_nested_ids_intact_except_for_the_gateway_prefix() {
    let options = |listed: &str, selected| {
        super::options(
            SessionAgent::Opencode,
            &[model(listed, &[Effort::High])],
            Some(selected),
        )
    };
    let gateway = "nexus/openai/gpt-5";
    let high = [(Effort::High, "High")];
    assert_eq!(options(gateway, "openai/gpt-5"), high);
    assert_eq!(options("openai/gpt-5", gateway), high);
    assert_eq!(options("other/openai/gpt-5", "other/openai/gpt-5"), high);
    assert!(options(gateway, "github-copilot/gpt-5").is_empty());
    assert!(options("other/openai/gpt-5", "openai/gpt-5").is_empty());
    assert!(options("other/openai/gpt-5", "other/github-copilot/gpt-5").is_empty());
    assert!(options("other/openai/gpt-5", "gpt-5").is_empty());
}

#[test]
fn auto_does_not_inherit_usual_levels() {
    for auto in ["auto", nexus_desktop_services::model::AUTO] {
        assert_eq!(
            effort_after_model_change(
                SessionAgent::Codex,
                &[],
                Some(auto),
                ModelEffort::Unlinked(Some(Effort::High))
            ),
            None
        );
    }
}

#[test]
fn a_linked_switch_uses_the_highest_supported_level_below_the_limit() {
    let models = [
        model("reasoner", &[Effort::Low, Effort::High, Effort::Ultra]),
        model("plain", &[]),
    ];
    let picked = ModelEffort::Linked(Some(Effort::Xhigh));
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("reasoner"), picked),
        Some(Effort::High)
    );
    assert_eq!(
        effort_after_model_change(SessionAgent::Codex, &models, Some("plain"), picked),
        None
    );
}
