//! The work of a cloud session's agent, over the core protocol: its tasks, its context, its connection and the project's
//! setup ([`crate::code_run::work`]).
//!
//! Only a session whose log comes over the protocol (`core_log.rs`) goes this way, on a server that offers `agentWork`.
//! Whatever the server does not do goes to the machine over the relay, as before.

use futures::FutureExt as _;
use futures::future::BoxFuture;
use nexus_protocol::hello::Feature;
use nexus_remote::CallError;
use serde_json::Value;

use super::Machines;
use crate::code_run::{Not, UNHEARD, work};
use crate::core_workspace::not_served;

const CALLS: [&str; 6] = [
    "wb_task_stop",
    "wb_task_background",
    "wb_task_output",
    "wb_connection",
    "wb_compact",
    "wb_setup_stop",
];

impl Machines {
    /// `call` with `args` over the protocol, when it is one of these and the session comes that way. The work ends with
    /// None when the server did not do it, so the machine can.
    pub(super) fn work_over_core(
        &self,
        machine: &str,
        call: &str,
        args: &Value,
    ) -> Option<BoxFuture<'static, Option<Result<Value, CallError>>>> {
        if !CALLS.contains(&call) {
            return None;
        }
        let (client, session) = self.over_core(machine, args["threadId"].as_str()?)?;
        if !client.hello()?.features.contains(&Feature::AgentWork) {
            return None;
        }
        let (call, args) = (call.to_owned(), args.clone());
        let done = async move {
            match work(&client, &session, &call, &args).await? {
                Ok(answer) => Some(Ok(answer)),
                Err(Not::Done(Some(error))) if !not_served(&error.code) => Some(Err(CallError::Refused(error.message))),
                Err(Not::Done(_)) => None,
                // The change may have been made, so it never goes the other way too.
                Err(Not::Heard) => Some(Err(CallError::MaybeApplied(UNHEARD.into()))),
            }
        };
        Some(done.boxed())
    }
}

#[cfg(test)]
#[path = "core_work_tests.rs"]
mod tests;
