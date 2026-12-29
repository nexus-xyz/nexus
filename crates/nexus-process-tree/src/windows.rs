//! A Windows Job Object that holds one agent run's process tree.
//!
//! CI rehearsal for ENG-33843, do not merge.
//!
//! Every process an agent starts joins its job, whatever it does to leave the agent's console or window. The job is
//! made with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: when its last handle closes, Windows ends every process still in it.
//! This process holds that handle. So a stop ([`Job::end`]), a dropped [`Job`], and this process's own end, a crash
//! included, all end the run's tree. Unlike `taskkill /T`, the job never reaches a process outside it, even when a pid
//! was reused.

#![allow(unsafe_code)]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, GetProcessIdOfThread, OpenProcess, OpenThread, PROCESS_SET_QUOTA,
    PROCESS_TERMINATE, ResumeThread, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

/// The exit code each process in a job gets when [`Job::end`] ends it.
const ENDED: u32 = 1;

/// One run's Job Object. Dropping it ends every process still in it.
#[derive(Debug)]
pub struct Job(HANDLE);

// A job handle is a kernel handle: any thread may use it or close it.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    /// A new, unnamed job that ends its processes when its last handle closes.
    pub fn new() -> io::Result<Job> {
        // SAFETY: no security attributes and no name are valid arguments.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Job(handle);
        job.kill_on_close(true)?;
        Ok(job)
    }

    /// Let a completed or renewing probe's processes survive the closing of its job handle.
    pub fn allow_survivors(&self) -> io::Result<()> {
        self.kill_on_close(false)
    }

    fn kill_on_close(&self, enabled: bool) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if enabled {
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        let size = u32::try_from(std::mem::size_of_val(&limits)).map_err(io::Error::other)?;
        // SAFETY: `limits` is the struct this information class names, and `size` is its size.
        let set = unsafe {
            SetInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                size,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Start with the initial thread suspended so the process cannot create children before assignment.
    pub fn suspend(command: &mut std::process::Command) {
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }

    /// Put a suspended process in a new job, then let its initial thread start.
    pub fn attach_suspended(pid: u32) -> io::Result<Self> {
        let job = Self::new()?;
        job.assign(pid)?;
        let thread = initial_thread(pid)?;
        // SAFETY: the owned thread handle has suspend/resume access.
        let previous = unsafe { ResumeThread(thread.as_raw_handle()) };
        match previous {
            1 => Ok(job),
            u32::MAX => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("Windows did not start the suspended agent process.")),
        }
    }

    /// Puts the process `pid` in this job. Processes it starts from then on join the job too.
    pub fn assign(&self, pid: u32) -> io::Result<()> {
        // SAFETY: OpenProcess takes any pid and returns null when it cannot open it.
        let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both handles are open, and the process handle is closed once, here.
        let assigned = unsafe { AssignProcessToJobObject(self.0, process) };
        let error = (assigned == 0).then(io::Error::last_os_error);
        // SAFETY: `process` is open and owned here.
        unsafe { CloseHandle(process) };
        error.map_or(Ok(()), Err)
    }

    /// Ends every process in this job now.
    pub fn end(&self) -> io::Result<()> {
        // SAFETY: the job handle is open for as long as `self` lives.
        if unsafe { TerminateJobObject(self.0, ENDED) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned by this job; closing the last one ends what is left in it.
        unsafe { CloseHandle(self.0) };
    }
}

/// A process started with CREATE_SUSPENDED has only its initial thread until it runs.
fn initial_thread(pid: u32) -> io::Result<OwnedHandle> {
    // SAFETY: this snapshot flag ignores the process argument and lists system threads.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the successful call returned an owned snapshot handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(std::mem::size_of::<THREADENTRY32>()).map_err(io::Error::other)?,
        ..Default::default()
    };
    // SAFETY: the snapshot and entry are valid, and dwSize says how much Windows can write.
    let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
    while found != 0 {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: OpenThread accepts any thread ID. A successful handle pins that thread.
            let thread = unsafe {
                OpenThread(
                    THREAD_QUERY_LIMITED_INFORMATION | THREAD_SUSPEND_RESUME,
                    0,
                    entry.th32ThreadID,
                )
            };
            if thread.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: OpenThread returned an owned handle with query access.
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            // SAFETY: the handle is still open and allows querying its owning process.
            if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } == pid {
                return Ok(thread);
            }
        }
        // SAFETY: the snapshot and sized entry are still valid.
        found = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
    }
    Err(io::Error::other("Windows could not find the suspended agent thread."))
}
