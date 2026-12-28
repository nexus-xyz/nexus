//! Why an agent did not start: the reason a person reads, and a code when an app has its own words for it.

use std::io;

use crate::agent_sandbox::{UNAVAILABLE, Unavailable};
use crate::event::WbEvent;

pub(crate) struct Detail {
    text: String,
    code: Option<&'static str>,
}

impl From<String> for Detail {
    fn from(text: String) -> Self {
        Self { text, code: None }
    }
}

impl From<&io::Error> for Detail {
    fn from(error: &io::Error) -> Self {
        let sandbox = error.get_ref().is_some_and(|error| error.is::<Unavailable>());
        Self {
            text: error.to_string(),
            code: sandbox.then_some(UNAVAILABLE),
        }
    }
}

/// The `error` event of a launch that failed.
pub(crate) fn event(text: String, detail: Option<Detail>) -> WbEvent {
    let code = detail.as_ref().and_then(|detail| detail.code).map(String::from);
    WbEvent::Error {
        text,
        detail: detail.map(|detail| detail.text),
        code,
    }
}
