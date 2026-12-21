//! What runs before sign-out drops the token, while it still works (`gateway::set_before_sign_out`): this computer's
//! notification device is revoked (`path_notices.rs`).

use nexus_client::Client;

/// Runs before each sign-out.
pub(crate) async fn before(gateway: &str, client: &Client) {
    crate::path_notices::sign_out(gateway, client).await;
}
