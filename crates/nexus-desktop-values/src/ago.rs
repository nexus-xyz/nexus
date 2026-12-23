//! How long ago something was, and the few date sums the lists need, on RFC 3339 times, without a date crate.

pub type Seconds = i64;

pub fn now() -> Seconds {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Seconds since 1970 of `2026-10-18T09:30:00Z` (or with `.123` or an offset); none when it is not one.
pub fn parse(iso: &str) -> Option<Seconds> {
    let b = iso.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |from: usize, len: usize| iso.get(from..from + len)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, s) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut offset = 0;
    let rest = &iso[19..];
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign @ ('+' | '-')) = rest.chars().next() {
        let parts: Vec<i64> = rest[1..].split(':').filter_map(|p| p.parse().ok()).collect();
        let minutes = parts.first().copied().unwrap_or(0) * 60 + parts.get(1).copied().unwrap_or(0);
        offset = if sign == '+' { minutes * 60 } else { -minutes * 60 };
    }
    Some(days * 86_400 + h * 3600 + mi * 60 + s - offset)
}

/// "Oct 18".
pub fn month_day(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = iso
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .filter(|m| (1..=12).contains(m));
    let day = iso.get(8..10).and_then(|d| d.parse::<u32>().ok());
    match (month, day) {
        (Some(m), Some(d)) => format!("{} {d}", MONTHS[m - 1]),
        _ => String::new(),
    }
}

/// A short age for the Updated column: "now", "5m", "2h", "3d", then the day ("Oct 18") (`shortAgo`).
pub fn short_ago(iso: &str, now: Seconds) -> String {
    let Some(then) = parse(iso) else {
        return String::new();
    };
    let seconds = (now - then).max(0);
    match seconds {
        s if s < 60 => "now".into(),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s if s < 30 * 86_400 => format!("{}d", s / 86_400),
        _ => month_day(iso),
    }
}
