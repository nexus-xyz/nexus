//! Whether a process runs a program of its own, on Windows. A terminal there has no foreground group and no session to
//! read, so a program typed into a shell shows only as the shell's child.
//!
//! Windows never clears a dead parent's id from its children, and gives that id out again. So a process that names the
//! shell as its parent is the shell's child only when it started after the shell. Without this check, a stranger could
//! look like a program in the shell for as long as the computer runs.

use std::io;

/// One process in the system's list.
#[derive(Clone, Copy)]
struct Listed {
    pid: u32,
    parent: u32,
    /// How many threads it has. A process that ended has none, and stays listed while another holds on to it.
    threads: u32,
}

/// Whether `listed` holds a running child of `pid`. `started` gives a process's start time, and None for one that is
/// gone. An error: no child was found, and a start time could not be read.
fn holds_child(
    pid: u32,
    listed: impl Iterator<Item = Listed>,
    started: impl Fn(u32) -> io::Result<Option<u64>>,
) -> io::Result<bool> {
    let Some(since) = started(pid)? else {
        return Ok(false);
    };
    let mut unread = None;
    for process in listed.filter(|process| process.parent == pid && process.pid != pid && process.threads > 0) {
        match started(process.pid) {
            Ok(Some(at)) if at >= since => return Ok(true),
            Ok(_) => {}
            Err(error) => unread = Some(error),
        }
    }
    unread.map_or(Ok(false), Err)
}

/// Whether `pid` has a child process that runs now. An error: Windows did not let this process read enough to tell.
#[cfg(windows)]
pub fn has_child(pid: u32) -> io::Result<bool> {
    holds_child(pid, os::Processes::now()?, os::started)
}

#[cfg(windows)]
mod os {
    #![allow(unsafe_code)]

    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    use super::Listed;

    /// The system's processes at one moment.
    pub(super) struct Processes {
        snapshot: OwnedHandle,
        entry: PROCESSENTRY32W,
        first: bool,
    }

    impl Processes {
        pub(super) fn now() -> io::Result<Processes> {
            // SAFETY: this snapshot flag ignores the process argument and lists every process.
            let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Processes {
                // SAFETY: the successful call returned an owned snapshot handle.
                snapshot: unsafe { OwnedHandle::from_raw_handle(snapshot) },
                entry: PROCESSENTRY32W {
                    dwSize: u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).map_err(io::Error::other)?,
                    ..Default::default()
                },
                first: true,
            })
        }
    }

    impl Iterator for Processes {
        type Item = Listed;

        fn next(&mut self) -> Option<Listed> {
            let snapshot = self.snapshot.as_raw_handle();
            let found = if std::mem::take(&mut self.first) {
                // SAFETY: the snapshot and entry are valid, and dwSize says how much Windows can write.
                unsafe { Process32FirstW(snapshot, &mut self.entry) }
            } else {
                // SAFETY: the snapshot and sized entry are still valid.
                unsafe { Process32NextW(snapshot, &mut self.entry) }
            };
            (found != 0).then_some(Listed {
                pid: self.entry.th32ProcessID,
                parent: self.entry.th32ParentProcessID,
                threads: self.entry.cntThreads,
            })
        }
    }

    /// When `pid` started, in 100 ns steps. None when it is gone.
    pub(super) fn started(pid: u32) -> io::Result<Option<u64>> {
        // SAFETY: OpenProcess accepts any process id.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            let error = io::Error::last_os_error();
            // What Windows says of an id that no process has.
            let gone = error.raw_os_error().and_then(|code| u32::try_from(code).ok()) == Some(ERROR_INVALID_PARAMETER);
            return if gone { Ok(None) } else { Err(error) };
        }
        // SAFETY: the successful call returned an owned process handle.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: the handle allows this query, and each pointer names a FILETIME that lives past the call.
        let read = unsafe {
            GetProcessTimes(
                process.as_raw_handle(),
                &mut started,
                &mut ended,
                &mut kernel,
                &mut user,
            )
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(
            (u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: u32 = 40;

    /// Whether the shell, which started at 100, has a child in a list with these processes. `started` is theirs.
    fn with(listed: &[Listed], started: fn(u32) -> io::Result<Option<u64>>) -> io::Result<bool> {
        holds_child(SHELL, listed.iter().copied(), |pid| match pid {
            SHELL => Ok(Some(100)),
            pid => started(pid),
        })
    }

    const CHILD: Listed = Listed {
        pid: 41,
        parent: SHELL,
        threads: 1,
    };

    #[test]
    fn a_program_that_the_shell_started_is_its_child() {
        assert!(with(&[CHILD], |_| Ok(Some(100))).expect("read"));
        let stranger = Listed { parent: 7, ..CHILD };
        assert!(!with(&[stranger], |_| Ok(Some(200))).expect("read"));
    }

    #[test]
    fn what_could_look_like_a_child_for_good_is_none() {
        let earlier = with(&[CHILD], |_| Ok(Some(99)));
        assert!(!earlier.expect("read"), "its real parent had the shell's id before");
        let ended = Listed { threads: 0, ..CHILD };
        assert!(!with(&[ended], |_| Ok(Some(200))).expect("read"));
        assert!(!with(&[CHILD], |_| Ok(None)).expect("read"), "gone since the list");
    }

    #[test]
    fn a_start_time_that_cannot_be_read_is_an_error_unless_a_child_was_found() {
        let refused = |_| Err(io::ErrorKind::PermissionDenied.into());
        assert!(with(&[CHILD], refused).is_err());
        assert!(holds_child(SHELL, [CHILD].into_iter(), refused).is_err(), "the shell's");
        let other = Listed { pid: 42, ..CHILD };
        let found = with(&[CHILD, other], |pid| match pid {
            42 => Ok(Some(200)),
            _ => Err(io::ErrorKind::PermissionDenied.into()),
        });
        assert!(found.expect("read"));
    }
}
