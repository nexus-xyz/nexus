//! Windows: a handle that a child gets by number, such as one end of a pipe named on its command line.

#![allow(unsafe_code)]

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle};

use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

/// Lets the children started from now on inherit `handle`. The handle keeps its number in the child.
///
/// Every child started while the flag is set inherits it, so drop the handle right after the spawn that needs it.
pub fn inheritable(handle: &impl AsHandle) -> io::Result<()> {
    let raw = handle.as_handle().as_raw_handle();
    // SAFETY: the borrow keeps the handle open for the call.
    if unsafe { SetHandleInformation(raw, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
