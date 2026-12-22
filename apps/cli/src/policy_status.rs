//! `nexus policy status`: the limits an organization's managed policy sets for agents on this computer, and which file
//! or system policy sets each. It reads this computer alone: no sign-in and no Gateway. For an administrator checking a
//! rollout, and for a person who asks why a mode is locked. It exits 1 when part of the policy could not be read.

use nexus_workbench::connection_view::mode_label;
use nexus_workbench::driver::label;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::org_limits::{LimitSource, OrgLimits};
use serde_json::{Value, json};

use crate::json::pretty;
use crate::style::{Style, kv, pairs};

/// Prints the limits of `sources` through `out`. Returns the exit code.
pub fn run(sources: &[LimitSource], json: bool, style: &Style, out: impl Fn(&str)) -> i32 {
    if json {
        out(&pretty(&report(sources)));
    } else {
        lines(sources, style).iter().for_each(|line| out(line));
    }
    i32::from(sources.iter().any(|source| !source.errors.is_empty()))
}

fn limits_json(limits: OrgLimits) -> Value {
    let agents = limits
        .agents
        .map(|allowed| allowed.agents().map(SessionAgent::as_str).collect::<Vec<_>>());
    json!({ "maxPermissionMode": limits.max_mode.map(|mode| mode.as_str()), "allowedAgents": agents })
}

/// The limits in effect, with the same keys as the managed JSON file, and each source with its own.
fn report(sources: &[LimitSource]) -> Value {
    let mut report = limits_json(OrgLimits::together(sources.iter().cloned()).0);
    report["sources"] = sources
        .iter()
        .map(|source| {
            let mut each = limits_json(source.limits);
            each["place"] = json!(source.place);
            each["errors"] = json!(source.errors);
            each
        })
        .collect();
    report
}

fn named(limits: OrgLimits) -> [(String, String); 2] {
    let mode = limits.max_mode.map_or("Any", mode_label);
    let agents = limits.agents.map_or_else(
        || "Any".to_string(),
        |allowed| {
            let names: Vec<&str> = allowed.agents().map(label).collect();
            if names.is_empty() {
                "None".into()
            } else {
                names.join(", ")
            }
        },
    );
    [kv("Highest permission mode", mode), kv("Allowed agents", agents)]
}

fn lines(sources: &[LimitSource], style: &Style) -> Vec<String> {
    if sources.is_empty() {
        return vec!["Your organization sets no limits for agents on this computer.".into()];
    }
    let (limits, errors) = OrgLimits::together(sources.iter().cloned());
    let mut lines = vec![style.bold("Limits for agents on this computer")];
    lines.extend(pairs(style, &named(limits)));
    for source in sources {
        lines.push(String::new());
        lines.push(format!("Set by {}", source.place));
        // One source is the whole policy, shown above.
        if sources.len() > 1 {
            lines.extend(pairs(style, &named(source.limits)));
        }
    }
    if !errors.is_empty() {
        lines.push(String::new());
        lines.extend(errors.iter().map(|error| format!("{} {error}", style.warn)));
    }
    lines.push(String::new());
    lines.push(style.dim("Nexus reads these when it starts. Restart it after a change."));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_workbench::event::PermissionMode;

    fn source(place: &str, mode: Option<PermissionMode>, ids: Option<&[&str]>) -> LimitSource {
        let agents = ids.map_or_else(OrgLimits::default, |ids| OrgLimits::from_agents(ids.iter().copied()).0);
        let limits = OrgLimits {
            max_mode: mode,
            ..agents
        };
        LimitSource {
            place: place.into(),
            limits,
            errors: vec![],
        }
    }

    #[test]
    fn the_report_gives_the_limits_in_effect_and_who_set_them() {
        let sources = [
            source(
                "/etc/nexus/managed.json",
                Some(PermissionMode::Auto),
                Some(&["claude", "codex"]),
            ),
            source("/home/a/other.json", Some(PermissionMode::Default), None),
        ];
        let report = report(&sources);
        assert_eq!(report["maxPermissionMode"], "default");
        assert_eq!(report["allowedAgents"], json!(["claude", "codex"]));
        assert_eq!(report["sources"][0]["maxPermissionMode"], "auto");
        assert_eq!(report["sources"][1]["place"], "/home/a/other.json");
        assert_eq!(report["sources"][1]["allowedAgents"], Value::Null);
        assert_eq!(super::report(&[])["maxPermissionMode"], Value::Null);
    }

    #[test]
    fn an_unread_policy_fails_the_command() {
        let style = Style::new(false);
        let mut broken = source("/etc/nexus/managed.json", None, Some(&[]));
        assert_eq!(run(&[broken.clone()], false, &style, |_| {}), 0);
        broken.errors = vec!["/etc/nexus/managed.json: not valid JSON".into()];
        let said = lines(&[broken.clone()], &style).join("\n");
        assert!(said.contains("Allowed agents           None"), "{said}");
        assert!(
            said.contains("Set by /etc/nexus/managed.json") && said.contains("not valid JSON"),
            "{said}"
        );
        assert_eq!(run(&[broken], true, &style, |_| {}), 1);
    }
}
