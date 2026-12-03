//! Resolve model names against an installed agent's catalog.

use crate::models::Model;

#[derive(Debug, PartialEq, Eq)]
pub enum UnknownModel<'a> {
    NoMatch(Vec<&'a str>),
    Ambiguous(Vec<&'a str>),
}

/// Match exact IDs before names and whole segments. With an incomplete catalog, leave unlisted full IDs to the agent.
pub fn resolve<'a>(models: &'a [Model], name: &'a str, complete: bool) -> Result<&'a str, UnknownModel<'a>> {
    if let Some(model) = models.iter().find(|model| model.id == name) {
        return Ok(launch_id(model));
    }
    if let Some(id) = models
        .iter()
        .filter_map(|model| model.resolved_id.as_deref())
        .find(|id| *id == name)
    {
        return Ok(id);
    }
    let folded = name.to_lowercase();
    if let Some(result) = matched(models, matching_ids(models, |model| model.id.to_lowercase() == folded)) {
        return result;
    }
    let resolved = unique_ids(
        models
            .iter()
            .filter_map(|model| model.resolved_id.as_deref())
            .filter(|id| id.to_lowercase() == folded),
    );
    match resolved.as_slice() {
        [id] => return Ok(id),
        [_, _, ..] => return Err(UnknownModel::Ambiguous(resolved)),
        [] => {}
    }
    let looks_like_id =
        !name.contains(char::is_whitespace) && name.contains(|c: char| c.is_ascii_digit() || "-./:[@_".contains(c));
    if looks_like_id {
        let unqualified = matching_ids(models, |model| {
            model
                .id
                .rsplit_once('/')
                .is_some_and(|(_, id)| id.to_lowercase() == folded)
        });
        if let Some(result) = matched(models, unqualified) {
            return result;
        }
        if complete
            && let Some((base, "low" | "medium" | "high" | "xhigh")) = folded.rsplit_once('-')
            && models.iter().any(|model| model.id.to_lowercase() == base)
        {
            return Ok(name);
        }
    }
    if complete || !looks_like_id {
        let compact = letters_and_digits(&folded);
        if !compact.is_empty() {
            let exact = matching_ids(models, |model| {
                let id = model.id.rsplit('/').next().unwrap_or(&model.id);
                letters_and_digits(&model.id) == compact
                    || letters_and_digits(id) == compact
                    || letters_and_digits(&model.name) == compact
            });
            if let Some(result) = matched(models, exact) {
                return result;
            }
        }
        let segments = matching_ids(models, |model| {
            segment(&model.id, &folded) || segment(&model.name, &folded)
        });
        if let Some(result) = matched(models, segments) {
            return result;
        }
    }
    Err(UnknownModel::NoMatch(matching_ids(models, |_| true)))
}

fn launch_id(model: &Model) -> &str {
    if model.synthetic_default {
        return model.resolved_id.as_deref().unwrap_or(&model.id);
    }
    &model.id
}

fn matched<'a>(models: &'a [Model], ids: Vec<&'a str>) -> Option<Result<&'a str, UnknownModel<'a>>> {
    match ids.as_slice() {
        [id] => Some(Ok(models.iter().find(|model| model.id == *id).map_or(*id, launch_id))),
        [_, _, ..] => Some(Err(UnknownModel::Ambiguous(ids))),
        [] => None,
    }
}

fn letters_and_digits(text: &str) -> String {
    let mut compact = String::new();
    let mut chars = text.chars().peekable();
    let mut after_digit = false;
    while let Some(character) = chars.next() {
        let decimal_point = character == '.' && after_digit && chars.peek().is_some_and(char::is_ascii_digit);
        if character.is_alphanumeric() || decimal_point {
            compact.extend(character.to_lowercase());
        }
        after_digit = character.is_ascii_digit();
    }
    compact
}

fn matching_ids(models: &[Model], matches: impl Fn(&Model) -> bool) -> Vec<&str> {
    unique_ids(
        models
            .iter()
            .filter(|model| matches(model))
            .map(|model| model.id.as_str()),
    )
}

fn unique_ids<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut ids: Vec<_> = ids.collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn segment(text: &str, name: &str) -> bool {
    let text = text.to_lowercase();
    !name.is_empty()
        && text.char_indices().any(|(start, _)| {
            starts_segment(&text[..start]) && text[start..].strip_prefix(name).is_some_and(ends_segment)
        })
}

fn starts_segment(before: &str) -> bool {
    !before.ends_with(char::is_alphanumeric)
        && !before.ends_with(['@', '_'])
        && !before
            .strip_suffix('.')
            .is_some_and(|prefix| prefix.ends_with(|c: char| c.is_ascii_digit()))
}

fn ends_segment(rest: &str) -> bool {
    !rest.starts_with(char::is_alphanumeric)
        && !rest.starts_with(['[', '@', '_'])
        && !rest
            .strip_prefix(['.', '-'])
            .is_some_and(|suffix| suffix.starts_with(|c: char| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, name: &str) -> Model {
        Model {
            id: id.into(),
            name: name.into(),
            efforts: vec![],
            synthetic_default: false,
            resolved_id: None,
            fast: false,
        }
    }

    #[test]
    fn exact_ids_win_over_short_names() {
        let models = [model("claude-opus-4-6", "Claude Opus 4.6"), model("opus", "Opus")];
        assert_eq!(resolve(&models, "opus", true), Ok("opus"));
        assert_eq!(resolve(&models, "Opus", true), Ok("opus"));
    }

    #[test]
    fn matches_case_insensitive_words_in_ids_and_labels() {
        let models = [model("gemini-4-neon", "Gemini 4 Neon"), model("gpt-6.2", "GPT 6.2 Sol")];
        assert_eq!(resolve(&models, "NEON", true), Ok("gemini-4-neon"));
        assert_eq!(resolve(&models, "GEMINI-4-NEON", true), Ok("gemini-4-neon"));
        assert_eq!(resolve(&models, "6.2 sol", true), Ok("gpt-6.2"));
        assert_eq!(
            resolve(&models, "neo", true),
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
            resolve(&models, "flash", true),
            Err(UnknownModel::Ambiguous(vec!["gemini-3-flash", "gemini-4-flash"]))
        );
    }

    #[test]
    fn accepts_an_aliases_resolved_id() {
        let mut opus = model("opus", "Opus");
        opus.resolved_id = Some("claude-opus-4-6".into());
        assert_eq!(resolve(&[opus], "claude-opus-4-6", true), Ok("claude-opus-4-6"));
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
            resolve(&models, "Kimi K3.1Pro", false),
            Err(UnknownModel::Ambiguous(vec![ids[1], ids[3]]))
        );
        assert_eq!(
            resolve(&models, "kimi k3", false),
            Err(UnknownModel::Ambiguous(vec![ids[0], ids[2]]))
        );
        assert_eq!(
            resolve(&models, "kimi", false),
            Err(UnknownModel::Ambiguous(ids.to_vec()))
        );
        assert_eq!(
            resolve(&models, "Kimi-K3.1-Pro", false),
            Err(UnknownModel::Ambiguous(vec![ids[1], ids[3]]))
        );
        assert_eq!(resolve(&models[0..2], "kimi-k3.1-pro", false), Ok(ids[1]));
    }

    #[test]
    fn incomplete_catalogs_do_not_expand_full_ids() {
        let models = [
            model("gpt-6.1-sol", "GPT 6.1 Sol"),
            model("gpt-6.1-terra", "GPT 6.1 Terra"),
        ];
        assert!(matches!(
            resolve(&models, "gpt-6.1", false),
            Err(UnknownModel::NoMatch(_))
        ));
        assert_eq!(resolve(&models, "sol", false), Ok("gpt-6.1-sol"));
        let astra = [model("gpt-6-astra", "GPT 6 Astra")];
        assert_eq!(
            resolve(&astra, "gpt-6", false),
            Err(UnknownModel::NoMatch(vec!["gpt-6-astra"]))
        );
        let codex = [model("o3-mini", "o3 mini"), model("o3-pro", "o3 pro")];
        assert_eq!(
            resolve(&codex[..1], "o3", false),
            Err(UnknownModel::NoMatch(vec!["o3-mini"]))
        );
        assert_eq!(
            resolve(&codex, "o3", false),
            Err(UnknownModel::NoMatch(vec!["o3-mini", "o3-pro"]))
        );
    }

    #[test]
    fn a_segment_cannot_end_inside_a_version_date_or_bracket_suffix() {
        let kimi = [model("opencode/kimi-k3.1-pro", "Kimi K3.1 Pro")];
        for name in ["kimi-k3", "k3", "Kimi K3", "Kimi K31Pro"] {
            assert_eq!(
                resolve(&kimi, name, false),
                Err(UnknownModel::NoMatch(vec!["opencode/kimi-k3.1-pro"]))
            );
        }
        assert_eq!(resolve(&kimi, "Kimi K3.1Pro", false), Ok("opencode/kimi-k3.1-pro"));
        let models = [
            model("claude-opus-5-5-20261101", "Claude Opus 5.5-20261101"),
            model("claude-opus-5-5[1m]", "Claude Opus 5.5[1m]"),
        ];
        assert!(matches!(
            resolve(&models, "claude-opus-5-5", true),
            Err(UnknownModel::NoMatch(_))
        ));
        assert!(matches!(
            resolve(&models, "Opus 5.5", true),
            Err(UnknownModel::NoMatch(_))
        ));
    }

    #[test]
    fn the_synthetic_default_uses_its_resolved_id_but_real_aliases_win() {
        let mut default = model("default", "Default");
        default.resolved_id = Some("gemini-4-neon".into());
        default.synthetic_default = true;
        assert_eq!(resolve(&[default], "Default", true), Ok("gemini-4-neon"));

        let mut opus = model("opus", "Opus");
        opus.resolved_id = Some("claude-opus-5-5".into());
        let models = [opus];
        assert_eq!(resolve(&models, "Claude-Opus-5-5", false), Ok("claude-opus-5-5"));
        assert_eq!(resolve(&models, "opus", false), Ok("opus"));
    }

    #[test]
    fn segment_matches_do_not_split_at_alias_id_or_decimal_boundaries() {
        let models = [
            model("claude-opus-4-6@20261101", "Claude Opus 4 6@20261101"),
            model("pro_sample", "Pro_sample"),
            model("codestral_latest", "Codestral_latest"),
            model("sonnet@preview", "Sonnet@preview"),
            model("gemini-2.5-flash", "Gemini 2.5 Flash"),
        ];
        for name in ["Claude Opus 4 6", "pro", "latest", "preview", "sonnet", "5 flash"] {
            assert!(
                matches!(resolve(&models, name, false), Err(UnknownModel::NoMatch(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn a_complete_catalog_accepts_only_known_effort_suffixes_on_listed_ids() {
        let models = [model("gemini-4-pro", "Gemini 4 Pro")];
        assert_eq!(resolve(&models, "gemini-4-pro-high", true), Ok("gemini-4-pro-high"));
        for name in ["gemini-4-pro-fast", "gemini-4-neon-high"] {
            assert!(
                matches!(resolve(&models, name, true), Err(UnknownModel::NoMatch(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn a_complete_catalog_matches_shortened_id_shaped_names() {
        let models = [
            model("claude-opus-4-6-thinking", "Claude Opus 4.6 Thinking"),
            model("gpt-oss-120b-medium", "GPT OSS 120B Medium"),
        ];
        assert_eq!(
            resolve(&models, "claude-opus-4-6", true),
            Ok("claude-opus-4-6-thinking")
        );
        assert_eq!(resolve(&models, "gpt-oss-120b", true), Ok("gpt-oss-120b-medium"));
        assert!(matches!(
            resolve(&models, "gpt-oss-120b", false),
            Err(UnknownModel::NoMatch(_))
        ));
    }
}
