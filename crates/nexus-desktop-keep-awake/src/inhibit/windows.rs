//! The thread's execution state. Debug with `powercfg /requests`.
#![allow(unsafe_code)]

use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE, SetThreadExecutionState,
};

pub struct Inhibitor {
    previous: EXECUTION_STATE,
}

impl Inhibitor {
    pub fn acquire(display: bool) -> Result<Self, String> {
        let mut flags = ES_CONTINUOUS | ES_SYSTEM_REQUIRED;
        if display {
            flags |= ES_DISPLAY_REQUIRED;
        }
        // SAFETY: the call takes flags by value and only changes this thread's execution state.
        let previous = unsafe { SetThreadExecutionState(flags) };
        if previous == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Self { previous })
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        // SAFETY: as above; this restores the state the thread had before `acquire`.
        unsafe { SetThreadExecutionState(self.previous) };
    }
}
