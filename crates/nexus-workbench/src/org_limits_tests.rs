use super::*;
use PermissionMode::{AcceptEdits, Auto, BypassPermissions, Default as Ask, Plan};

const MODES: [PermissionMode; 5] = [Plan, Ask, AcceptEdits, Auto, BypassPermissions];

fn up_to(mode: PermissionMode) -> OrgLimits {
    OrgLimits { max_mode: Some(mode) }
}

#[test]
fn no_limit_refuses_and_lowers_nothing() {
    for mode in MODES {
        assert_eq!(OrgLimits::default().mode_refusal(mode), None);
        for agent in SessionAgent::ALL {
            assert_eq!(OrgLimits::default().lowered(agent, mode), Ok(mode));
        }
    }
}

/// For every limit, mode and agent: a mode is refused exactly when it is above the limit, and what `lowered` gives is
/// never above it, is one the agent offers when it changed anything, and leaves an allowed mode alone.
#[test]
fn a_mode_is_refused_or_lowered_exactly_when_it_is_above_the_limit() {
    for max in MODES {
        for mode in MODES {
            let above = mode.rank() > max.rank();
            assert_eq!(up_to(max).mode_refusal(mode).is_some(), above, "{mode:?} under {max:?}");
            for agent in SessionAgent::ALL {
                match up_to(max).lowered(agent, mode) {
                    Ok(kept) if !above => assert_eq!(kept, mode),
                    Ok(lower) => {
                        assert!(
                            lower.rank() <= max.rank(),
                            "{agent:?}: {mode:?} under {max:?} gave {lower:?}"
                        );
                        assert!(driver::modes_within(agent, max).contains(&lower));
                    }
                    Err(_) => assert!(above && driver::modes_within(agent, max).is_empty()),
                }
            }
        }
    }
}

#[test]
fn two_limits_hold_as_the_lower_one() {
    for one in MODES {
        assert_eq!(up_to(one).and(OrgLimits::default()), up_to(one));
        assert_eq!(OrgLimits::default().and(up_to(one)), up_to(one));
        assert_eq!(up_to(one).and(OrgLimits::STRICTEST), OrgLimits::STRICTEST);
        for two in MODES {
            assert_eq!(up_to(one).and(up_to(two)), up_to(one.lower(two)));
        }
    }
}

#[test]
fn the_refusal_names_both_modes_as_the_app_does() {
    let said = up_to(Ask).mode_refusal(BypassPermissions).expect("refused");
    assert!(
        said.contains("up to Ask first") && said.contains("Full access"),
        "{said}"
    );
}

#[test]
fn an_agent_with_its_own_settings_runs_only_without_a_limit() {
    assert!(up_to(Auto).agent_refusal(SessionAgent::Acp).is_some());
    assert_eq!(up_to(BypassPermissions).agent_refusal(SessionAgent::Acp), None);
    assert_eq!(OrgLimits::default().agent_refusal(SessionAgent::Acp), None);
    assert_eq!(up_to(Plan).agent_refusal(SessionAgent::Claude), None);
}

/// Fails closed: whatever is in a file that is there, it gives its limit or Plan only with a reason, never no limit by
/// mistake.
#[test]
fn a_managed_file_gives_its_limit_or_the_strictest() {
    let dir = std::env::temp_dir().join(format!("nexus-org-limits-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("managed.json");
    assert_eq!(
        OrgLimits::from_managed_file(&path),
        (OrgLimits::default(), None),
        "no file"
    );
    let read = |text: &str| {
        std::fs::write(&path, text).expect("the file");
        OrgLimits::from_managed_file(&path)
    };
    for mode in MODES {
        let text = format!(r#"{{"org":"acme","maxPermissionMode":"{}"}}"#, mode.as_str());
        assert_eq!(read(&text), (up_to(mode), None));
    }
    for unset in [r#"{"org":"acme"}"#, r#"{"maxPermissionMode":null}"#] {
        assert_eq!(read(unset), (OrgLimits::default(), None), "{unset}");
    }
    for broken in [
        "",
        "{",
        r#"{"maxPermissionMode":"ask"}"#,
        r#"{"maxPermissionMode":""}"#,
        r#"{"maxPermissionMode":1}"#,
        r#"{"maxPermissionMode":["plan"]}"#,
    ] {
        let (limits, error) = read(broken);
        assert_eq!(limits, OrgLimits::STRICTEST, "{broken}");
        assert!(error.is_some_and(|why| why.contains("Plan only")), "{broken}");
    }
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("a folder in its place");
    assert_eq!(
        OrgLimits::from_managed_file(&path).0,
        OrgLimits::STRICTEST,
        "unreadable"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
