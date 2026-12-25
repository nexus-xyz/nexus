//! `signInEngine` and `signOutEngine`, for `calls.rs`: an app on the person's own computer says whose service this is.
//! [`crate::kept_sign_in`] keeps the sign-in when the app asks for it.

use nexus_protocol::args::{SignInAnswer, SignInEngineArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;

use super::calls::{Answer, Client, failed, ok, read};
use crate::kept_sign_in::NotDone;
use crate::server::{Peer, Server};

/// Whether a client at `peer` can ask this host to keep a sign-in.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    let service = server.local.as_ref().filter(|_| peer == Peer::Local);
    service.is_some_and(|host| host.own_account().kept().is_some())
}

fn not_done(error: NotDone) -> ErrorObject {
    match error {
        NotDone::Account(reason) => ErrorObject::new("invalid_request", reason),
        NotDone::StillKept(reason) => failed(reason),
    }
}

impl Client {
    pub(super) async fn sign_in_engine(&self, args: SignInEngineArgs) -> Answer {
        let gateway = args.gateway.trim().trim_end_matches('/').to_owned();
        let org = args.org.trim().to_owned();
        for (param, value) in [("gateway", &gateway), ("org", &org)] {
            if value.is_empty() {
                let error = ErrorObject::new("invalid_request", format!("{param} is empty."));
                return Err(error.with_param(param));
            }
        }
        let (token, keep) = (args.token, args.keep);
        let kept = self
            .server
            .local
            .as_ref()
            .and_then(|host| host.own_account().kept().cloned());
        let Some(kept) = kept else {
            let signed_in = self.server.sign_in_account(&gateway, token.expose(), &org);
            signed_in.map_err(|reason| not_done(NotDone::Account(reason)))?;
            let store_error =
                keep.then(|| "This engine keeps no sign-in, so it signs you out when it stops.".to_owned());
            return ok::<ops::SignInEngine>(&SignInAnswer { store_error });
        };
        let server = self.server.clone();
        // Off the async threads: the credential store can be slow.
        let store_error = read(self.workbench(), move |_| {
            let keep = keep.then_some((gateway.as_str(), token.expose()));
            kept.change(keep, || server.sign_in_account(&gateway, token.expose(), &org))
                .map_err(not_done)
        });
        ok::<ops::SignInEngine>(&SignInAnswer {
            store_error: store_error.await?,
        })
    }

    pub(super) async fn sign_out_engine(&self) -> Answer {
        let server = self.server.clone();
        let store_error = read(self.workbench(), move |_| {
            let kept = server
                .local
                .as_ref()
                .and_then(|host| host.own_account().kept().cloned());
            match kept {
                Some(kept) => kept.change(None, || server.sign_out_account()).map_err(not_done),
                None => Ok(None),
            }
        });
        ok::<ops::SignOutEngine>(&SignInAnswer {
            store_error: store_error.await?,
        })
    }
}
