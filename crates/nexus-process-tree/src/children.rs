//! Whether a process runs a program of its own, on Windows. A terminal there has no foreground group and no session to
//! read, so a program typed into a shell shows only as the shell's child.
//!
//! Windows never clears a dead parent's id from its children, and gives that id out again. So a process that names the
//! shell as its parent is the shell's child only when it started after the shell. Without this check, a stranger could
//! look like a program in the shell for as long as the computer runs.

/// One process in the system's list.
struct Listed {
    pid: u32,
    parent: u32,
    /// How many threads it has. A process that ended has none, and stays listed while another holds on to it.
    threads: u32,
}

/// Whether `listed` holds a running child of `pid`. `started` gives a process's start time. Without the start time of
/// both, a process is no child.
fn holds_child(pid: u32, mut listed: impl Iterator<Item = Listed>, started: impl Fn(u32) -> Option<u64>) -> bool {
    let Some(since) = started(pid) else {
        return false;
    };
    listed.any(|process| {
        process.parent == pid
            && process.pid != pid
            && process.threads > 0
            && started(process.pid).is_some_and(|at| at >= since)
    })
}

/// Whether `pid` has a child process that runs now. An error: Windows gave no list of its processes.
#[cfg(windows)]
pub fn has_child(pid: u32) -> std::io::Result<bool> {
    Ok(holds_child(pid, os::Processes::now()?, os::started))
}

#[cfg(windows)]
mod os {
    #![allow(unsafe_code)]

    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE};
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

    /// When `pid` started, in 100 ns steps. None when it is gone, or when Windows does not let this process read it.
    pub(super) fn started(pid: u32) -> Option<u64> {
        // SAFETY: OpenProcess accepts any process id.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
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
        (read != 0).then_some((u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: u32 = 40;

    /// Whether the shell, which started at 100, has a child in a list with this one process.
    fn with(process: Listed, started: Option<u64>) -> bool {
        holds_child(SHELL, [process].into_iter(), |pid| {
            if pid == SHELL { Some(100) } else { started }
        })
    }

    fn child() -> Listed {
        Listed {
            pid: 41,
            parent: SHELL,
            threads: 1,
        }
    }

    #[test]
    fn a_program_that_the_shell_started_is_its_child() {
        assert!(with(child(), Some(100)));
        assert!(!with(Listed { parent: 7, ..child() }, Some(200)), "of another process");
    }

    #[test]
    fn what_could_look_like_a_child_for_good_is_none() {
        assert!(!with(child(), Some(99)), "its real parent had the shell's id before");
        assert!(!with(Listed { threads: 0, ..child() }, Some(200)), "it ended");
        assert!(!with(child(), None), "its start time cannot be read");
        assert!(!holds_child(SHELL, [child()].into_iter(), |_| None), "nor the shell's");
    }
}
