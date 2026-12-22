//! A bot's tool call made inside one turn of its conversation carries that turn's token ([`HEADER`]), which the host
//! gives only to a call the agent made in that turn. Gateway answers 409 [`STARTING`] while the turn's token is still
//! pending; the client then sends the same call again, with the same token and key, for a short while ([`retry`]).

use std::time::Duration;

/// The header with the turn's token.
pub const HEADER: &str = "x-nexus-bot-turn";

/// Gateway's code for a call whose turn has not started on its side yet.
pub const STARTING: &str = "bot_turn_starting";

/// The first wait, doubled after each try up to [`MOST`].
const FIRST: Duration = Duration::from_millis(250);
const MOST: Duration = Duration::from_secs(2);

/// How long a call keeps trying while its turn starts. After that, Gateway's 409 is the call's answer.
pub const LIMIT: Duration = Duration::from_secs(30);

/// The wait before try `tries + 1` of a call whose turn starts, or None when the answer is not that, or the call has
/// tried for [`LIMIT`] (`spent`). The token and the key stay as they were.
pub(crate) fn retry(
    headers: &[(String, String)],
    status: u16,
    body: &[u8],
    tries: u32,
    spent: Duration,
) -> Option<Duration> {
    let stamped = headers.iter().any(|(name, _)| name.eq_ignore_ascii_case(HEADER));
    if !stamped || status != 409 || !code_is_starting(body) {
        return None;
    }
    let wait = FIRST.saturating_mul(2u32.saturating_pow(tries)).min(MOST);
    (spent + wait <= LIMIT).then_some(wait)
}

fn code_is_starting(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .is_ok_and(|body| body["error"]["code"] == STARTING || body["code"] == STARTING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamped() -> Vec<(String, String)> {
        vec![(HEADER.to_string(), "token".to_string())]
    }

    const STARTING_BODY: &[u8] = br#"{"error":{"code":"bot_turn_starting","message":"later"}}"#;

    #[test]
    fn a_stamped_call_waits_longer_each_time_while_its_turn_starts_then_stops() {
        let waits: Vec<_> = (0..5)
            .map(|tries| retry(&stamped(), 409, STARTING_BODY, tries, Duration::ZERO))
            .collect();
        assert_eq!(
            waits,
            [250, 500, 1000, 2000, 2000].map(|ms| Some(Duration::from_millis(ms)))
        );
        assert_eq!(retry(&stamped(), 409, STARTING_BODY, 9, Duration::from_secs(29)), None);
    }

    #[test]
    fn only_a_stamped_call_refused_as_starting_is_sent_again() {
        let other = br#"{"error":{"code":"conflict"}}"#;
        assert_eq!(retry(&stamped(), 409, other, 0, Duration::ZERO), None);
        assert_eq!(retry(&stamped(), 500, STARTING_BODY, 0, Duration::ZERO), None);
        assert_eq!(retry(&[], 409, STARTING_BODY, 0, Duration::ZERO), None);
    }
}
