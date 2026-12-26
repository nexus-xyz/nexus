//! The fake clock: milliseconds since 2026-12-21T07:00:00Z, written as RFC 3339 with milliseconds, as JavaScript's
//! `Date.toISOString` writes them.

/// The clock's start, in milliseconds since 1970.
const START_MS: i64 = 1_797_836_400_000;

/// The time `ms` milliseconds after the start.
pub fn time(ms: u64) -> String {
    let total = START_MS + i64::try_from(ms).unwrap_or(i64::MAX - START_MS);
    let (days, rest) = (total.div_euclid(86_400_000), total.rem_euclid(86_400_000));
    let (year, month, day) = civil(days);
    let (hour, minute) = (rest / 3_600_000, rest / 60_000 % 60);
    let (second, milli) = (rest / 1000 % 60, rest % 1000);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
}

/// Whether `text` is a time as the wire writes one: RFC 3339 in UTC, such as `2026-12-21T07:00:00Z`.
pub fn is_time(text: &str) -> bool {
    let Some((time, rest)) = text.split_at_checked(19) else {
        return false;
    };
    let shape = time
        .bytes()
        .zip(*b"0000-00-00T00:00:00")
        .all(|(byte, like)| match like {
            b'0' => byte.is_ascii_digit(),
            like => byte == like,
        });
    let fraction = rest
        .strip_suffix('Z')
        .map(|rest| rest.strip_prefix('.').unwrap_or(rest));
    shape && fraction.is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The calendar date of a day number since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_the_start_and_a_later_day() {
        assert_eq!(super::time(0), "2026-12-21T07:00:00.000Z");
        assert!(super::is_time(&super::time(0)) && super::is_time("2026-12-21T07:00:00Z"));
        assert!(!super::is_time("tomorrow") && !super::is_time("2026-12-21T07:00:00+01:00"));
        // 11 days and 17 hours on: over a year's end.
        assert_eq!(super::time((11 * 24 + 17) * 3_600_000 + 1), "2027-01-02T00:00:00.001Z");
    }
}
