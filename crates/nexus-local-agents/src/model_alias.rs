//! Resolve model names against an installed agent's catalog.

use crate::models::{Effort, Model};

#[derive(Debug, PartialEq, Eq)]
pub enum UnknownModel<'a> {
    NoMatch(Vec<&'a str>),
    Ambiguous(Vec<&'a str>),
}

/// Prefer exact ids, then match whole words or segments of the id or name.
/// Return the matching ids for an ambiguous name, or all ids when none match.
pub fn resolve<'a>(models: &'a [Model], name: &str) -> Result<(&'a str, Option<Effort>), UnknownModel<'a>> {
    if let Some(model) = models.iter().find(|model| model.id == name) {
        return Ok((&model.id, None));
    }
    if let Some(id) = models
        .iter()
        .filter_map(|model| model.resolved_id.as_deref())
        .find(|id| *id == name)
    {
        return Ok((id, None));
    }
    if let Some((base, suffix)) = name.rsplit_once('-')
        && let Some(effort) = Effort::parse(suffix)
        && let Some(model) = models
            .iter()
            .find(|model| model.effort_in_id && model.id == base && model.efforts.contains(&effort))
    {
        return Ok((&model.id, Some(effort)));
    }
    let name = name.to_lowercase();
    let ids = |matching: fn(&Model, &str) -> bool| {
        let mut ids: Vec<_> = models
            .iter()
            .filter(|model| matching(model, &name))
            .map(|model| model.id.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    let matches = ids(|model, name| segment(&model.id, name) || segment(&model.name, name));
    match matches.as_slice() {
        [id] => Ok((id, None)),
        [] => Err(UnknownModel::NoMatch(ids(|_, _| true))),
        [_, _, ..] => Err(UnknownModel::Ambiguous(matches)),
    }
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
            effort_in_id: false,
            resolved_id: None,
            fast: false,
        }
    }

    #[test]
    fn exact_ids_win_over_short_names_and_folded_ids() {
        let mut neon = model("gemini-4-neon", "Gemini 4 Neon");
        neon.efforts = vec![Effort::Low, Effort::High];
        neon.effort_in_id = true;
        let models = [neon, model("neon", "Neon"), model("gemini-4-neon-low", "Neon Low")];
        assert_eq!(resolve(&models, "neon"), Ok(("neon", None)));
        assert_eq!(resolve(&models, "gemini-4-neon-low"), Ok(("gemini-4-neon-low", None)));
        assert_eq!(
            resolve(&models, "gemini-4-neon-high"),
            Ok(("gemini-4-neon", Some(Effort::High)))
        );
        assert!(resolve(&models, "gemini-4-neon-medium").is_err());
    }

    #[test]
    fn matches_case_insensitive_words_in_ids_and_labels() {
        let models = [model("gemini-4-neon", "Gemini 4 Neon"), model("gpt-6.2", "GPT 6.2 Sol")];
        assert_eq!(resolve(&models, "NEON"), Ok(("gemini-4-neon", None)));
        assert_eq!(resolve(&models, "GEMINI-4-NEON"), Ok(("gemini-4-neon", None)));
        assert_eq!(resolve(&models, "6.2 sol"), Ok(("gpt-6.2", None)));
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
    fn efforts_do_not_imply_suffixed_ids() {
        let mut sol = model("gpt-6.2-sol", "GPT 6.2 Sol");
        sol.efforts = vec![Effort::High];
        assert_eq!(
            resolve(&[sol], "gpt-6.2-sol-high"),
            Err(UnknownModel::NoMatch(vec!["gpt-6.2-sol"]))
        );
    }

    #[test]
    fn accepts_a_catalog_aliases_resolved_id() {
        let mut opus = model("opus", "Opus");
        opus.resolved_id = Some("claude-opus-4-6".into());
        assert_eq!(resolve(&[opus], "claude-opus-4-6"), Ok(("claude-opus-4-6", None)));
    }
}
