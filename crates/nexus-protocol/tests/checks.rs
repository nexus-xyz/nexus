//! The checks on `protocol.json`: the wire-rule lint, and no breaking change to a stable operation.
//!
//! In CI, crates.yml writes the base branch's `protocol.json` to a file and names it in `NEXUS_PROTOCOL_BASE`.

use nexus_protocol::compat::breaking_changes;
use nexus_protocol::lint::lint;
use nexus_protocol::schema::protocol_json;
use serde_json::{Value, json};

#[test]
fn protocol_json_follows_the_wire_rules() {
    let findings = lint(&protocol_json());
    assert!(findings.is_empty(), "wire-rule findings:\n{}", findings.join("\n"));
}

#[test]
fn no_breaking_change_since_the_base() {
    let Ok(path) = std::env::var("NEXUS_PROTOCOL_BASE") else {
        return;
    };
    let base: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("the base file")).expect("JSON");
    let breaks = breaking_changes(&base, &protocol_json());
    assert!(
        breaks.is_empty(),
        "a stable operation breaks. Add instead (a new optional field, operation or value), or plan version 3:\n{}",
        breaks.join("\n")
    );
}

fn def<'a>(protocol: &'a mut Value, name: &str) -> &'a mut Value {
    &mut protocol["$defs"][name]
}

#[test]
fn additions_do_not_break() {
    let old = protocol_json();
    let mut new = old.clone();
    def(&mut new, "SendSessionMessageArgs")["properties"]["note"] = json!({"type": "string"});
    def(&mut new, "SessionRow")["properties"]["pinned"] = json!({"type": "boolean"});
    new["operations"]
        .as_array_mut()
        .expect("operations")
        .push(json!({"name": "newThing", "level": "stable"}));
    assert_eq!(breaking_changes(&old, &new), Vec::<String>::new());
}

#[test]
fn a_new_required_argument_breaks() {
    let old = protocol_json();
    let mut new = old.clone();
    let args = def(&mut new, "SendSessionMessageArgs");
    args["properties"]["note"] = json!({"type": "string"});
    args["required"].as_array_mut().expect("required").push("note".into());
    let breaks = breaking_changes(&old, &new);
    assert!(
        breaks.iter().any(|b| b.contains("sendSessionMessage args.note")),
        "{breaks:?}"
    );
}

#[test]
fn a_field_apps_read_going_away_breaks() {
    let old = protocol_json();
    let mut new = old.clone();
    let row = def(&mut new, "SessionRow");
    row["properties"].as_object_mut().expect("properties").remove("title");
    row["required"]
        .as_array_mut()
        .expect("required")
        .retain(|field| field != "title");
    let breaks = breaking_changes(&old, &new);
    assert!(
        breaks.iter().any(|b| b.contains(".title: the field went away")),
        "{breaks:?}"
    );
}

/// A `$ref` with `null` beside it, as the schema writes an optional value.
fn nullable(schema: &Value) -> Value {
    json!({"anyOf": [schema, {"type": "null"}]})
}

#[test]
fn a_value_apps_read_becoming_nullable_breaks() {
    let old = protocol_json();
    // `state` points to an enum, `where` to an object, `title` is a plain string.
    for field in ["state", "where", "title"] {
        let mut new = old.clone();
        let property = &mut def(&mut new, "SessionRow")["properties"][field];
        *property = nullable(property);
        let breaks = breaking_changes(&old, &new);
        let want = format!(".{field}: can now send type null");
        assert!(breaks.iter().any(|b| b.contains(&want)), "{want} in {breaks:?}");
    }
}

#[test]
fn an_argument_becoming_nullable_does_not_break_but_the_reverse_does() {
    let old = protocol_json();
    let mut new = old.clone();
    let property = &mut def(&mut new, "AnswerSessionPromptArgs")["properties"]["decision"];
    *property = nullable(property);
    assert_eq!(breaking_changes(&old, &new), Vec::<String>::new());
    let breaks = breaking_changes(&new, &old);
    assert!(
        breaks
            .iter()
            .any(|b| b.contains(".decision: no longer accepts type null")),
        "{breaks:?}"
    );
}

#[test]
fn a_change_inside_a_nullable_value_still_breaks() {
    let old = protocol_json();
    let mut new = old.clone();
    // `getSession`'s `turn` is a nullable `Turn`. The new one points at a copy with no `state`.
    let mut turn = def(&mut new, "Turn").clone();
    turn["properties"].as_object_mut().expect("properties").remove("state");
    new["$defs"]["OtherTurn"] = turn;
    def(&mut new, "GetSessionAnswer")["properties"]["turn"] = json!({"$ref": "#/$defs/OtherTurn"});
    let breaks = breaking_changes(&old, &new);
    assert!(
        breaks.iter().any(|b| b.contains("turn.state: the field went away")),
        "{breaks:?}"
    );
}

#[test]
fn a_stable_operation_going_away_or_down_breaks() {
    let old = protocol_json();
    let mut new = old.clone();
    let ops = new["operations"].as_array_mut().expect("operations");
    ops.retain(|op| op["name"] != "getTurn");
    for op in ops.iter_mut().filter(|op| op["name"] == "ping") {
        op["level"] = "beta".into();
    }
    let breaks = breaking_changes(&old, &new);
    assert!(
        breaks.contains(&"getTurn: the stable operation went away".to_owned()),
        "{breaks:?}"
    );
    assert!(
        breaks.contains(&"ping: it is no longer stable".to_owned()),
        "{breaks:?}"
    );
}

#[test]
fn a_beta_operation_may_change() {
    let old = protocol_json();
    let mut new = old.clone();
    new["operations"]
        .as_array_mut()
        .expect("operations")
        .retain(|op| op["level"] != "beta");
    assert_eq!(breaking_changes(&old, &new), Vec::<String>::new());
}

#[test]
fn the_lint_finds_rust_shapes() {
    let protocol = json!({"$defs": {"Bad": {
        "type": "object",
        "properties": {
            "count": {"type": "integer", "format": "uint64", "minimum": 0},
            "mode": {"type": "string", "enum": ["a", "b"]},
            "ownerId": {"type": "integer", "format": "uint32"},
            "createdAt": {"type": "string"},
            "shape": {"anyOf": [{"type": "object"}, {"type": "string"}]}
        }
    }}});
    let findings = lint(&protocol);
    for want in [
        ".count: a whole number",
        ".mode: an enum keeps unknown values",
        ".ownerId: an id is a string",
        ".createdAt: a time is",
        ".shape: each branch of a union",
    ] {
        assert!(
            findings.iter().any(|finding| finding.contains(want)),
            "{want} in {findings:?}"
        );
    }
}
