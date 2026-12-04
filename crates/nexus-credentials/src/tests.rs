use std::fmt::Write as _;

use super::*;

#[test]
fn kind_ids_round_trip() {
    for kind in Kind::ALL {
        assert_eq!(Kind::parse(kind.as_str()), Some(kind));
    }
    for unknown in ["", "unknown", "plan-sign-in-openai", "MachineKey"] {
        assert_eq!(Kind::parse(unknown), None);
    }
}

#[test]
fn credential_kind_trait_has_no_default_bodies() {
    let source = include_str!("lib.rs");
    let (_, source) = source
        .split_once("pub trait CredentialKind: Sync {")
        .expect("trait declaration");
    let (body, _) = source.split_once("\n}\n").expect("trait end");
    assert!(
        !body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .any(|line| line.contains('{'))
    );
    assert_eq!(
        body.lines().filter(|line| line.trim_start().starts_with("fn ")).count(),
        5
    );
}

#[test]
fn anthropic_setup_token_is_kept_in_the_device_keychain() {
    let plan = Kind::PlanSignIn(Provider::Anthropic).definition();
    assert_eq!(
        plan.custody(),
        Custody::DeviceOnly {
            keychain_account: "cloud-claude"
        }
    );
    assert_eq!(
        plan.terms(),
        Some("https://code.claude.com/docs/en/legal-and-compliance")
    );
    let shape = plan.shape().expect("setup token format");
    assert!(shape("sk-ant-oat01-abcdefghijklmnopqrstuvwxyz_-0123"));
    assert!(!shape("sk-ant-oat01-short"));
}

#[test]
fn both_kinds_use_the_same_model_slots() {
    let slots = |kind: Kind, expected| {
        kind.definition()
            .deliveries()
            .iter()
            .filter_map(|&(holder, delivery)| {
                if let Delivery::ModelSlot { name, token } = delivery {
                    assert_eq!(token, expected);
                    Some((holder, name))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let session = slots(Kind::AgentSession, ModelToken::Session);
    assert_eq!(session.len(), 3);
    assert_eq!(slots(Kind::MachineKey, ModelToken::MachineFallback), session);
}

#[test]
fn guide_lists_every_hand_out() {
    let (_, guide) = include_str!("../ADDING-CREDENTIALS.md")
        .split_once("<!-- hand-outs:start -->\n")
        .expect("hand-outs start");
    let (guide, _) = guide.split_once("<!-- hand-outs:end -->").expect("hand-outs end");
    let mut listed = String::new();
    for kind in Kind::ALL {
        writeln!(listed, "- `{}`", kind.as_str()).expect("write kind");
        for &(holder, delivery) in kind.definition().deliveries() {
            writeln!(listed, "  - {holder:?}: {}", describe(delivery)).expect("write delivery");
        }
    }
    assert_eq!(listed, guide);
}

fn describe(delivery: Delivery) -> String {
    match delivery {
        Delivery::Env(name) => format!("env `{name}`"),
        Delivery::ModelSlot { name, token } => {
            let role = match token {
                ModelToken::Session => "session token",
                ModelToken::MachineFallback => "machine fallback",
            };
            format!("model slot `{name}` ({role})")
        }
        Delivery::File {
            path,
            mode,
            pointer_env,
        } => {
            let mut text = format!("file `{path}` ({mode:04o})");
            if let Some(name) = pointer_env {
                write!(text, ", pointed to by `{name}`").expect("write pointer");
            }
            text
        }
        Delivery::Memory => "memory".into(),
        Delivery::GitHeader => "git header".into(),
        Delivery::Header(name) => format!("header `{name}`"),
        Delivery::Keychain(account) => format!("keychain `{account}`"),
        Delivery::GhLogin => "GitHub CLI login".into(),
        Delivery::Provision => "provisioning request".into(),
        Delivery::SocketHello => "host socket hello".into(),
    }
}
