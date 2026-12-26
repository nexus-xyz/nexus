//! A custom ACP agent's approved artwork, decoded. `nexus_desktop_ui::profile_mark` draws it.

use std::sync::Arc;

use sha2::{Digest, Sha256};

/// Two images are equal when their size and pixels are.
#[derive(Clone)]
pub struct ProfileImage {
    key: [u8; 32],
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
}

impl ProfileImage {
    /// `rgba` has four bytes for each pixel, row by row.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let mut hash = Sha256::new();
        hash.update(width.to_le_bytes());
        hash.update(height.to_le_bytes());
        hash.update(&rgba);
        Self {
            key: hash.finalize().into(),
            width,
            height,
            rgba: rgba.into(),
        }
    }

    /// The hash of its size and pixels.
    pub fn key(&self) -> [u8; 32] {
        self.key
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

impl PartialEq for ProfileImage {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for ProfileImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProfileImage({}x{})", self.width, self.height)
    }
}
