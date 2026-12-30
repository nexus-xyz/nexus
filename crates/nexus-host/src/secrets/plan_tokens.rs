//! What a plan login's token looks like, so that the history keeps none, also after the host starts again. Two shapes, and
//! only whole tokens:
//!
//! - Claude's: `sk-ant-oat01-…`, as `claude setup-token` prints it.
//! - ChatGPT's: a JWT whose own claims name OpenAI's sign-in. Another JWT stays as it is.

use base64::Engine as _;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

const CLAUDE: &str = "sk-ant-oat";
/// `{"` in base64url: how each JWT and its claims begin.
const JWT: &str = "eyJ";
const OPENAI: &[u8] = b"auth.openai.com";

/// The fewest characters of a Claude token after its number, and of a JWT's signature.
const MIN_TAIL: usize = 20;
/// The most characters of one part of a JWT that is read.
const MAX_PART: usize = 16 * 1024;

const BASE64URL: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Whether `text` may hold a token: a cheap look before [`ranges`].
pub(super) fn may_hold(text: &str) -> bool {
    text.contains(CLAUDE) || text.contains(JWT)
}

/// Where the tokens in `text` are, in order.
pub(super) fn ranges(text: &str) -> Vec<(usize, usize)> {
    let mut found = whole(text, CLAUDE, claude_end);
    found.extend(whole(text, JWT, chatgpt_end));
    found.sort_unstable();
    found
}

fn whole(text: &str, start: &str, end_of: fn(&[u8]) -> Option<usize>) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (at, _) in text.match_indices(start) {
        if found.last().is_some_and(|(_, end)| at < *end) {
            continue;
        }
        if let Some(length) = end_of(&text.as_bytes()[at..]) {
            found.push((at, at + length));
        }
    }
    found
}

/// How many characters of base64url `text` begins with, up to `most`.
fn run(text: &[u8], most: usize) -> usize {
    text.iter()
        .take(most)
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        .count()
}

fn claude_end(text: &[u8]) -> Option<usize> {
    let rest = &text[CLAUDE.len()..];
    let numbered = rest.len() > 3 && rest[0].is_ascii_digit() && rest[1].is_ascii_digit() && rest[2] == b'-';
    if !numbered {
        return None;
    }
    let tail = run(&rest[3..], usize::MAX);
    (tail >= MIN_TAIL).then_some(CLAUDE.len() + 3 + tail)
}

fn chatgpt_end(text: &[u8]) -> Option<usize> {
    let head = run(text, MAX_PART);
    let claims_at = head + 1;
    if text.get(head) != Some(&b'.') || !text[claims_at..].starts_with(JWT.as_bytes()) {
        return None;
    }
    let claims = run(&text[claims_at..], MAX_PART);
    let signature_at = claims_at + claims + 1;
    if text.get(claims_at + claims) != Some(&b'.') {
        return None;
    }
    let signature = run(&text[signature_at..], usize::MAX);
    if signature < MIN_TAIL {
        return None;
    }
    let read = BASE64URL.decode(&text[claims_at..claims_at + claims]).ok()?;
    read.windows(OPENAI.len())
        .any(|part| part == OPENAI)
        .then_some(signature_at + signature)
}

#[cfg(test)]
#[path = "plan_tokens_tests.rs"]
mod tests;
