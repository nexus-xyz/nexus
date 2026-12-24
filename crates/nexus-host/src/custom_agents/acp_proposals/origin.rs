use uuid::Uuid;

use super::{Access, AcpProposalSurface, Adapter, UNAVAILABLE, owner_epoch};

/// The session in which the app can show a pending proposal.
#[derive(Debug, PartialEq, Eq)]
pub struct AcpProposalOrigin {
    pub session_id: String,
}

impl<A: Access> AcpProposalSurface<A> {
    /// Read the origin without reserving or preparing a review.
    /// This is a display hint. Review and decisions check that the originating run is still live.
    pub async fn pending_origin(&self) -> Result<Option<AcpProposalOrigin>, String> {
        self.work(Adapter::pending_origin).await
    }
}

impl<A: Access> Adapter<A> {
    pub(super) fn pending_origin(&self, surface: Uuid) -> Result<Option<AcpProposalOrigin>, &'static str> {
        let control = self.control.lock().map_err(|_| UNAVAILABLE)?;
        let Some((authority, _)) = control.current().filter(|(_, active)| active.id == surface) else {
            return Ok(None);
        };
        Ok(self
            .proposals
            .pending(owner_epoch(&authority))
            .map(|(_, run)| AcpProposalOrigin {
                session_id: run.origin.session_id().to_owned(),
            }))
    }
}
