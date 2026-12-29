//! Cloud children's results on their way to their parent. A cloud result travels in a wait's answer as a local one
//! does: it is carried with that answer's receipt, and the tool result that holds the answer confirms it
//! ([`Workbench::tool_result_logged`]). Only then does its cursor (`cloud_children.delivered_seq`) move. A wait that is
//! cut, replaced or dropped puts it back, so the next wait answers with it again.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Carried, Links, ResultKey, SessionResult, Slot, WaitGuard, Way};
use crate::Workbench;

/// The receipt of a wait that a newer wait replaced before it could carry its cloud results. It confirms nothing.
pub(crate) const SUPERSEDED: &str = "r_0";

impl Workbench {
    /// Opens a wait of `parent_id` over its cloud children `covered` alone. It replaces the parent's wait before it.
    pub(crate) fn open_cloud_wait(&self, parent_id: &str, covered: &[String]) -> WaitGuard {
        let run = self
            .live(parent_id)
            .map(|live| Arc::downgrade(&live))
            .unwrap_or_default();
        self.open_slot(parent_id, run, covered.to_vec()).0
    }

    /// Answers the cloud wait `guard` with `results`: its receipt, or None when a newer wait replaced it.
    pub(crate) fn answer_cloud_wait(&self, mut guard: WaitGuard, results: &[(SessionResult, bool)]) -> Option<String> {
        guard.armed = false;
        let receipt = format!("r_{}", guard.id);
        self.carry_cloud(&guard.parent, &receipt, results).then_some(receipt)
    }

    /// Closes `parent_id`'s wait with `receipt` and puts the cloud `results` (each with whether it is the session's
    /// end) on their way in its answer. False when that wait is no longer the parent's: the results stay unread.
    pub(crate) fn carry_cloud(&self, parent_id: &str, receipt: &str, results: &[(SessionResult, bool)]) -> bool {
        {
            let mut links = self.links();
            let Links { carried, slots, .. } = &mut *links;
            let Some(slot) = slots.get_mut(parent_id).filter(|slot| slot.receipt == receipt) else {
                return false;
            };
            slot.open = false;
            carry(carried, parent_id, receipt, results);
        }
        self.emit_summary(parent_id);
        true
    }

    /// For an `any` wait whose cloud half answered first: once its local half went away and put back what it carried,
    /// a closed wait over `covered` that carries the cloud `results`. Its receipt, or None when a newer wait took the
    /// parent's place meanwhile.
    pub(crate) fn carry_cloud_after_local(
        &self,
        parent_id: &str,
        covered: &[String],
        results: &[(SessionResult, bool)],
    ) -> Option<String> {
        let run = self
            .live(parent_id)
            .map(|live| Arc::downgrade(&live))
            .unwrap_or_default();
        let receipt = {
            let mut links = self.links();
            if links.slots.contains_key(parent_id) {
                return None;
            }
            links.next += 1;
            let id = links.next;
            let receipt = format!("r_{id}");
            links.slots.insert(
                parent_id.into(),
                Slot {
                    id,
                    run,
                    receipt: receipt.clone(),
                    covered: covered.to_vec(),
                    open: false,
                    results: Vec::new(),
                    setup_authority: None,
                    used: 0,
                    notify: Default::default(),
                },
            );
            carry(&mut links.carried, parent_id, &receipt, results);
            receipt
        };
        self.emit_summary(parent_id);
        Some(receipt)
    }
}

fn carry(carried: &mut HashMap<ResultKey, Carried>, parent_id: &str, receipt: &str, results: &[(SessionResult, bool)]) {
    for (result, end) in results {
        carried.insert(
            result.key(),
            Carried {
                parent: parent_id.into(),
                seq: result.seq,
                way: Way::Wait(receipt.into()),
                cloud_end: Some(*end),
            },
        );
    }
}
