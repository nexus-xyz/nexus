//! The device trust this computer is pinned to, per person on a Gateway. Gateway's `trust: "gateway"` makes every
//! device it lists a key holder, so a computer moves to it only when the person opts in here
//! ([`KeyStore::trust_gateway`]), new or not. Gateway's answer alone cannot move it. Going back to approvals needs no
//! opt-in, and a later Gateway trust needs a new one.
//!
//! Pins live in `sync_trust_choices`. Earlier builds kept them in `sync_trust_pins` and could write `gateway` there
//! with no opt-in, so that table is dropped: every computer starts on approvals and asks the person once.
use rusqlite::{OptionalExtension, TransactionBehavior, params};

use super::{KeyStore, check};
use crate::session_sync::DeviceTrust;

pub(super) const SCHEMA: &str = "
drop table if exists sync_trust_pins;
create table if not exists sync_trust_choices (
  owner text primary key,
  mode text not null check (mode in ('approvals', 'gateway'))
);
";

fn text(trust: DeviceTrust) -> &'static str {
    match trust {
        DeviceTrust::Approvals => "approvals",
        DeviceTrust::Gateway => "gateway",
    }
}

impl KeyStore {
    /// The trust this computer follows for `owner` when Gateway's device list names `offered`, pinned for the next read.
    /// Approvals is always followed. Gateway is followed only when the pin is Gateway: the person opted in. Otherwise
    /// this computer stays on approvals until the person opts in, a new computer too.
    pub fn settle_trust(&self, owner: &str, offered: DeviceTrust) -> Result<DeviceTrust, &'static str> {
        let mut db = self.lock();
        // Read then write: immediate, so the app and the background service never interleave (see `add_holders`).
        let tx = check(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let pin: Option<String> = check(
            tx.query_row("select mode from sync_trust_choices where owner = ?1", [owner], |row| {
                row.get(0)
            })
            .optional(),
        )?;
        let followed = match (offered, pin.as_deref()) {
            (DeviceTrust::Approvals, _) => DeviceTrust::Approvals,
            (DeviceTrust::Gateway, Some("gateway")) => DeviceTrust::Gateway,
            (DeviceTrust::Gateway, _) => DeviceTrust::Approvals,
        };
        check(tx.execute(
            "insert into sync_trust_choices (owner, mode) values (?1, ?2) on conflict (owner) do update set mode = ?2",
            params![owner, text(followed)],
        ))?;
        check(tx.commit())?;
        Ok(followed)
    }

    /// The person chose, on this computer, to trust Gateway's device list for `owner`.
    pub fn trust_gateway(&self, owner: &str) -> Result<(), &'static str> {
        check(self.lock().execute(
            "insert into sync_trust_choices (owner, mode) values (?1, 'gateway') on conflict (owner) do update set mode = 'gateway'",
            params![owner],
        ))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_sync::trust::Memory;

    const OWNER: &str = "https://gw.test|user_ada";

    #[test]
    fn a_gateway_pin_from_an_earlier_build_does_not_count_as_an_opt_in() {
        // Earlier builds could pin `gateway` with no opt-in. Opening the store drops those pins.
        let db = rusqlite::Connection::open_in_memory().expect("db");
        db.execute_batch(
            "create table sync_trust_pins (owner text primary key, mode text not null);
             insert into sync_trust_pins (owner, mode) values ('https://gw.test|user_ada', 'gateway');",
        )
        .expect("earlier pin");
        let keys = KeyStore::with(db).expect("store");
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        keys.trust_gateway(OWNER).expect("opted in");
        assert_eq!(keys.settle_trust(OWNER, DeviceTrust::Gateway), Ok(DeviceTrust::Gateway));
    }

    /// A memory that relied on approvals: this computer verified a device under them.
    fn relied(keys: &KeyStore, owner: &str) {
        let mut memory = Memory::default();
        let device = nexus_client::e2e::DeviceKey::generate();
        memory.verified.insert(
            "dev_phone".into(),
            crate::session_sync::trust::Keys {
                encryption: device.encryption_key(),
                signing: Some(device.signing_key()),
            },
        );
        keys.remember(owner, &memory).expect("remembered");
    }

    /// A memory that relied on approvals: the person confirmed this computer's approver here.
    fn confirmed_approver(keys: &KeyStore, owner: &str) {
        let approver = nexus_client::e2e::DeviceKey::generate();
        let holder = crate::session_sync::trust::Holder {
            id: "dev_phone".into(),
            keys: crate::session_sync::trust::Keys {
                encryption: approver.encryption_key(),
                signing: Some(approver.signing_key()),
            },
        };
        keys.confirm_approver(owner, "dev_mac", &holder).expect("confirmed");
    }

    #[test]
    fn a_computer_that_only_read_approvals_needs_the_opt_in_for_gateway_trust() {
        // Gateway said approvals, and this computer pinned it, but nothing was ever approved or verified here. Gateway's
        // later trust still waits for the person.
        let keys = KeyStore::in_memory().expect("store");
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Approvals),
            Ok(DeviceTrust::Approvals)
        );
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        keys.trust_gateway(OWNER).expect("opted in");
        assert_eq!(keys.settle_trust(OWNER, DeviceTrust::Gateway), Ok(DeviceTrust::Gateway));
    }

    #[test]
    fn gateway_s_answer_alone_never_moves_a_computer_off_approvals() {
        let keys = KeyStore::in_memory().expect("store");
        relied(&keys, OWNER);
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Approvals),
            Ok(DeviceTrust::Approvals)
        );
        // Gateway now says it vouches for every device: this computer stays on approvals, read after read.
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        // The person opts in here.
        keys.trust_gateway(OWNER).expect("opted in");
        assert_eq!(keys.settle_trust(OWNER, DeviceTrust::Gateway), Ok(DeviceTrust::Gateway));
        // Back to approvals needs nothing, and Gateway trust again needs a new opt-in.
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Approvals),
            Ok(DeviceTrust::Approvals)
        );
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        // Another person on this computer has a pin of their own: their opt-in moves no one else.
        let bob = "https://gw.test|user_bob";
        keys.trust_gateway(bob).expect("bob opted in");
        assert_eq!(keys.settle_trust(bob, DeviceTrust::Gateway), Ok(DeviceTrust::Gateway));
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
    }

    /// The vector the kit's pin checks too (`packages/kit/src/device-trust-pin.ts`). Cases with no memory run once
    /// `settle_trust` drops its new-computer arm: the vector already holds the rule after that.
    #[test]
    fn the_shared_vector_holds_with_approval_memory() {
        let vector: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/device-trust-pin.json")).expect("fixture");
        let mode = |value: &serde_json::Value| match value.as_str() {
            Some("gateway") => DeviceTrust::Gateway,
            Some("approvals") => DeviceTrust::Approvals,
            other => panic!("unknown mode {other:?}"),
        };
        let mut ran = 0;
        for case in vector["cases"].as_array().expect("cases") {
            let name = case["name"].as_str().expect("name");
            let keys = KeyStore::in_memory().expect("store");
            match case["memory"].as_str() {
                Some("verified") => relied(&keys, OWNER),
                Some("anchor") => confirmed_approver(&keys, OWNER),
                _ => continue,
            }
            for step in case["steps"].as_array().expect("steps") {
                let owner = step["owner"]
                    .as_str()
                    .map_or(OWNER.to_string(), |person| format!("https://gw.test|{person}"));
                if step["opt_in"].as_bool() == Some(true) {
                    keys.trust_gateway(&owner).expect("opted in");
                } else {
                    assert_eq!(
                        keys.settle_trust(&owner, mode(&step["offered"])),
                        Ok(mode(&step["followed"])),
                        "{name}"
                    );
                }
            }
            ran += 1;
        }
        assert!(ran >= 4, "the vector's cases with approval memory ran");
    }

    #[test]
    fn a_new_computer_stays_on_approvals_until_the_person_opts_in() {
        let keys = KeyStore::in_memory().expect("store");
        // No pin and no approval history: Gateway's answer alone does not move it, read after read.
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        assert_eq!(
            keys.settle_trust(OWNER, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
        keys.trust_gateway(OWNER).expect("opted in");
        assert_eq!(keys.settle_trust(OWNER, DeviceTrust::Gateway), Ok(DeviceTrust::Gateway));
        // A computer from before the pin, which verified a device under approvals, waits too.
        let older = "https://gw.test|user_cy";
        relied(&keys, older);
        assert_eq!(
            keys.settle_trust(older, DeviceTrust::Gateway),
            Ok(DeviceTrust::Approvals)
        );
    }
}
