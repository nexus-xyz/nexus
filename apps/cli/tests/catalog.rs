//! The committed `commands.json` is uses the CLI catalog with SEMVER alone and includes staff commands.
//! Docs read it through `@nexus/cli/commands.json`; commands, flags, examples and their order must stay current.

use nexus_cli::catalog::command_catalog;
use nexus_cli::json::pretty;

/// The CLI's copy of Nexus's `commands.json` interface file. Nexus maintains it: a change to the catalog updates it in
/// the same pull request.
const COMMANDS_JSON: &str = include_str!("fixtures/interfaces/commands.json");

#[test]
fn the_catalog_is_commands_json() {
    let catalog = without_plans(command_catalog(nexus_cli::SEMVER));
    let fixture: serde_json::Value = serde_json::from_str(COMMANDS_JSON).expect("commands.json");
    assert_eq!(format!("{}\n", pretty(&fixture)), COMMANDS_JSON, "fixture formatting");
    #[cfg(not(feature = "grok"))]
    let fixture = without_grok(fixture);
    #[cfg(not(feature = "staff"))]
    let fixture = without_staff(fixture);
    assert_eq!(
        catalog, fixture,
        "compare commands.json with cargo run --locked -p nexus-cli --example commands"
    );
    assert_eq!(pretty(&catalog), pretty(&fixture), "catalog order");
}

/// `commands.json` is the default CLI's: a build with plans (`--features plans`) lists the dormant plan commands too, and
/// the rest must still match.
#[cfg(feature = "plans")]
fn without_plans(mut catalog: serde_json::Value) -> serde_json::Value {
    let billing = catalog["commands"]
        .as_array_mut()
        .and_then(|commands| commands.iter_mut().find(|command| command["name"] == "billing"))
        .expect("billing");
    let subcommands = billing["subcommands"].as_array_mut().expect("subcommands");
    let before = subcommands.len();
    subcommands.retain(|sub| !matches!(sub["name"].as_str(), Some("billing plan" | "billing plans")));
    assert_eq!(before - subcommands.len(), 2, "the plan commands are in the catalog");
    catalog
}

#[cfg(not(feature = "plans"))]
fn without_plans(catalog: serde_json::Value) -> serde_json::Value {
    catalog
}

/// Remove Grok from the default catalog for a build without the feature.
#[cfg(not(feature = "grok"))]
fn without_grok(mut catalog: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    fn strip(value: &mut Value) {
        match value {
            Value::Array(items) => {
                items.retain(|item| !matches!(item["name"].as_str(), Some("grok" | "NEXUS_GROK_AUTH")));
                items.iter_mut().for_each(strip);
            }
            Value::Object(fields) => fields.values_mut().for_each(strip),
            Value::String(text) => *text = text.replace(" or grok", "").replace("|grok>", ">"),
            _ => {}
        }
    }
    strip(&mut catalog);
    catalog
}

/// A build without staff compares against `commands.json` without triage.
#[cfg(not(feature = "staff"))]
fn without_staff(mut fixture: serde_json::Value) -> serde_json::Value {
    let commands = fixture["commands"].as_array_mut().expect("commands");
    let before = commands.len();
    commands.retain(|command| command["name"] != "triage");
    assert_eq!(before - commands.len(), 1, "commands.json lists triage");
    fixture
}

#[test]
fn the_catalog_uses_the_factory_semver() {
    let expected: serde_json::Value = serde_json::from_str(COMMANDS_JSON).expect("commands.json");
    assert_eq!(expected["version"], nexus_cli::SEMVER);
    assert!(nexus_cli::VERSION.starts_with(nexus_cli::SEMVER));
}

/// Session filters list the Gateway catalog. Launch and setup use the local launcher list.
#[test]
fn help_separates_session_agents_from_launchers() {
    let agents = nexus_client::agent_entries::Agent::ALL;
    let ids: Vec<&str> = agents.iter().map(|agent| agent.as_str()).collect();
    let commands: Vec<&str> = agents.iter().map(|agent| agent.command()).collect();
    let launchers: Vec<&str> = agents
        .iter()
        .filter(|agent| agent.entry().session.has_cli_launcher())
        .map(|agent| agent.command())
        .collect();
    let catalog = command_catalog(nexus_cli::SEMVER);
    let generated = pretty(&catalog);
    for listed in [format!("<{}>", launchers.join("|")), format!("({})", ids.join(" or "))] {
        assert!(generated.contains(&listed), "the catalog lists the agents as {listed}");
    }
    let names: Vec<&str> = catalog["commands"]
        .as_array()
        .expect("commands")
        .iter()
        .filter_map(|command| command["name"].as_str())
        .filter(|name| commands.contains(name))
        .collect();
    assert_eq!(names, launchers);
}
