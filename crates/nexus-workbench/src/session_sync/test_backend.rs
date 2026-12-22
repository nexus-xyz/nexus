//! Session sync signed in as someone, for tests where only who it is matters: nothing reaches Gateway.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::{Backend, Batch, ContentKey, ContentPolicy, Identity, Policy};
use crate::Result;

pub(crate) struct SignedIn(pub Identity);

impl Backend for SignedIn {
    fn identity(&self) -> &Identity {
        &self.0
    }
    fn allow_local_cache(&self) -> bool {
        true
    }
    fn policy(&self) -> BoxFuture<'_, Result<Policy>> {
        unreachable!("no Gateway here")
    }
    fn head(&self, _: &str) -> BoxFuture<'_, Result<Option<u64>>> {
        unreachable!("no Gateway here")
    }
    fn key(&self, _: &str, _: Option<u64>, _: ContentPolicy) -> BoxFuture<'_, Result<Arc<dyn ContentKey>>> {
        unreachable!("no Gateway here")
    }
    fn append(&self, _: Batch) -> BoxFuture<'_, Result<u64>> {
        unreachable!("no Gateway here")
    }
    fn delete(&self, _: &str) -> BoxFuture<'_, Result<()>> {
        unreachable!("no Gateway here")
    }
}
