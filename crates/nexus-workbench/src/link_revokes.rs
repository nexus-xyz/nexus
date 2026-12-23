//! Project links writes that a window called back (#2427).
//!
//! A window sends its project links write to the background service with a token. When the window leaves the account
//! while the write waits for the store, it revokes the token (`wb_project_links_revoke`). The write asks for the token
//! under the store's lock, as [`crate::Workbench::set_project_links_while`] does for the local route, so a revoked write
//! writes nothing.
use std::collections::VecDeque;
use std::sync::Mutex;

/// How many revoked tokens the service keeps. A write waits for the store for seconds at most, so a revoke matters only
/// briefly; the oldest go first.
const KEPT: usize = 256;

/// The tokens windows revoked, newest last.
#[derive(Default)]
pub struct LinkRevokes(Mutex<VecDeque<String>>);

impl LinkRevokes {
    /// The window behind `token` left: its write, if it has not run yet, writes nothing.
    pub fn revoke(&self, token: String) {
        let Ok(mut revoked) = self.0.lock() else {
            return;
        };
        if revoked.len() == KEPT {
            revoked.pop_front();
        }
        revoked.push_back(token);
    }

    /// Whether the window behind `token` revoked it. A poisoned lock reads as revoked: no write the service cannot
    /// check runs.
    pub fn revoked(&self, token: &str) -> bool {
        self.0
            .lock()
            .map_or(true, |revoked| revoked.iter().any(|kept| kept == token))
    }
}
