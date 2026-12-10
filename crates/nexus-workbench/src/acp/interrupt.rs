use super::{Driver, Out, Value, WbEvent, json};

impl Driver {
    pub(super) fn cancel(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        if let Some(session) = self.session.clone() {
            let cancel = json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } });
            out.push(Out::Reply(cancel.to_string()));
        }
        for (request_id, asking) in self.asking.drain() {
            out.push(Driver::answer(
                &asking.rpc,
                json!({ "outcome": { "outcome": "cancelled" } }),
            ));
            out.push(Out::Cancelled { request_id });
        }
        out
    }

    pub(super) fn cancel_on_tool_failure(&mut self, raw: &Value, out: &mut Vec<Out>) {
        if self.tool_failure.is_some() {
            return;
        }
        if let Some(session_id) = self.session.as_deref()
            && let Some(failure) = self.profile.tool_session_failure
            && let Some(text) = failure(raw, session_id, self.agent_temp_dir.as_deref())
        {
            self.own_output();
            self.tool_failure = Some(text.clone());
            out.push(Out::Event(WbEvent::Notice { text }));
            out.extend(self.cancel());
        }
    }
}
