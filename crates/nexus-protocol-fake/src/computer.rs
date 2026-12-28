//! Sessions on a person's computer: Gateway's side, which keeps them while the computer is offline, and the engine's
//! side on a connection it opened itself.

use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::calls::Effect;
use crate::{FakeServer, Follows, not_found, text};

/// The calls on a session that Gateway answers without the computer. A new message waits there.
const WITHOUT_COMPUTER: &[&str] = &[
    "getSession",
    "listSessionEvents",
    "watchSession",
    "getTurn",
    "sendSessionMessage",
];

fn offline() -> ErrorObject {
    ErrorObject::new("computer_offline", "The computer is offline.").with_param("session")
}

impl FakeServer {
    /// Refuses a call that needs a session's computer, while it is offline.
    pub(crate) fn needs_computer(&self, name: &str, args: &Value) -> Result<(), ErrorObject> {
        let session = self.session(&text(args, "session"));
        let away = session.is_ok_and(|session| session.offline());
        if away && !WITHOUT_COMPUTER.contains(&name) {
            return Err(offline());
        }
        Ok(())
    }

    /// `{machine, online}`: a computer connects or goes away. `{machine, off: true}`: its remote control goes off.
    pub(crate) fn computer(&mut self, change: &Value) {
        let machine = &change["machine"];
        let of = self
            .sessions
            .iter()
            .filter(|(_, session)| session.row["where"]["machine"] == *machine);
        let ids: Vec<String> = of.map(|(id, _)| id.clone()).collect();
        for id in ids {
            if change["off"] == true {
                self.sessions.remove(&id);
                self.end_watches(&id, |_| true, &access_revoked());
            } else {
                self.set_online(&id, change["online"] == true);
            }
        }
    }

    fn set_online(&mut self, id: &str, online: bool) {
        let Ok(session) = self.session_mut(id) else { return };
        session.row["where"]["online"] = online.into();
        if !online {
            return self.end_watches(id, |follows| *follows != Follows::Events, &offline());
        }
        // The first message that waited starts. The others wait for its turn, as on any engine.
        if session.running.is_some() || session.held.is_empty() {
            return;
        }
        let held = std::mem::take(&mut session.held);
        if let Some((turn, text)) = held.into_iter().next() {
            self.run(Effect::Store {
                session: id.to_owned(),
                event: json!({"kind": "user", "text": text}),
                turn: None,
            });
            self.run(Effect::Store {
                session: id.to_owned(),
                event: json!({"kind": "turnStart", "turnId": turn}),
                turn: Some(turn),
            });
        }
    }

    /// Ends the subscriptions to a session that follow what `which` picks.
    pub(crate) fn end_watches(&mut self, session: &str, which: impl Fn(&Follows) -> bool, error: &ErrorObject) {
        for sub in self.subs(session, which) {
            self.watches.remove(&sub);
            let frame = json!({"event": "subscriptionEnded", "sub": sub, "payload": {"error": error}});
            self.push(frame, None, None);
        }
    }

    /// The turn that Gateway already gave a message that waited there. An app never names one.
    pub(crate) fn given_turn(&self, turn: Option<String>) -> Result<Option<String>, ErrorObject> {
        if turn.is_some() && !self.connects_out {
            return Err(ErrorObject::new("invalid_request", "Only Gateway names a message's turn.").with_param("turn"));
        }
        Ok(turn)
    }

    /// Whether this connection may know the session. Gateway sees only what remote control includes, and Gateway shows
    /// a computer's sessions to nobody but their owner.
    pub(crate) fn shows(&self, session: &crate::engine::Session) -> bool {
        let on_computer = session.row["where"].get("online").is_some();
        !(self.connects_out && session.not_included) && !(self.guest && on_computer)
    }

    pub(crate) fn shown(&self, id: &str) -> Result<&crate::engine::Session, ErrorObject> {
        self.session(id).and_then(|session| {
            if self.shows(session) {
                Ok(session)
            } else {
                Err(not_found(id))
            }
        })
    }
}

fn access_revoked() -> ErrorObject {
    ErrorObject::new("access_revoked", "Remote control is off on that computer.")
}
