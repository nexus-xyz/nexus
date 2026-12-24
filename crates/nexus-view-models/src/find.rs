//! What the sidebar's find field keeps, and how the search palette ranks.

/// Whether every word of `query` is inside one of `fields`, in any case ("nexus fix" finds the fix sessions of the
/// nexus project). Nothing typed matches all.
pub fn matches(query: &str, fields: &[&str]) -> bool {
    let fields: Vec<String> = fields.iter().map(|field| field.to_lowercase()).collect();
    words(query)
        .iter()
        .all(|word| fields.iter().any(|field| field.contains(word.as_str())))
}

/// The words of a query, folded for comparing.
fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// How well `query` matches `text` in the search palette: 1 exact, ~0.9 prefix, ~0.8 word start, 0.65
/// inside, 0.5 every word inside, else none. `query` is in lower case.
pub fn score(text: &str, query: &str) -> Option<f32> {
    let text = text.to_lowercase();
    if text == query {
        Some(1.)
    } else if text.starts_with(query) {
        Some(0.9)
    } else if text
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query))
    {
        Some(0.8)
    } else if text.contains(query) {
        Some(0.65)
    } else if query.split_whitespace().all(|word| text.contains(word)) {
        Some(0.5)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn scores_rank_exact_then_prefix_then_inside() {
        assert_eq!(score("Wiki", "wiki"), Some(1.));
        assert!(score("Wikipedia", "wiki") > score("My wiki", "wiki"));
        assert!(score("My wiki", "wiki") > score("mywiki", "wiki"));
        assert_eq!(score("Usage", "zzz"), None);
    }
}
