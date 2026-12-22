//! What the sidebar's find field keeps.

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
