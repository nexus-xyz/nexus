//! The program a process runs, so a prompt can name it.

use std::path::PathBuf;

/// The path of the program `pid` runs: `/proc/<pid>/exe` on Linux, `proc_pidpath` on macOS. None when the process is
/// gone, belongs to another user, or on another platform.
pub fn exe(pid: u32) -> Option<PathBuf> {
    exe_of(pid)
}

#[cfg(target_os = "linux")]
fn exe_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(target_os = "macos")]
fn exe_of(pid: u32) -> Option<PathBuf> {
    crate::macos::exe(pid)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn exe_of(_pid: u32) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    /// This process runs the test's program, and a process that ended runs none.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn names_this_processs_program_and_none_for_an_ended_one() {
        let program = super::exe(std::process::id()).expect("this process's program");
        let expected = std::env::current_exe().expect("current exe");
        assert_eq!(program.file_name(), expected.file_name());
        // A test stand-in, never shipped: it needs no console rule.
        #[allow(clippy::disallowed_methods)]
        let mut child = std::process::Command::new("true")
            .spawn()
            .unwrap_or_else(|e| panic!("true: {e}"));
        let pid = child.id();
        let _ = child.wait();
        assert_eq!(super::exe(pid), None);
    }
}
