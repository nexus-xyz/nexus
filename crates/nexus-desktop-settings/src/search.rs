//! Settings search, as the Nexus app's (`ui/src/components/nexus-ui/settings-navigation.ts`, `searchSettings`). It
//! finds a setting by its destination's name, its own label, its keywords or its description. Settings' own search
//! field and the search palette (Ctrl+K) both read it.
//!
//! The index is the registry (`map.rs`): the Nexus app's destinations and fields, with their stable
//! anchors. Only what this account sees enters it. A hit names the section here that draws the setting, or, for a
//! destination this build does not draw (Slack), the browser page that does.

use nexus_desktop_ui::settings_fields::AccountField;

use crate::map::{Dest, Group, SettingsSection, Visibility, nav};

/// A setting a query found (`SettingsSearchResult`).
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub dest: Dest,
    /// The section here that draws it; None when the browser does.
    pub section: Option<SettingsSection>,
    /// The field's stable anchor; None for a destination's own row.
    pub anchor: Option<&'static str>,
    account_field: Option<AccountField>,
    pub label: &'static str,
    pub description: &'static str,
    /// The nav row, its tab when the destination is one, then the setting when the hit is one: "This computer ›
    /// Gateway address", "Model access › Providers".
    pub breadcrumb: Vec<&'static str>,
}

impl Hit {
    pub fn requires_sign_in(&self) -> bool {
        self.account_field.is_some() || self.section.is_none_or(SettingsSection::needs_account)
    }
}

/// Accents off a Latin letter (the Nexus app's NFKD and mark strip, for the letters people type).
fn fold(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' | 'į' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// Lower case, accents off, and every run of other characters one space (`normalize`).
fn normalize(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars().flat_map(char::to_lowercase).map(fold) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Within a bounded edit distance (`near`): one edit under 7 letters, two from 7. Words under 4 letters must match.
fn near(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() < 4 || a.len() > 32 {
        return false;
    }
    let limit = if a.len() < 7 { 1 } else { 2 };
    if a.len().abs_diff(b.len()) > limit {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diagonal = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let previous = row[j];
            row[j] = (row[j] + 1)
                .min(row[j - 1] + 1)
                .min(diagonal + usize::from(a[i - 1] != b[j - 1]));
            diagonal = previous;
        }
        if row.iter().min().is_some_and(|&least| least > limit) {
            return false;
        }
    }
    row[b.len()] <= limit
}

/// Every destination and setting the query names, best first (`searchSettings`). Spelling slips count only when
/// nothing matches as typed.
pub fn search(query: &str, visibility: &Visibility) -> Vec<Hit> {
    let normalized = normalize(&query.chars().take(200).collect::<String>());
    if normalized.is_empty() {
        return Vec::new();
    }
    let terms: Vec<&str> = normalized.split(' ').collect();
    let mut matches: Vec<(u32, bool, Hit)> = Vec::new();
    for (group, rows) in nav(visibility) {
        let group_label = if group == Group::Global {
            "Global"
        } else {
            group.label()
        };
        for dest in rows {
            // This build's names: the row, then the tab when the destination is one ("Model access › Providers").
            let page = dest.title();
            let row = dest.row();
            let context = normalize(&format!("{group_label} {} {page} {}", dest.label(), row.title()));
            let fields = dest.fields(visibility);
            for field in std::iter::once(None).chain(fields.iter().map(Some)) {
                let shown = field.map_or(page, |field| field.label);
                let label = normalize(shown);
                let keywords = normalize(&field.map_or(dest.keywords(), |field| field.keywords).join(" "));
                let description = normalize(field.map_or(dest.description(visibility), |field| field.description));
                let joined = format!("{label} {keywords} {description} {context}");
                let tokens: Vec<&str> = joined.split(' ').collect();
                let mut score = if label == normalized { 100 } else { 0 };
                let mut fuzzy = false;
                let found = terms.iter().all(|term| {
                    if label.contains(term) {
                        score += 40;
                    } else if keywords.contains(term) {
                        score += 25;
                    } else if description.contains(term) || context.contains(term) {
                        score += 10;
                    } else if tokens.iter().any(|token| near(term, token)) {
                        score += 1;
                        fuzzy = true;
                    } else {
                        return false;
                    }
                    true
                });
                if !found {
                    continue;
                }
                let mut breadcrumb = vec![row.title()];
                breadcrumb.extend((row != dest).then_some(page));
                breadcrumb.extend(field.map(|field| field.label));
                // A destination drawn in the browser has no section here, even for its fields.
                let section = dest
                    .first_for(visibility)
                    .and_then(|first| field.map_or(Some(first), |field| field.section));
                matches.push((
                    score,
                    fuzzy,
                    Hit {
                        dest,
                        section,
                        anchor: field.map(|field| field.anchor).or_else(|| dest.target()),
                        account_field: field.and_then(|field| field.account),
                        label: shown,
                        description: field.map_or(dest.description(visibility), |field| field.description),
                        breadcrumb,
                    },
                ));
            }
        }
    }
    if matches.iter().any(|(_, fuzzy, _)| !fuzzy) {
        matches.retain(|(_, fuzzy, _)| !fuzzy);
    }
    // Stable: equal scores keep the nav's order.
    matches.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
    matches.into_iter().map(|(_, _, hit)| hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_bounds_the_edit_distance() {
        assert!(near("gatewy", "gateway"));
        assert!(near("gatweay", "gateway"));
        assert!(!near("gat", "gate"));
        assert!(!near("gtwy", "gateway"));
    }
}
