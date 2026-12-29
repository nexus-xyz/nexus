//! `signInEngine` and `signOutEngine`, for `calls.rs`: an app on the person's own computer says whose service this is.
//! [`crate::kept_sign_in`] keeps the sign-in when the app asks for it.

use std::sync::Arc;

use nexus_protocol::args::{SignInAnswer, SignInEngineArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use nexus_workbench::session_choice::sign_in_identity;
use nexus_workbench::signed_out::{AccountStop, LIMIT};
use tokio::runtime::Handle;

use super::calls::{Answer, Client, failed, ok, read};
use crate::kept_sign_in::{KeptSignIn, NotDone};
use crate::server::{Peer, Server};

/// Whether a client at `peer` can ask this host to keep a sign-in.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    let service = server.local.as_ref().filter(|_| peer == Peer::Local);
    service.is_some_and(|host| host.own_account().kept().is_some())
}

/// Whether this host was started with the one Gateway it signs in to.
pub(super) fn has_fixed_gateway(server: &Server, peer: Peer) -> bool {
    let service = server.local.as_ref().filter(|_| peer == Peer::Local);
    service.is_some_and(|host| host.own_account().gateway().is_some())
}

fn not_done(error: NotDone) -> ErrorObject {
    match error {
        NotDone::Account(reason) => ErrorObject::new("invalid_request", reason),
        NotDone::StillKept(reason) => failed(reason),
    }
}

/// What the store did not do, and the code of an error that the person can do something about.
fn said(error: Option<String>, store: Option<Arc<KeptSignIn>>, still_running: Vec<String>) -> SignInAnswer {
    let broken = error.is_some() && store.is_some_and(|store| store.store_is_broken());
    SignInAnswer {
        store_error: match broken {
            true => Some(nexus_desktop_core::secrets::BROKEN.to_owned()),
            false => error,
        },
        store_error_code: broken.then(|| "store_unreadable".to_owned()),
        still_running,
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
        // Before anything changes: the earlier sign-in and the kept one stay.
        if let Some(host) = &self.server.local {
            let known = host.own_account().check_gateway(&gateway);
            known.map_err(|reason| ErrorObject::new("other_gateway", reason).with_param("gateway"))?;
        }
        let (server, runtime) = (self.server.clone(), Handle::current());
        // Off the async threads: the credential store can be slow, and the agents of someone else end first.
        let answer = read(self.workbench(), move |_| {
            let host = server.local.as_ref();
            let kept = host.and_then(|host| host.own_account().kept().cloned());
            let identity = sign_in_identity(args.token.expose());
            let someone_else = host.zip(args.person.as_deref()).is_some_and(|(host, person)| {
                let now = host.signed_in().1;
                now != identity && !host.own_account().is_persons(&now, person)
            });
            // Known to be the same person: the sign-in before stays for the runs started on it. Without a person, an
            // older app's, nothing is kept.
            let same_person = host.zip(args.person.as_deref()).is_some_and(|(host, person)| {
                let now = host.signed_in().1;
                !now.is_empty() && host.own_account().is_persons(&now, person)
            });
            let mut still_running = Vec::new();
            let mut apply = || {
                let sign_in = || server.sign_in_account(&gateway, args.token.expose(), &org, same_person);
                match someone_else {
                    true => without_agents(&server, &runtime, &mut still_running, sign_in),
                    false => sign_in(),
                }
            };
            let keep = args.keep.then_some((gateway.as_str(), args.token.expose()));
            let store = kept.clone();
            let store_error = match kept {
                Some(kept) => kept.change(keep, apply),
                None => apply().map_err(NotDone::Account).map(|()| {
                    let said = "This engine keeps no sign-in, so it signs you out when it stops.";
                    keep.map(|_| said.to_owned())
                }),
            };
            let store_error = store_error.map_err(not_done)?;
            if let Some((host, person)) = host.zip(args.person) {
                host.own_account().set_person(identity, person);
            }
            Ok(said(store_error, store, still_running))
        });
        ok::<ops::SignInEngine>(&answer.await?)
    }

    pub(super) async fn sign_out_engine(&self) -> Answer {
        let (server, runtime) = (self.server.clone(), Handle::current());
        let answer = read(self.workbench(), move |_| {
            let host = server.local.as_ref();
            let kept = host.and_then(|host| host.own_account().kept().cloned());
            let mut still_running = Vec::new();
            let mut apply = || without_agents(&server, &runtime, &mut still_running, || server.sign_out_account());
            let store = kept.clone();
            let store_error = match kept {
                Some(kept) => kept.end(apply),
                None => apply().map_err(NotDone::Account).map(|()| None),
            };
            let store_error = store_error.map_err(not_done)?;
            Ok(said(store_error, store, still_running))
        });
        ok::<ops::SignOutEngine>(&answer.await?)
    }
}

/// Stops the agents of the accounts, then runs `change`. The account is still there while they end, so Gateway hears
/// that each run ended. No agent of an account starts in between.
fn without_agents(
    server: &Server,
    runtime: &Handle,
    still_running: &mut Vec<String>,
    change: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let stop = runtime.block_on(AccountStop::begin(server.api.workbench(), LIMIT));
    *still_running = stop.still_running().to_vec();
    change()
}
