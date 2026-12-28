//! The core protocol's `listFolders`, by [`crate::dirs`].

use nexus_protocol::folders::{Folder, ListFoldersAnswer};

use super::{Found, Problem};
use crate::api::Api;
use crate::dirs::Dir;

impl Api {
    /// `listFolders`.
    pub async fn list_folders(&self, path: String) -> Found<ListFoldersAnswer> {
        let listed = self.dirs(path).await;
        let listed = listed.map_err(|reason| Problem::argument("path", reason))?;
        let folder = |dir: Dir| Folder {
            name: dir.name,
            branch: dir.branch,
            project: dir.project_id,
        };
        Ok(ListFoldersAnswer {
            path: listed.path,
            branch: listed.branch,
            project: listed.project_id,
            folders: listed.dirs.into_iter().map(folder).collect(),
            truncated: listed.truncated,
        })
    }
}
