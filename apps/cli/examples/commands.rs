//! Emit the default command catalog for docs and release consumers, without configuration or a Gateway.
//! Run `cargo run --locked -p nexus-cli --example commands` from the workspace root.
//! Keep the staff entry when updating the committed catalog from a build without `staff`.

use nexus_cli::{SEMVER, catalog::command_catalog, json::pretty};

fn main() {
    println!("{}", pretty(&command_catalog(SEMVER)));
}
