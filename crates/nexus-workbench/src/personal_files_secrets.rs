//! Whether a personal file holds a key, a token or a password, so it stays on this computer.

/// Whether `text` holds a key, a token or a password: a provider key (`sk-…`), a GitHub, Slack, AWS or Nexus token, a
/// private key block, a password in a URL (`postgres://user:pass@host`), a netrc password, or a value given to a name
/// that says it is secret (`API_TOKEN=…`, `"aws_secret_access_key": "…"`).
pub fn looks_secret(text: &str) -> bool {
    text.contains("PRIVATE KEY-----")
        || text.split(|c: char| !token_char(c)).any(token_shaped)
        || url_password(text)
        || netrc_password(text)
        || secret_assignment(text)
}

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// A word that starts like a provider's key and has enough after it, with a digit.
fn token_shaped(word: &str) -> bool {
    const SHAPES: [(&str, usize); 12] = [
        ("sk-", 20),
        ("ghp_", 20),
        ("gho_", 20),
        ("ghu_", 20),
        ("ghs_", 20),
        ("ghr_", 20),
        ("github_pat_", 22),
        ("xoxb-", 10),
        ("xoxp-", 10),
        ("AKIA", 16),
        ("nxs_", 16),
        ("nxsa_", 16),
    ];
    SHAPES.iter().any(|(start, rest)| {
        word.strip_prefix(start)
            .is_some_and(|tail| tail.len() >= *rest && tail.chars().any(|c| c.is_ascii_digit()))
    })
}

/// A URL with a password before its host, in any scheme: `postgres://app:pw@db`, `redis://:pw@cache`.
fn url_password(text: &str) -> bool {
    text.match_indices("://").any(|(at, _)| {
        let rest = &text[at + 3..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | '`' | '<' | '>'))
            .unwrap_or(rest.len());
        rest[..end]
            .rsplit_once('@')
            .and_then(|(user, _)| user.split_once(':'))
            .is_some_and(|(_, password)| real_value(password))
    })
}

/// A netrc entry with a password: `machine <host>`, then `login`, `account`, `port` or `password` pairs, on one line
/// or many. Prose that says "machine" and "password" does not have this shape.
fn netrc_password(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.iter().enumerate().any(|(at, word)| {
        *word == "machine"
            && words.get(at + 1).is_some_and(|host| host_like(host))
            && words[(at + 2).min(words.len())..]
                .chunks(2)
                .take_while(|pair| matches!(pair, ["login" | "account" | "port" | "password", _]))
                .any(|pair| pair[0] == "password" && real_value(pair[1]))
    })
}

fn host_like(word: &str) -> bool {
    (word.contains('.') || word == "localhost")
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// A value given to a name that says it is secret: `API_TOKEN=…`, `password = …`, `"client_secret": "…"`. Only `=`,
/// or `:` before a quoted value, counts, so prose (`Token: see the docs`) does not.
fn secret_assignment(text: &str) -> bool {
    text.char_indices()
        .filter(|(_, c)| matches!(c, '=' | ':'))
        .any(|(at, sep)| {
            let (before, after) = (&text[..at], &text[at + 1..]);
            // A comparison or an arrow, not an assignment.
            if sep == '=' && (after.starts_with(['=', '>']) || before.ends_with(['=', '!', '<', '>'])) {
                return false;
            }
            let Some(kind) = name_kind(name_before(before)) else {
                return false;
            };
            let after = after.trim_start_matches([' ', '\t']);
            let value = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let inner = &after[1..];
                    &inner[..inner.find(quote).unwrap_or(inner.len())]
                }
                _ if sep == ':' => return false,
                _ => after
                    .split(char::is_whitespace)
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches([',', ';']),
            };
            secret_value(value, kind)
        })
}

/// The name just before an `=` or a `:`, without its quotes or a flag's dashes: `"api_key"` gives `api_key`.
fn name_before(before: &str) -> &str {
    let before = before.trim_end_matches([' ', '\t']).trim_end_matches(['"', '\'']);
    let len: usize = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .map(char::len_utf8)
        .sum();
    before[before.len() - len..].trim_start_matches('-')
}

#[derive(Clone, Copy)]
enum Kind {
    Password,
    Key,
}

/// What a name says its value is. `DB_PASSWORD` and `SecretAccessKey` name a secret; `TOKEN_URL` and `KEY_FILE` name
/// where one is, and `MAX_TOKENS` names a number.
fn name_kind(name: &str) -> Option<Kind> {
    const ABOUT: [&str; 22] = [
        "file", "path", "dir", "url", "uri", "endpoint", "name", "id", "env", "var", "type", "header", "field",
        "length", "len", "count", "size", "ttl", "expiry", "prefix", "hint", "format",
    ];
    let words = name_words(name);
    if words.last().is_none_or(|last| ABOUT.contains(&last.as_str())) {
        return None;
    }
    let has = |set: &[&str]| words.iter().any(|word| set.contains(&word.as_str()));
    if has(&["password", "passwd", "passphrase"]) {
        Some(Kind::Password)
    } else if has(&["secret", "token", "key", "apikey"]) {
        Some(Kind::Key)
    } else {
        None
    }
}

/// `name` in lower-case words, split at `_`, `-`, `.` and a lower-to-upper step: `awsSecret_KEY` gives `aws`,
/// `secret`, `key`.
fn name_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    for part in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut word = String::new();
        let mut lower_before = false;
        for c in part.chars() {
            if c.is_ascii_uppercase() && lower_before {
                words.push(std::mem::take(&mut word));
            }
            lower_before = c.is_ascii_lowercase() || c.is_ascii_digit();
            word.push(c.to_ascii_lowercase());
        }
        if !word.is_empty() {
            words.push(word);
        }
    }
    words
}

/// Whether `value`, given to a secret name, looks like the secret itself. A path or a URL is where one is. A key or a
/// token has a letter and a digit, or is long; a password is at least six characters.
fn secret_value(value: &str, kind: Kind) -> bool {
    let long = value.chars().count();
    real_value(value)
        && !value.starts_with(['/', '~', '.'])
        && !value.contains("://")
        && match kind {
            Kind::Password => long >= 6,
            Kind::Key => {
                value.chars().any(|c| c.is_ascii_alphabetic())
                    && (long >= 20 || (long >= 8 && value.chars().any(|c| c.is_ascii_digit())))
            }
        }
}

/// Whether `value` is a real value: not empty, not a placeholder (`<token>`, `your-key-here`, `xxxx`), and not a
/// reference to a value held elsewhere (`$TOKEN`, `${{ secrets.TOKEN }}`, `os.environ["TOKEN"]`, `process.env.TOKEN`,
/// `GITHUB_TOKEN`).
fn real_value(value: &str) -> bool {
    const PLACEHOLDER_PARTS: [&str; 15] = [
        "your",
        "example",
        "placeholder",
        "changeme",
        "change-me",
        "change_me",
        "redacted",
        "dummy",
        "sample",
        "xxx",
        "***",
        "...",
        "todo",
        "replace",
        "insert",
    ];
    const PLACEHOLDERS: [&str; 14] = [
        "pass",
        "password",
        "secret",
        "token",
        "key",
        "value",
        "true",
        "false",
        "null",
        "none",
        "nil",
        "undefined",
        "empty",
        "hidden",
    ];
    let lower = value.to_ascii_lowercase();
    !value.is_empty()
        && !value.starts_with(['$', '<', '%', '{', '['])
        && !value.contains("${")
        && !value.contains(['(', '['])
        && !PLACEHOLDERS.contains(&lower.as_str())
        && !PLACEHOLDER_PARTS.iter().any(|part| lower.contains(part))
        && !reference(value)
}

/// A dotted name (`process.env.TOKEN`) or a variable's name (`GITHUB_TOKEN`).
fn reference(value: &str) -> bool {
    let ident = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let dotted = value.contains('.') && value.split('.').all(ident);
    let variable = value.contains('_')
        && value
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    dotted || variable
}

#[cfg(test)]
#[path = "personal_files_secrets_tests.rs"]
mod tests;
