//! IOKit power assertions. Debug with `pmset -g assertions`.
#![allow(unsafe_code)]

use objc2_core_foundation::CFString;
use objc2_io_kit::{
    IOPMAssertionCreateWithName, IOPMAssertionID, IOPMAssertionRelease, kIOPMAssertionLevelOn, kIOReturnSuccess,
};

use super::REASON;

pub struct Inhibitor(Vec<IOPMAssertionID>);

impl Inhibitor {
    pub fn acquire(display: bool) -> Result<Self, String> {
        // Assertions made before a failure are released when `held` drops.
        let mut held = Self(Vec::new());
        if display {
            held.assert("PreventUserIdleDisplaySleep")?;
        }
        held.assert("PreventUserIdleSystemSleep")?;
        Ok(held)
    }

    fn assert(&mut self, kind: &'static str) -> Result<(), String> {
        let kind = CFString::from_static_str(kind);
        let name = CFString::from_str(REASON);
        let mut id: IOPMAssertionID = 0;
        // SAFETY: both strings outlive the call, and `id` is a valid place for the new assertion's id.
        let result = unsafe { IOPMAssertionCreateWithName(Some(&kind), kIOPMAssertionLevelOn, Some(&name), &mut id) };
        if result != kIOReturnSuccess {
            return Err(format!("IO error: {result:#010x}"));
        }
        self.0.push(id);
        Ok(())
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        for id in self.0.drain(..) {
            IOPMAssertionRelease(id);
        }
    }
}
