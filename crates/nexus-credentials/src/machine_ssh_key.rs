//! Desktop creates one SSH key per machine on this device. The machine receives the public key.
//! Desktop uses the private key to connect to that machine and removes it when it forgets the machine.

use super::*;

pub const KEY_FILE: &str = "id_ed25519";
/// The folder in Desktop's data folder with one folder per machine. The agent sandbox closes it.
pub const FOLDER: &str = "cloud";
pub const KEY_PATH: &str = "cloud/<machine-id>/id_ed25519";

pub(super) struct MachineSshKey;

impl CredentialKind for MachineSshKey {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[(
            Holder::Device,
            Delivery::File {
                path: KEY_PATH,
                mode: PRIVATE_FILE_MODE,
                pointer_env: None,
            },
        )]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::UntilMachineForgotten
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
