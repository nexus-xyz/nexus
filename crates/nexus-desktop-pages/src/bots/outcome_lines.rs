//! A bot's agent ends each turn with a line for Gateway: `OUTCOME: …`, or `OUTCOME: QUIET …` for a turn with nothing
//! to say. Gateway reads that line as the run's outcome and leaves it out of the reply it posts (`reply_in` in its bot
//! prompt). The chat leaves it out the same way, so the person reads the agent's answer and not the protocol line.

use nexus_workbench::event::WbEvent;

/// How the agent starts its outcome line, as Gateway reads it.
const OUTCOME: &str = "OUTCOME:";

/// `event` as the chat shows it. The agent's own text (no `parent`) loses each line that starts with [`OUTCOME`] once
/// trimmed, and is then trimmed. None when that leaves nothing. Every other event, a sub-agent's text included, is kept
/// as it is.
pub(super) fn without_outcome(event: WbEvent) -> Option<WbEvent> {
    let WbEvent::Text { id, text, parent: None } = event else {
        return Some(event);
    };
    if !text.lines().any(is_outcome) {
        return Some(WbEvent::Text { id, text, parent: None });
    }
    let kept: Vec<&str> = text.lines().filter(|line| !is_outcome(line)).collect();
    let kept = kept.join("\n");
    let kept = kept.trim();
    (!kept.is_empty()).then(|| WbEvent::Text {
        id,
        text: kept.to_string(),
        parent: None,
    })
}

fn is_outcome(line: &str) -> bool {
    line.trim().starts_with(OUTCOME)
}
