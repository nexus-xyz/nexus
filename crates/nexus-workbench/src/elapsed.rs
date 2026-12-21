//! How long ago a moment was, in words.

/// "just now", "2 min ago", "3 h ago", "4 days ago": how long before `now` a moment `at` was, rounded down.
pub fn ago(at: i64, now: i64) -> String {
    let minutes = now.saturating_sub(at).max(0) / 60_000;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        1440..2880 => "1 day ago".into(),
        _ => format!("{} days ago", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn a_moment_reads_in_whole_units_rounded_down() {
        let now = 10 * 24 * 60 * 60_000;
        assert_eq!(ago(now - 5_000, now), "just now");
        assert_eq!(ago(now + 5_000, now), "just now", "a moment ahead of this clock");
        assert_eq!(ago(now - 150_000, now), "2 min ago");
        assert_eq!(ago(now - 3 * 60 * 60_000 - 1, now), "3 h ago");
        assert_eq!(ago(now - 30 * 60 * 60_000, now), "1 day ago");
        assert_eq!(ago(now - 4 * 24 * 60 * 60_000, now), "4 days ago");
    }
}
