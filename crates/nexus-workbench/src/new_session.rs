//! Whether a new session may start, on a computer whose organization keeps nothing on it.

use crate::{Result, Workbench};

/// Before a start, a subsession, a fork and a side chat ([`crate::Host::refuses_new_sessions`]). Sessions in memory leave
/// nothing on the computer, so they always start. A handoff goes on with the session that it replaces, so it does not ask.
pub(crate) fn check(workbench: &Workbench) -> Result<()> {
    if !workbench.persistent() {
        return Ok(());
    }
    let refusal = workbench.inner.host.refuses_new_sessions();
    refusal.map_or(Ok(()), |why| Err(why.into()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::future::BoxFuture;

    use crate::event::Usage;
    use crate::process::Shell;
    use crate::store::Store;
    use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};

    /// On a computer that keeps nothing.
    struct KeepsNothing;

    impl Host for KeepsNothing {
        fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
            Box::pin(async { panic!("no agent starts here") })
        }
        fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &Usage) -> Option<f64> {
            None
        }
        fn emit(&self, _: Emit) {}
        fn refuses_new_sessions(&self) -> Option<&'static str> {
            Some("nothing is kept here")
        }
    }

    #[tokio::test]
    async fn only_sessions_saved_on_disk_are_refused() {
        let check_with = |store: Store| {
            let config = Config {
                shell: Shell::sh(),
                ..Config::default()
            };
            let workbench = Workbench::new(store, Arc::new(KeepsNothing), config).expect("a workbench");
            super::check(&workbench)
        };
        assert_eq!(check_with(Store::in_memory().expect("a store")), Ok(()));
        let folder = tempfile::tempdir().expect("a folder");
        let saved = Store::open(&folder.path().join("workbench.sqlite3")).expect("a store");
        assert_eq!(check_with(saved), Err("nothing is kept here".into()));
    }
}
