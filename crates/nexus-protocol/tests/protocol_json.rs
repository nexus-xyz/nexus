//! `protocol.json` is what the crate's types generate, as committed. Apps, Gateway and third parties read the file.
//! The spec's operation tables come from it, between `<!-- protocol.json: … -->` and `<!-- /protocol.json -->`.

use std::path::Path;

use serde_json::Value;

const REGENERATE: &str =
    "Run `NEXUS_WRITE_PROTOCOL=1 cargo test --locked -p nexus-protocol --test protocol_json` and commit the file";

/// Compares a committed file with what it should hold, or writes it.
fn fresh(path: &Path, generated: &str) {
    if std::env::var("NEXUS_WRITE_PROTOCOL").as_deref() == Ok("1") {
        std::fs::write(path, generated).expect("write the file");
        return;
    }
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed == generated,
        "{} is stale. {REGENERATE}{}",
        path.display(),
        first_difference(&committed, generated)
    );
}

fn first_difference(committed: &str, generated: &str) -> String {
    let (mut old, mut new) = (committed.lines(), generated.lines());
    for line in 1.. {
        match (old.next(), new.next()) {
            (None, None) => break,
            (old, new) if old != new => {
                return format!(
                    "\nline {line}:\n- {}\n+ {}",
                    old.unwrap_or_default(),
                    new.unwrap_or_default()
                );
            }
            _ => {}
        }
    }
    String::new()
}

#[test]
fn protocol_json_is_fresh() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("protocol.json");
    fresh(&path, &nexus_protocol::schema::protocol_json_text());
}

#[test]
fn the_spec_tables_are_fresh() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/protocol/README.md");
    let spec = std::fs::read_to_string(&path).expect("the spec");
    let ops = spec_order(&nexus_protocol::schema::protocol_json());
    fresh(&path, &with_tables(&spec, &ops));
}

/// Every operation, typed or planned, in the spec's order.
fn spec_order(protocol: &Value) -> Vec<Value> {
    let list = |key: &str| protocol[key].as_array().expect("a list").clone();
    let mut ops = list("operations");
    for planned in list("planned") {
        assert!(
            ops.iter().all(|op| op["name"] != planned["name"]),
            "{} is planned, but it is listed already",
            planned["name"]
        );
        let before = ops.iter().position(|op| op["name"] == planned["after"]);
        let before = before.unwrap_or_else(|| panic!("{} comes after an unknown operation", planned["name"]));
        ops.insert(before + 1, planned);
    }
    ops
}

/// The spec with each marked part written again.
fn with_tables(spec: &str, ops: &[Value]) -> String {
    let of = |feature: &str| -> Vec<&Value> { ops.iter().filter(|op| op["feature"] == feature).collect() };
    let (workspace, full, terminals) = (of("workspace"), of("fullWorkspace"), of("terminals"));
    let extras = of("workspaceExtras");
    let work = of("agentWork");
    let pulls = of("pullRequests");
    let pull_watch = of("pullRequestWatch");
    let git_setup = of("gitSetup");
    let terminal_list = of("terminalList");
    let own_part = [
        "workspace",
        "fullWorkspace",
        "workspaceExtras",
        "agentWork",
        "pullRequests",
        "pullRequestWatch",
        "gitSetup",
        "terminalList",
        "terminals",
    ];
    let rest: Vec<&Value> = ops
        .iter()
        .filter(|op| own_part.iter().all(|feature| op["feature"] != *feature))
        .collect();
    let spec = marked(spec, "operations", &table(&rest, true));
    let spec = marked(&spec, "workspace", &table(&workspace, false));
    let spec = marked(&spec, "fullWorkspace", &table(&full, false));
    let spec = marked(&spec, "workspaceExtras", &table(&extras, false));
    let spec = marked(&spec, "agentWork", &table(&work, false));
    let spec = marked(&spec, "pullRequests", &table(&pulls, false));
    let spec = marked(&spec, "pullRequestWatch", &table(&pull_watch, true));
    let spec = marked(&spec, "gitSetup", &table(&git_setup, false));
    let spec = marked(&spec, "terminalList", &table(&terminal_list, false));
    marked(&spec, "terminals", &terminal_names(&terminals))
}

fn marked(spec: &str, name: &str, body: &str) -> String {
    let open = format!("<!-- protocol.json: {name} -->\n");
    let (before, rest) = spec.split_once(&open).expect("the part's first marker");
    let (_, after) = rest.split_once("<!-- /protocol.json -->").expect("its last marker");
    format!("{before}{open}\n{body}\n<!-- /protocol.json -->{after}")
}

fn table(ops: &[&Value], with_servers: bool) -> String {
    let (head, rule) = if with_servers {
        ("| Servers ", "| --- ")
    } else {
        // This table has no Servers column, so each of its operations must be on both.
        assert!(ops.iter().all(|op| servers(op) == "both"));
        ("", "")
    };
    let mut out = format!("| Operation | What it does {head}| Scope | Level |\n| --- | --- {rule}| --- | --- |\n");
    for op in ops {
        let scope = op["scope"]
            .as_str()
            .map_or("none".to_owned(), |scope| format!("`{scope}`"));
        let on = if with_servers {
            format!("| {} ", servers(op))
        } else {
            String::new()
        };
        let (name, summary) = (text(op, "name"), text(op, "summary"));
        // The spec states the agreed level, also while the shape on the way there is at a lower one.
        let level = op["becomes"].as_str().unwrap_or_else(|| text(op, "level"));
        out += &format!("| `{name}` | {summary} {on}| {scope} | {level} |\n");
    }
    out
}

fn servers(op: &Value) -> &'static str {
    match op["servers"].as_array().expect("servers").as_slice() {
        [one] if one == "gateway" => "Gateway",
        [one] if one == "engine" => "engine",
        _ => "both",
    }
}

/// The terminal operations are a sentence, not a table: they share a level and have no scope.
fn terminal_names(ops: &[&Value]) -> String {
    assert!(ops.iter().all(|op| op["level"] == "internal" && op["scope"].is_null()));
    let names: Vec<String> = ops.iter().map(|op| format!("`{}`", text(op, "name"))).collect();
    let (last, rest) = names.split_last().expect("terminal operations");
    let rest = rest.join(", ");
    format!("Terminal operations, under the `terminals` feature, are all internal:\n{rest} and {last}.\n")
}

fn text<'a>(op: &'a Value, field: &str) -> &'a str {
    op[field].as_str().expect("a string")
}
