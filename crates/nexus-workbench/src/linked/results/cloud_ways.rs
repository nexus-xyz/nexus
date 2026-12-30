//! Cloud children's results on their way to their parent. A cloud result travels in a wait's answer as a local one
//! does: it is carried with that answer's receipt, and the tool result that holds the answer confirms it
//! (`Workbench::tool_result_logged`). Only then does its cursor (`cloud_children.delivered_seq`) move. A wait that is
//! cut, replaced or dropped puts it back, so the next wait answers with it again.

use std::sync::Weak;

use super::{Carried, Links, SessionResult, Slot, WaitGuard, Way};
use crate::Live;

/// The receipt of a wait that a newer wait replaced before it could carry its cloud results. It confirms nothing.
pub(crate) const SUPERSEDED: &str = "r_0";

impl WaitGuard {
    /// The receipt of the wait this guard holds.
    pub(crate) fn receipt(&self) -> String {
        format!("r_{}", self.id)
    }

    /// The wait answered: dropping the guard puts nothing back.
    pub(crate) fn disarm(mut self) {
        self.armed = false;
    }
}

impl Links {
    /// The parent sent cloud child `id` a message. `after` is the child's last turn end before it: only a later one can
    /// answer the message.
    pub(crate) fn messaged_cloud(&mut self, id: &str, after: i64) {
        self.messaged.insert(id.into(), after);
    }

    /// The turn end that the answer to the parent's last message to cloud child `id` comes after. None: the parent sent
    /// it none since this app started.
    pub(crate) fn cloud_messaged_after(&self, id: &str) -> Option<i64> {
        self.messaged.get(id).copied()
    }

    /// Closes `parent_id`'s wait with `receipt` and puts the cloud `results` (each with whether it is the session's
    /// end) on their way in its answer. False when that wait is no longer the parent's: the results stay unread.
    pub(crate) fn carry_cloud(&mut self, parent_id: &str, receipt: &str, results: &[(SessionResult, bool)]) -> bool {
        let Some(slot) = self.slots.get_mut(parent_id).filter(|slot| slot.receipt == receipt) else {
            return false;
        };
        slot.open = false;
        for (result, end) in results {
            self.carried.insert(
                result.key(),
                Carried {
                    parent: parent_id.into(),
                    seq: result.seq,
                    way: Way::Wait(receipt.into()),
                    cloud_end: Some(*end),
                },
            );
        }
        true
    }

    /// For an `any` wait whose cloud half answered first: once its local half went away and put back what it carried,
    /// a closed wait over `covered` that carries the cloud `results`. Its receipt, or None when a newer wait took the
    /// parent's place meanwhile.
    pub(crate) fn carry_cloud_after_local(
        &mut self,
        parent_id: &str,
        run: Weak<Live>,
        covered: &[String],
        results: &[(SessionResult, bool)],
    ) -> Option<String> {
        if self.slots.contains_key(parent_id) {
            return None;
        }
        self.next += 1;
        let id = self.next;
        let receipt = format!("r_{id}");
        self.slots.insert(
            parent_id.into(),
            Slot {
                id,
                run,
                receipt: receipt.clone(),
                covered: covered.to_vec(),
                open: true,
                results: Vec::new(),
                setup_authority: None,
                used: 0,
                notify: Default::default(),
            },
        );
        self.carry_cloud(parent_id, &receipt, results).then_some(receipt)
    }
}
