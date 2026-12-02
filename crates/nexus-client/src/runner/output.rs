//! A job's output: the secret scrub, the last 64 KB, and the `nexus-result` line.

use serde_json::Value;

use super::protocol::{JobResult, LOG_TAIL_BYTES, REDACTED};

/// The line a script prints to report a result: this word, a space and a JSON object.
pub const RESULT_PREFIX: &str = "nexus-result ";

/// The longest line the runner keeps whole. A longer one is cut here.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// `text` without `secret`. An empty secret removes nothing.
pub fn redact(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, REDACTED)
    }
}

/// [`redact`] for a line that was cut: it also removes a start of the secret left at the end by the cut.
pub fn redact_cut(text: &str, secret: &str) -> String {
    let mut text = redact(text, secret);
    for len in (1..secret.len()).rev() {
        if secret.is_char_boundary(len) && text.ends_with(&secret[..len]) {
            text.truncate(text.len() - len);
            break;
        }
    }
    text
}

/// The last `nexus-result` line's fields. Only text fields are kept; a field of another type, a line that is not a
/// JSON object, or an unknown field is ignored.
pub fn parse_result_line(line: &str) -> Option<JobResult> {
    let json = line.trim_end().strip_prefix(RESULT_PREFIX)?;
    let Value::Object(fields) = serde_json::from_str(json).ok()? else {
        return None;
    };
    let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_string);
    Some(JobResult {
        reference: text("ref"),
        code: text("code"),
        message: text("message"),
        disk: text("disk"),
        memory: text("memory"),
    })
}

/// A job's output as it comes: lines, scrubbed of `secret`. It keeps the last [`LOG_TAIL_BYTES`] and the last result.
#[derive(Debug)]
pub struct Collector {
    secret: String,
    tail: String,
    truncated: bool,
    result: Option<JobResult>,
}

impl Collector {
    pub fn new(secret: &str) -> Collector {
        Collector {
            secret: secret.to_string(),
            tail: String::new(),
            truncated: false,
            result: None,
        }
    }

    /// Takes one line (no newline). Returns what to send and log: the line without the secret.
    pub fn line(&mut self, raw: &[u8], cut: bool) -> String {
        let text = String::from_utf8_lossy(raw);
        let mut line = if cut {
            let mut line = redact_cut(&text, &self.secret);
            line.push_str(" [line cut]");
            line
        } else {
            redact(&text, &self.secret)
        };
        // A result line is read after the scrub, so its message cannot carry the secret either.
        if let Some(result) = parse_result_line(&line) {
            self.result = Some(result);
        }
        self.note(&line);
        line.shrink_to_fit();
        line
    }

    /// Adds a line the runner itself writes (a timeout), to the tail only.
    pub fn note(&mut self, line: &str) {
        self.tail.push_str(line);
        self.tail.push('\n');
        if self.tail.len() > LOG_TAIL_BYTES {
            let mut from = self.tail.len() - LOG_TAIL_BYTES;
            while !self.tail.is_char_boundary(from) {
                from += 1;
            }
            self.tail.drain(..from);
            self.truncated = true;
        }
    }

    /// The tail, whether there was more, and the result.
    pub fn finish(self) -> (String, bool, Option<JobResult>) {
        (self.tail, self.truncated, self.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_removes_every_copy_and_an_empty_secret_removes_nothing() {
        assert_eq!(redact("a tok b tok", "tok"), "a [redacted] b [redacted]");
        assert_eq!(redact("abc", ""), "abc");
    }

    #[test]
    fn a_cut_line_loses_a_secret_that_the_cut_split() {
        assert_eq!(redact_cut("x secr", "secret"), "x ");
        assert_eq!(redact_cut("x secret", "secret"), "x [redacted]");
        assert_eq!(redact_cut("fine", "secret"), "fine");
    }

    #[test]
    fn the_result_line_is_a_prefix_and_a_json_object() {
        let got = parse_result_line(
            r#"nexus-result {"ref":"i-0abc","code":"quota_exceeded","message":"No room","extra":1,"disk":"kept"}"#,
        )
        .expect("ok");
        assert_eq!(got.reference.as_deref(), Some("i-0abc"));
        assert_eq!(got.code.as_deref(), Some("quota_exceeded"));
        assert_eq!(got.disk.as_deref(), Some("kept"));
        assert_eq!(got.memory, None);
        assert_eq!(parse_result_line("nexus-result {}"), Some(JobResult::default()));
        assert_eq!(parse_result_line("nexus-result [1]"), None);
        assert_eq!(parse_result_line("nexus-result not json"), None);
        assert_eq!(parse_result_line("nexus-resultX {}"), None);
        assert_eq!(parse_result_line(" nexus-result {}"), None);
        assert_eq!(
            parse_result_line(r#"nexus-result {"ref":5}"#),
            Some(JobResult::default())
        );
    }

    #[test]
    fn the_last_valid_result_wins_and_the_secret_is_gone_from_it() {
        let mut out = Collector::new("tok");
        out.line(br#"nexus-result {"ref":"first"}"#, false);
        out.line(b"nexus-result broken", false);
        let sent = out.line(br#"nexus-result {"ref":"second","message":"uses tok"}"#, false);
        assert!(!sent.contains("tok"));
        let (_, _, result) = out.finish();
        let result = result.expect("ok");
        assert_eq!(result.reference.as_deref(), Some("second"));
        assert_eq!(result.message.as_deref(), Some("uses [redacted]"));
    }

    #[test]
    fn the_tail_keeps_the_last_64_kb_on_a_character_boundary() {
        let mut out = Collector::new("");
        let line = "é".repeat(1000);
        for _ in 0..100 {
            out.line(line.as_bytes(), false);
        }
        let (tail, truncated, _) = out.finish();
        assert!(truncated);
        assert!(tail.len() <= LOG_TAIL_BYTES);
        assert!(tail.len() > LOG_TAIL_BYTES - 4096);
        assert!(tail.ends_with("é\n"));
    }

    #[test]
    fn the_tail_is_scrubbed() {
        let mut out = Collector::new("boot-123");
        out.line(b"token is boot-123", false);
        let (tail, truncated, _) = out.finish();
        assert_eq!(tail, "token is [redacted]\n");
        assert!(!truncated);
    }
}
