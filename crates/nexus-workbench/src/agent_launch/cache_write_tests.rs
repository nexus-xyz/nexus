use super::*;
use crate::event::CacheWrites;

fn writes(total: u64, five_minute: u64, one_hour: u64) -> Usage {
    Usage {
        cache_write_tokens: total,
        cache_writes: Some(CacheWrites {
            five_minute_tokens: five_minute,
            one_hour_tokens: one_hour,
        }),
        ..Usage::default()
    }
}

#[test]
fn each_lifetime_counts_at_its_multiple() {
    assert_eq!(cache_write_input(&writes(1_000, 1_000, 0), FIVE_MINUTE_WRITE), 1_250.0);
    assert_eq!(cache_write_input(&writes(1_000, 0, 1_000), FIVE_MINUTE_WRITE), 2_000.0);
    assert_eq!(cache_write_input(&writes(1_000, 400, 600), FIVE_MINUTE_WRITE), 1_700.0);
}

#[test]
fn writes_with_no_lifetime_count_at_the_rate_asked() {
    let usage = Usage {
        cache_write_tokens: 1_000,
        ..Usage::default()
    };
    assert_eq!(cache_write_input(&usage, FIVE_MINUTE_WRITE), 1_250.0);
    assert_eq!(cache_write_input(&usage, ONE_HOUR_WRITE), 2_000.0);
    // Part split, part not: only the rest counts at the rate asked.
    assert_eq!(cache_write_input(&writes(1_000, 0, 600), ONE_HOUR_WRITE), 2_000.0);
    assert_eq!(cache_write_input(&writes(1_000, 0, 600), FIVE_MINUTE_WRITE), 1_700.0);
}

#[test]
fn a_split_above_the_total_is_not_counted_twice() {
    assert_eq!(cache_write_input(&writes(500, 0, 1_000), ONE_HOUR_WRITE), 2_000.0);
}

#[test]
fn the_bound_is_never_below_the_price() {
    for (total, five_minute, one_hour) in [(0, 0, 0), (1_000, 0, 0), (1_000, 300, 0), (1_000, 0, 1_000), (7, 3, 4)] {
        let usage = writes(total, five_minute, one_hour);
        assert!(cache_write_input(&usage, ONE_HOUR_WRITE) >= cache_write_input(&usage, FIVE_MINUTE_WRITE));
    }
}
