//! Changes that count once, however often they go out.

use futures::FutureExt as _;
use futures::future::LocalBoxFuture;
use nexus_protocol::ops::Operation;
use nexus_protocol_client::{CallError, Client};

/// How many times a message goes out when the server does not answer. Each has the same key, so it is taken once.
const TRIES: usize = 3;

/// Makes a change, again when its answer is lost: the key makes it count once. The first call takes its place in the
/// order now, before this returns.
pub fn change<O: Operation + 'static>(
    client: &Client,
    args: O::Args,
) -> LocalBoxFuture<'static, Result<O::Answer, CallError>>
where
    O::Args: 'static,
    O::Answer: 'static,
{
    let client = client.clone();
    let mut answer = Box::pin(client.call::<O>(&args));
    async move {
        let mut tries = 1;
        loop {
            match answer.await {
                Err(CallError::Lost | CallError::TimedOut) if tries < TRIES => {
                    tries += 1;
                    answer = Box::pin(client.call::<O>(&args));
                }
                answer => return answer,
            }
        }
    }
    .boxed_local()
}
