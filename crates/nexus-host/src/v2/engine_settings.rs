//! The `engineSettings` operations, for `calls.rs` and `commands.rs`: [`crate::engine_settings`] does the work.
//!
//! Only the app's own service has them, and only for a client on this computer: a hook runs any command there. A server
//! and a cloud machine have none of these settings, and Gateway relays no call to them.

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;

use super::calls::{Answer, Client, args, ok, read};
use crate::engine_settings::EngineSettings;
use crate::gateway::HeadlessHost;
use crate::server::{Peer, Server};

/// The host whose settings a client at `peer` may read and change.
pub(super) fn offered(server: &Server, peer: Peer) -> Option<&std::sync::Arc<HeadlessHost>> {
    let host = server.local.as_ref().filter(|_| peer == Peer::Local)?;
    host.settings().map(|_| host)
}

impl Client {
    pub(super) fn settings_here(&self, call: &str) -> Answer<std::sync::Arc<HeadlessHost>> {
        offered(&self.server, self.peer).cloned().ok_or_else(|| {
            let message = format!("This Nexus host does not offer {call} here.");
            ErrorObject::new("unknown_call", message)
        })
    }

    /// Runs `work` on the settings, off the async threads: it reads the file, and can wait for another process.
    async fn on_settings<T: Send + 'static>(
        &self,
        call: &str,
        work: impl FnOnce(&EngineSettings, &nexus_workbench::Workbench) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let host = self.settings_here(call)?;
        read(self.workbench(), move |workbench| {
            let settings = host.settings().ok_or_else(|| super::calls::failed("No settings."))?;
            work(settings, workbench)
        })
        .await
    }

    pub(super) async fn engine_settings(&self, call: Call) -> Answer {
        let name = call.call;
        self.settings_here(&name)?;
        let Empty {} = args::<ops::GetEngineSettings>(call.args)?;
        let settings = self.on_settings(&name, |settings, _| settings.read()).await?;
        ok::<ops::GetEngineSettings>(&settings)
    }

    pub(super) async fn change_engine_settings(&self, call: Call) -> Answer {
        let change = args::<ops::UpdateEngineSettings>(call.args)?;
        let changed = self.on_settings(&call.call, |settings, workbench| settings.change(change, workbench));
        ok::<ops::UpdateEngineSettings>(&changed.await?)
    }
}
