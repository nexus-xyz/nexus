//! A model's name from its id.

/// A model as people say it (`modelLabel`): "claude-opus-5-5" and "anthropic/claude-opus-5.5" read "Opus 5.5";
/// anything else as it is, without a provider's prefix.
pub fn model_label(model: &str) -> String {
    let name = model
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(model);
    let name = name.strip_prefix("claude-").unwrap_or(name);
    let name = match name.rsplit_once('-') {
        Some((head, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => name,
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let Some((family, version)) = name.split_once('-') else {
        return name.to_string();
    };
    if family.is_empty() || !family.bytes().all(|b| b.is_ascii_lowercase()) {
        return name.to_string();
    }
    let (major, minor) = match version.split_once(['-', '.']) {
        Some((major, minor)) => (major, Some(minor)),
        None => (version, None),
    };
    if !digits(major) || minor.is_some_and(|minor| !digits(minor)) {
        return name.to_string();
    }
    let mut out = family[..1].to_ascii_uppercase();
    out.push_str(&family[1..]);
    out.push(' ');
    out.push_str(major);
    if let Some(minor) = minor {
        out.push('.');
        out.push_str(minor);
    }
    out
}
