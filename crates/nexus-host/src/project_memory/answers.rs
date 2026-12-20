//! What a cloud session's memory tools answer in a synced project: `recall` on the project's notes as the last pull
//! left them, and the words of each outcome. Every answer names the project's memory as the scope.

use nexus_client::mcp::tool_result;
use serde_json::{Value, json};

/// A query's full notes, and the summaries after them, as the local `recall` gives them.
const FULL: usize = 10;
const MORE: usize = 50;
const PREVIEW_CHARS: usize = 200;

pub(crate) const SAVED: &str =
    "Saved to this project's memory in Nexus. Everyone with access to the project can read it.";
pub(crate) const UNREACHABLE: &str =
    "Could not reach Nexus to read or change this project's memory. Nothing was changed. Try again in a moment.";
pub(crate) const DENIED: &str =
    "This session can no longer read or change this project's memory in Nexus. Nothing was changed.";
pub(crate) const RESET: &str = "Not saved: this project's notes were reset in Nexus. Recall the notes, then make the change again without operationId.";
pub(crate) const VOID: &str = "Outcome unknown: this project's notes were reset in Nexus since this change was made, so it can't be tried again. Recall the notes, then make it again if it is still needed.";
pub(crate) const UNKNOWN_NOW: &str =
    "Outcome unknown: Nexus can't confirm this change now. Recall later to check before you try again.";
pub(crate) const GONE: &str =
    "Outcome unknown: the note this change named was deleted since. Recall the notes to see where things stand.";

/// The scope every answer names.
pub(crate) fn scope(project: &str) -> Value {
    json!({ "scope": "project", "project": { "id": project } })
}

fn with_scope(mut value: Value, project: &str) -> Value {
    if let (Some(object), Value::Object(scope)) = (value.as_object_mut(), scope(project)) {
        object.extend(scope);
    }
    value
}

/// A successful tool result, with the scope.
pub(crate) fn done(value: Value, project: &str) -> Value {
    tool_result(&with_scope(value, project), false)
}

/// A failed tool result: `message`, with the scope and any `extra` fields (`retryable`, `operationId`, ...).
pub(crate) fn failed(message: &str, project: &str, extra: Value) -> Value {
    let mut value = with_scope(json!({ "message": message }), project);
    if let (Some(object), Value::Object(extra)) = (value.as_object_mut(), extra) {
        object.extend(extra);
    }
    tool_result(&value, true)
}

/// No answer settled a write: it may or may not be saved, and the same `operation` can be tried again safely.
pub(crate) fn unconfirmed(operation: &str, project: &str) -> Value {
    failed(
        &format!(
            "Nexus did not confirm this change, so it may or may not be saved. To try again safely, call the same tool with the same arguments and operationId {operation}."
        ),
        project,
        json!({ "retryable": true, "operationId": operation }),
    )
}

/// `recall` on `notes` (the contract's `Note`s): one note by `id`, the notes that match `query`, or all of them in brief.
pub(crate) fn recall(notes: &[Value], arguments: &Value, project: &str) -> Result<Value, String> {
    let id = arguments["id"].as_str();
    let query = arguments["query"].as_str();
    if id.is_some() && query.is_some() {
        return Err("Use either an ID or a text query for recall.".into());
    }
    let mut notes: Vec<&Value> = notes.iter().collect();
    // Newest first.
    notes.sort_by(|a, b| b["updatedAt"].as_str().cmp(&a["updatedAt"].as_str()));
    if let Some(id) = id {
        let note = notes
            .into_iter()
            .find(|note| note["id"] == id)
            .ok_or("That note is not in this project's memory. It may have been deleted.")?;
        return Ok(with_scope(full(note), project));
    }
    if let Some(query) = query {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Err("Enter text to search the project's memory.".into());
        }
        let found: Vec<&Value> = notes.into_iter().filter(|note| matches(note, &words)).collect();
        let total = found.len();
        let full_notes: Vec<Value> = found.iter().take(FULL).map(|note| full(note)).collect();
        let more: Vec<Value> = found.iter().skip(FULL).take(MORE).map(|note| brief(note)).collect();
        return Ok(with_scope(
            json!({ "notes": full_notes, "more": more, "total": total }),
            project,
        ));
    }
    let all: Vec<Value> = notes.into_iter().map(brief).collect();
    Ok(with_scope(json!({ "notes": all }), project))
}

fn full(note: &Value) -> Value {
    json!({
        "id": note["id"], "revision": note["revision"], "title": note["title"], "text": note["body"],
        "tags": note["tags"], "updatedAt": note["updatedAt"], "updatedBy": note["updatedBy"]["kind"],
    })
}

fn brief(note: &Value) -> Value {
    let preview: String = note["body"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(PREVIEW_CHARS)
        .collect();
    json!({ "id": note["id"], "revision": note["revision"], "title": note["title"], "preview": preview })
}

fn matches(note: &Value, words: &[String]) -> bool {
    let tags = note["tags"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let haystack = [note["title"].as_str(), note["body"].as_str()]
        .into_iter()
        .flatten()
        .chain(tags)
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    words.iter().all(|word| haystack.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_memory::fakes::note;

    fn notes() -> Vec<Value> {
        let mut older = note("note_aaaa", 2, "Release", "Run the release on Fridays");
        older["updatedAt"] = "2026-12-01T00:00:00.000Z".into();
        let mut newer = note("note_bbbb", 1, "VPN", "Use the VPN for staging-42 work");
        newer["updatedAt"] = "2026-12-10T00:00:00.000Z".into();
        vec![older, newer]
    }

    #[test]
    fn recall_names_the_project_and_gives_the_revision_to_edit_with() {
        let all = recall(&notes(), &json!({}), "prj_1").expect("a list");
        assert_eq!(all["scope"], "project");
        assert_eq!(all["project"]["id"], "prj_1");
        let ids: Vec<&str> = all["notes"]
            .as_array()
            .expect("notes")
            .iter()
            .filter_map(|n| n["id"].as_str())
            .collect();
        assert_eq!(ids, ["note_bbbb", "note_aaaa"], "newest first");
        assert_eq!(all["notes"][1]["revision"], 2);

        let one = recall(&notes(), &json!({"id": "note_aaaa"}), "prj_1").expect("a note");
        assert_eq!(
            (one["text"].as_str(), one["revision"].as_u64()),
            (Some("Run the release on Fridays"), Some(2))
        );
        assert!(recall(&notes(), &json!({"id": "note_gone"}), "prj_1").is_err());

        let found = recall(&notes(), &json!({"query": "STAGING-42 vpn"}), "prj_1").expect("found");
        assert_eq!(found["total"], 1);
        assert_eq!(found["notes"][0]["id"], "note_bbbb");
        assert!(recall(&notes(), &json!({"id": "x", "query": "y"}), "prj_1").is_err());
    }

    #[test]
    fn a_failure_names_the_project_and_how_to_try_again() {
        let answer = unconfirmed("op-1", "prj_1");
        assert_eq!(answer["isError"], true);
        let text: Value = serde_json::from_str(answer["content"][0]["text"].as_str().expect("text")).expect("json");
        assert_eq!(
            (text["operationId"].as_str(), text["retryable"].as_bool()),
            (Some("op-1"), Some(true))
        );
        assert_eq!(text["scope"], "project");
        assert!(!text["message"].as_str().expect("message").contains("not saved"));
    }
}
