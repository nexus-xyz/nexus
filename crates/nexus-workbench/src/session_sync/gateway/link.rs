//! What the device link asks of this backend (LINK.md): who this computer is, its signatures, and whether a phone is
//! one of the person's verified holders, from the cached directory.

use super::*;
use crate::session_sync::LinkAccess;

impl GatewayBackend {
    pub(super) fn access(&self) -> Option<LinkAccess> {
        let token = self.client.options().api_key.clone()?;
        if self.computer_scope.tenant_id.is_empty() {
            return None;
        }
        Some(LinkAccess {
            gateway: self.computer_scope.gateway.clone(),
            tenant_id: self.computer_scope.tenant_id.clone(),
            person_id: self.computer_scope.person_id.clone(),
            token,
            client: self
                .client
                .options()
                .client
                .clone()
                .unwrap_or_else(|| "nexus-link".to_string()),
        })
    }

    /// Signs the link's two kinds of message: `auth` bytes over a handshake hash, and the Gateway proof text.
    pub(super) fn sign_link(&self, message: &[u8]) -> Option<[u8; 64]> {
        if message.starts_with(b"nexus-link-auth-v1\n") {
            return self.device.sign_link_auth(message);
        }
        let text = std::str::from_utf8(message).ok()?;
        text.starts_with("nexus-link-gateway-v1\n")
            .then(|| self.device.sign(text))
    }

    /// The phone's signing key when the directory names it a holder other than this device. A device the cached
    /// directory does not know, dialing from `source`, reads it again (`cache::Cache::may_refresh`); a known phone's
    /// recheck (`source` None) never does.
    pub(super) async fn phone_key(&self, device: &str, source: Option<&str>) -> Option<[u8; 32]> {
        let find = |trusted: &Trusted| {
            trusted
                .holders
                .iter()
                .find(|holder| holder.id == device && holder.id != trusted.me.id)
                .and_then(|holder| holder.keys.signing)
        };
        let trusted = self.directory_cached().await.ok()?;
        if let Some(key) = find(&trusted) {
            return Some(key);
        }
        let again = self.directory_again(source?).await?.ok()?;
        find(&again)
    }
}
