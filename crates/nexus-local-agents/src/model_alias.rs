//! Resolve model names against an installed agent's catalog.

use crate::models::Model;

#[derive(Debug, PartialEq, Eq)]
pub enum UnknownModel<'a> {
    NoMatch(Vec<&'a str>),
    Ambiguous(Vec<&'a str>),
}

/// Prefer exact IDs and names, including names that differ only in punctuation or spacing, then match whole segments.
/// Return the matching IDs for an ambiguous name, or all IDs when none match.
pub fn resolve<'a>(models: &'a [Model], name: &str) -> Result<&'a str, UnknownModel<'a>> {
    if let Some(model) = models.iter().find(|model| model.id == name) {
        return Ok(&model.id);
    }
    if let Some(id) = models
        .iter()
        .filter_map(|model| model.resolved_id.as_deref())
        .find(|id| *id == name)
    {
        return Ok(id);
    }
    let name = name.to_lowercase();
    let exact = matching_ids(models, |model| model.id.to_lowercase() == name);
    match exact.as_slice() {
        [id] => return Ok(id),
        [_, _, ..] => return Err(UnknownModel::Ambiguous(exact)),
        [] => {}
    }
    let compact = letters_and_digits(&name);
    if !compact.is_empty() {
        let exact = matching_ids(models, |model| {
            let id = model.id.rsplit('/').next().unwrap_or(&model.id);
            letters_and_digits(&model.id) == compact
                || letters_and_digits(id) == compact
                || letters_and_digits(&model.name) == compact
        });
        match exact.as_slice() {
            [id] => return Ok(id),
            [_, _, ..] => return Err(UnknownModel::Ambiguous(exact)),
            [] => {}
        }
    }
    let matches = matching_ids(models, |model| segment(&model.id, &name) || segment(&model.name, &name));
    match matches.as_slice() {
        [id] => Ok(id),
        [] => Err(UnknownModel::NoMatch(matching_ids(models, |_| true))),
        [_, _, ..] => Err(UnknownModel::Ambiguous(matches)),
    }
}

fn letters_and_digits(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn matching_ids(models: &[Model], matches: impl Fn(&Model) -> bool) -> Vec<&str> {
    let mut ids: Vec<_> = models
        .iter()
        .filter(|model| matches(model))
        .map(|model| model.id.as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn segment(text: &str, name: &str) -> bool {
    let text = text.to_lowercase();
    !name.is_empty()
        && text.char_indices().any(|(start, _)| {
            !text[..start].ends_with(char::is_alphanumeric)
                && text[start..]
                    .strip_prefix(name)
                    .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, name: &str) -> Model {
        Model {
            id: id.into(),
            name: name.into(),
            efforts: vec![],
            resolved_id: None,
            fast: false,
        }
    }

    #[test]
    fn exact_ids_win_over_short_names() {
        let models = [model("claude-opus-4-6", "Claude Opus 4.6"), model("opus", "Opus")];
        assert_eq!(resolve(&models, "opus"), Ok("opus"));
        assert_eq!(resolve(&models, "Opus"), Ok("opus"));
    }

    #[test]
    fn matches_case_insensitive_words_in_ids_and_labels() {
        let models = [model("gemini-4-neon", "Gemini 4 Neon"), model("gpt-6.2", "GPT 6.2 Sol")];
        assert_eq!(resolve(&models, "NEON"), Ok("gemini-4-neon"));
        assert_eq!(resolve(&models, "GEMINI-4-NEON"), Ok("gemini-4-neon"));
        assert_eq!(resolve(&models, "6.2 sol"), Ok("gpt-6.2"));
        assert_eq!(
            resolve(&models, "neo"),
            Err(UnknownModel::NoMatch(vec!["gemini-4-neon", "gpt-6.2"]))
        );
    }

    #[test]
    fn ambiguity_lists_only_matches() {
        let models = [
            model("gemini-3-flash", "Gemini 3 Flash"),
            model("gemini-4-flash", "Gemini 4 Flash"),
            model("gemini-4-neon", "Gemini 4 Neon"),
        ];
        assert_eq!(
            resolve(&models, "flash"),
            Err(UnknownModel::Ambiguous(vec!["gemini-3-flash", "gemini-4-flash"]))
        );
    }

    #[test]
    fn accepts_an_aliases_resolved_id() {
        let mut opus = model("opus", "Opus");
        opus.resolved_id = Some("claude-opus-4-6".into());
        assert_eq!(resolve(&[opus], "claude-opus-4-6"), Ok("claude-opus-4-6"));
    }

    #[test]
    fn exact_model_names_match_across_providers_before_short_names() {
        let ids = [
            "opencode-go/kimi-k3",
            "opencode-go/kimi-k3.1-pro",
            "opencode/kimi-k3",
            "opencode/kimi-k3.1-pro",
        ];
        let models = ids.map(|id| model(id, id));
        assert_eq!(
            resolve(&models, "Kimi K3.1Pro"),
            Err(UnknownModel::Ambiguous(vec![ids[1], ids[3]]))
        );
        assert_eq!(
            resolve(&models, "kimi k3"),
            Err(UnknownModel::Ambiguous(vec![ids[0], ids[2]]))
        );
        assert_eq!(resolve(&models, "kimi"), Err(UnknownModel::Ambiguous(ids.to_vec())));
    }
}
