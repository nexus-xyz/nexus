//! A build that brings its own host must be able to read it before Gateway gets the first message.

use std::io::ErrorKind;

use nexus_remote::install::Source;
use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::Error;

/// Only these causes can enter a saved start. The path and the system error stay on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalHostError {
    Missing,
    Unreadable,
}

impl LocalHostError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Missing => "The local nexus-host file is missing. Restore it and try again.",
            Self::Unreadable => "Nexus cannot read the local nexus-host file. Check the file and its permissions.",
        }
    }
}

fn failure(error: std::io::Error) -> Error {
    Error::LocalHost(match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => LocalHostError::Missing,
        _ => LocalHostError::Unreadable,
    })
}

/// Check the upload input, not whether a host for another platform runs here. Never open a pipe or device.
pub(super) async fn check(source: &Source) -> crate::Result<()> {
    if let Source::Local { path } = source {
        if !fs::metadata(path).await.map_err(failure)?.is_file() {
            return Err(Error::LocalHost(LocalHostError::Unreadable));
        }
        fs::File::open(path).await.map_err(failure)?;
    }
    Ok(())
}
