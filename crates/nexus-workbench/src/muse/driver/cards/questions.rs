use serde_json::{Map, Value, json};

use super::string;

pub(super) fn card(questions: &Value) -> Option<Value> {
    let mut questions = questions.as_array()?.clone();
    if questions.is_empty() {
        return None;
    }
    for question in &mut questions {
        string(question, "id")?;
        string(question, "question")?;
        let options = question["options"].as_array()?;
        if options.is_empty()
            || options
                .iter()
                .any(|option| string(option, "label").is_none() || !option["preview"].is_null())
        {
            return None;
        }
        let selection = &question["selection"];
        let multi = match string(selection, "mode")? {
            "single" => false,
            "multiple"
                if selection
                    .get("minSelections")
                    .is_none_or(|bound| bound.as_u64() == Some(1))
                    && selection
                        .get("maxSelections")
                        .is_none_or(|bound| bound.as_u64().is_some_and(|max| max >= options.len() as u64)) =>
            {
                true
            }
            _ => return None,
        };
        question["multiSelect"] = json!(multi);
    }
    Some(json!({"questions": questions, "isBlocking": true}))
}

pub(super) fn answers(questions: &Value, answers: &Map<String, Value>) -> Result<Vec<Value>, &'static str> {
    const INVALID: &str = "Muse Code could not use the question answers. Nexus skipped the question.";
    questions
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .map(|question| {
            let id = string(question, "id").ok_or(INVALID)?;
            let labels: Vec<_> = answers
                .get(id)
                .and_then(Value::as_array)
                .ok_or(INVALID)?
                .iter()
                .map(Value::as_str)
                .collect::<Option<_>>()
                .ok_or(INVALID)?;
            let options = question["options"].as_array().ok_or(INVALID)?;
            let offered = |label: &str| options.iter().any(|option| string(option, "label") == Some(label));
            if labels
                .iter()
                .any(|label| !offered(label) && label.chars().count() > 500)
            {
                return Err("Muse Code limits typed answers to 500 characters. Nexus skipped the question.");
            }
            match labels.as_slice() {
                [label] if !offered(label) && !label.trim().is_empty() => {
                    Ok(json!({"questionId": id, "freeText": label}))
                }
                [label] if offered(label) && string(&question["selection"], "mode") == Some("single") => {
                    Ok(json!({"questionId": id, "selectedLabel": label}))
                }
                labels
                    if !labels.is_empty()
                        && string(&question["selection"], "mode") == Some("multiple")
                        && labels.iter().all(|label| offered(label)) =>
                {
                    Ok(json!({"questionId": id, "selectedLabels": labels}))
                }
                labels if labels.iter().any(|label| offered(label)) && labels.iter().any(|label| !offered(label)) => {
                    Err("Muse Code accepts options or typed text for a question. Nexus skipped the mixed answer.")
                }
                _ => Err(INVALID),
            }
        })
        .collect()
}
