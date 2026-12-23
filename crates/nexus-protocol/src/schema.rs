//! `protocol.json`: a JSON Schema 2020-12 for every message, the operation table, the operations with no types yet
//! (`planned`), the pushes and the error codes.
//! A third party can generate a client in any language from it. `tests/protocol_json.rs` keeps the file current.

use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use crate::envelope::{ClientFrame, ServerFrame};
use crate::error::CODES;
use crate::hello::PROTOCOL_VERSION;
use crate::ops::{BECOMES, PLANNED, PUSHES, TABLE};

/// The whole document, as `protocol.json` holds it.
pub fn protocol_json() -> Value {
    let mut generator = SchemaSettings::draft2020_12().into_generator();
    let client = generator.subschema_for::<ClientFrame>();
    let server = generator.subschema_for::<ServerFrame>();
    let operations: Vec<Value> = TABLE
        .iter()
        .map(|entry| {
            let info = entry.info;
            let mut op = json!({
                "name": info.name,
                "summary": info.summary,
                "level": info.level.as_str(),
                "scope": info.scope,
                "servers": info.servers.names(),
                "feature": info.feature,
                "idempotencyKey": info.changes_state,
                "pushes": info.pushes,
                "args": (entry.args)(&mut generator),
                "answer": (entry.answer)(&mut generator),
            });
            // Only while the two differ.
            let becomes = BECOMES
                .iter()
                .find(|(name, level)| *name == info.name && *level != info.level);
            if let Some((_, level)) = becomes {
                op["becomes"] = level.as_str().into();
            }
            op
        })
        .collect();
    let planned: Vec<Value> = PLANNED
        .iter()
        .map(|op| {
            json!({
                "name": op.name,
                "after": op.after,
                "summary": op.summary,
                "level": op.level.as_str(),
                "scope": op.scope,
                "servers": op.servers.names(),
                "feature": op.feature,
            })
        })
        .collect();
    let pushes: Vec<Value> = PUSHES
        .iter()
        .map(|(name, payload)| json!({"name": name, "payload": payload(&mut generator)}))
        .collect();
    let codes: Vec<Value> = CODES
        .iter()
        .map(|code| json!({"code": code.code, "type": code.kind, "meaning": code.meaning}))
        .collect();
    let definitions = sorted(generator.take_definitions(true));
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "The Nexus core protocol",
        "description": "Generated from the nexus-protocol crate. Do not edit. The spec is docs/protocol/README.md.",
        "protocol": PROTOCOL_VERSION,
        "anyOf": [client, server],
        "operations": operations,
        "planned": planned,
        "pushes": pushes,
        "errorCodes": codes,
        "$defs": definitions,
    })
}

/// The definitions by name, so a new type lands in one predictable place in the file.
fn sorted(definitions: Map<String, Value>) -> Map<String, Value> {
    let mut entries: Vec<(String, Value)> = definitions.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.into_iter().collect()
}

/// [`protocol_json`] as the file holds it: two-space JSON and a final line break.
pub fn protocol_json_text() -> String {
    let mut text = serde_json::to_string_pretty(&protocol_json()).unwrap_or_default();
    text.push('\n');
    text
}
