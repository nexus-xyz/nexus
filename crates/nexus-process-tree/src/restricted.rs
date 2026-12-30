//! Windows: a child that runs on a restricted copy of this process's token.
//!
//! The copy keeps the person's groups and the privilege to traverse directories. It lists the same SIDs again as
//! restricting SIDs, plus `NT AUTHORITY\RESTRICTED` (S-1-5-12). Windows checks the token once with its groups and once
//! with its restricting SIDs, and grants only what both allow. So the child reaches everything the person reaches,
//! except what carries a deny entry for RESTRICTED. A process on the person's own token never holds RESTRICTED, so such
//! an entry changes nothing for it.
//!
//! [`close_this_process`] puts that entry on this process's own object, so a restricted child cannot read its memory.

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LocalFree, WAIT_FAILED};
use windows_sys::Win32::Security::Authorization::{
    DENY_ACCESS, EXPLICIT_ACCESS_W, GetSecurityInfo, NO_MULTIPLE_TRUSTEE, SE_KERNEL_OBJECT, SetEntriesInAclW,
    SetSecurityInfo, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    ACL, AllocateAndInitializeSid, CreateRestrictedToken, DACL_SECURITY_INFORMATION, DISABLE_MAX_PRIVILEGE, FreeSid,
    GetTokenInformation, NO_INHERITANCE, PSID, SECURITY_NT_AUTHORITY, SID_AND_ATTRIBUTES, TOKEN_ASSIGN_PRIMARY,
    TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_QUERY, TOKEN_USER, TokenGroups, TokenUser,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess,
    INFINITE, OpenProcessToken, PROCESS_CREATE_THREAD, PROCESS_DUP_HANDLE, PROCESS_INFORMATION, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
};

/// The first argument for the unrestricted sandbox launcher.
pub const LAUNCHER_ARG: &str = "--nexus-agent-sandbox";

/// The well-known SID restricted children carry: `NT AUTHORITY\RESTRICTED`.
pub const RESTRICTED_SID: &str = "S-1-5-12";

const SECURITY_RESTRICTED_CODE_RID: u32 = 12;
const SE_GROUP_ENABLED: u32 = 0x4;
const SE_GROUP_USE_FOR_DENY_ONLY: u32 = 0x10;
const SE_GROUP_INTEGRITY: u32 = 0x20;

/// A handle closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle is open and owned here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// `S-1-5-12`, freed when dropped.
struct RestrictedSid(PSID);

impl RestrictedSid {
    fn new() -> io::Result<Self> {
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: the authority is a valid struct and `sid` receives a SID freed in `drop`.
        let made = unsafe {
            AllocateAndInitializeSid(
                &SECURITY_NT_AUTHORITY,
                1,
                SECURITY_RESTRICTED_CODE_RID,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                &mut sid,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sid))
    }
}

impl Drop for RestrictedSid {
    fn drop(&mut self) {
        // SAFETY: the SID came from AllocateAndInitializeSid.
        unsafe { FreeSid(self.0) };
    }
}

/// A token information class read into a buffer of the size Windows asks for.
fn token_information(token: HANDLE, class: i32) -> io::Result<Vec<u64>> {
    let mut size = 0u32;
    // SAFETY: a null buffer of length 0 asks only for the size.
    unsafe { GetTokenInformation(token, class, std::ptr::null_mut(), 0, &mut size) };
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    // u64 words keep the buffer aligned for the structs read from it.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: the buffer holds `size` bytes.
    if unsafe { GetTokenInformation(token, class, buffer.as_mut_ptr().cast(), size, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

/// The restricted copy of this process's primary token.
fn restricted_token() -> io::Result<Owned> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process, and `token` receives a handle closed by `Owned`.
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY,
            &mut token,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let token = Owned(token);
    let user = token_information(token.0, TokenUser)?;
    let groups = token_information(token.0, TokenGroups)?;
    let restricted = RestrictedSid::new()?;
    // SAFETY: the buffers hold the structs these classes name; their SIDs point into the same buffers, which outlive
    // every use below.
    let mut sids: Vec<SID_AND_ATTRIBUTES> = unsafe {
        let user = &*user.as_ptr().cast::<TOKEN_USER>();
        let groups = &*groups.as_ptr().cast::<TOKEN_GROUPS>();
        let groups = std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
        std::iter::once(user.User.Sid)
            .chain(
                groups
                    .iter()
                    .filter(|group| {
                        group.Attributes & SE_GROUP_ENABLED != 0
                            && group.Attributes & (SE_GROUP_USE_FOR_DENY_ONLY | SE_GROUP_INTEGRITY) == 0
                    })
                    .map(|group| group.Sid),
            )
            .chain(std::iter::once(restricted.0))
            .map(|sid| SID_AND_ATTRIBUTES {
                Sid: sid,
                Attributes: 0,
            })
            .collect()
    };
    let count = u32::try_from(sids.len()).map_err(io::Error::other)?;
    let mut copy: HANDLE = std::ptr::null_mut();
    // Strip elevated privileges so the filesystem applies the access rules even when Desktop runs as administrator.
    // DISABLE_MAX_PRIVILEGE keeps SeChangeNotifyPrivilege for directory traversal.
    // SAFETY: `sids` holds `count` valid entries and the zero-length input lists use null pointers.
    let made = unsafe {
        CreateRestrictedToken(
            token.0,
            DISABLE_MAX_PRIVILEGE,
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            count,
            sids.as_mut_ptr(),
            &mut copy,
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Owned(copy))
}

/// Runs `command_line` (program and arguments, quoted as Windows parses them) on the restricted token, with this
/// process's standard handles, environment and folder, and no window. Waits for it and returns its exit code.
pub fn run_restricted(command_line: &OsStr) -> io::Result<u32> {
    let token = restricted_token()?;
    let mut line: Vec<u16> = command_line.encode_wide().chain(Some(0)).collect();
    // SAFETY: a zeroed STARTUPINFOW is valid once its size is set.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = u32::try_from(std::mem::size_of::<STARTUPINFOW>()).map_err(io::Error::other)?;
    startup.dwFlags = STARTF_USESTDHANDLES;
    // SAFETY: GetStdHandle only reads this process's handles. They were inherited, so they are inheritable.
    unsafe {
        startup.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        startup.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
        startup.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    }
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: `line` is a writable, NUL-terminated buffer; null environment and folder are this process's own.
    let started = unsafe {
        CreateProcessAsUserW(
            token.0,
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if started == 0 {
        return Err(io::Error::last_os_error());
    }
    let child = Owned(process.hProcess);
    drop(Owned(process.hThread));
    // SAFETY: the process handle is open.
    if unsafe { WaitForSingleObject(child.0, INFINITE) } == WAIT_FAILED {
        return Err(io::Error::last_os_error());
    }
    let mut code = 0u32;
    // SAFETY: the process handle is open and has ended.
    if unsafe { GetExitCodeProcess(child.0, &mut code) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(code)
}

/// Whether this process is in a Job Object.
pub fn in_job() -> bool {
    let mut inside = 0;
    // SAFETY: the pseudo handle of this process; a null job asks about any job.
    let asked = unsafe { IsProcessInJob(GetCurrentProcess(), std::ptr::null_mut(), &mut inside) };
    asked != 0 && inside != 0
}

/// Denies RESTRICTED the access to this process that reads or changes its memory, or starts code in it.
pub fn close_this_process() -> io::Result<()> {
    let memory = PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_CREATE_THREAD | PROCESS_DUP_HANDLE;
    let restricted = RestrictedSid::new()?;
    // SAFETY: the pseudo handle of this process is always open.
    let this = unsafe { GetCurrentProcess() };
    add_entries(this, this, SE_KERNEL_OBJECT, &[(DENY_ACCESS, memory, restricted.0)])
}

/// Closes `file` to restricted children, with what `old`, the file it replaces, let others do. The rights of the
/// person's own processes stay as they are. Open `file` with [`CLOSE_FILE_ACCESS`].
pub fn close_file(file: &std::fs::File, old: Option<&std::fs::File>) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Security::Authorization::{GRANT_ACCESS, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{CreateWellKnownSid, WinCreatorOwnerRightsSid};
    use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;

    let restricted = RestrictedSid::new()?;
    // u64 words keep the buffer aligned. It holds the longest SID there is (SECURITY_MAX_SID_SIZE, 68 bytes).
    let mut owner = [0u64; 9];
    let mut size = 72u32;
    let owner: PSID = owner.as_mut_ptr().cast();
    // SAFETY: `owner` is a writable buffer of `size` bytes that outlives the calls below.
    if unsafe { CreateWellKnownSid(WinCreatorOwnerRightsSid, std::ptr::null_mut(), owner, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let file = file.as_raw_handle();
    add_entries(
        old.map_or(file, |old| old.as_raw_handle()),
        file,
        SE_FILE_OBJECT,
        // Without an entry for the owner, a restricted child of the owner could change the rights back.
        &[
            (DENY_ACCESS, FILE_ALL_ACCESS, restricted.0),
            (GRANT_ACCESS, FILE_ALL_ACCESS, owner),
        ],
    )
}

/// Gives `file` the rights that `old`, the file it replaces, has. Open `file` with [`CLOSE_FILE_ACCESS`].
pub fn keep_file_access(file: &std::fs::File, old: &std::fs::File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Security::Authorization::SE_FILE_OBJECT;

    add_entries(old.as_raw_handle(), file.as_raw_handle(), SE_FILE_OBJECT, &[])
}

/// The access that a new file needs for [`close_file`]: write, and read and change its rights.
pub const CLOSE_FILE_ACCESS: u32 = 0x4000_0000 | 0x0002_0000 | 0x0004_0000;

/// Sets on `to` the access list of `from` with `entries` (mode, rights, SID) added to it.
fn add_entries(
    from: HANDLE,
    to: HANDLE,
    object_type: windows_sys::Win32::Security::Authorization::SE_OBJECT_TYPE,
    entries: &[(i32, u32, PSID)],
) -> io::Result<()> {
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the caller holds both handles; `descriptor` owns `dacl` and is freed below.
    let read = unsafe {
        GetSecurityInfo(
            from,
            object_type,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if read != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(read as i32));
    }
    let entries: Vec<EXPLICIT_ACCESS_W> = entries
        .iter()
        .map(|&(mode, rights, sid)| EXPLICIT_ACCESS_W {
            grfAccessPermissions: rights,
            grfAccessMode: mode,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: sid.cast(),
            },
        })
        .collect();
    let mut merged: *mut ACL = std::ptr::null_mut();
    // SAFETY: the entries and the current DACL (null is allowed) are valid, and `merged` receives a LocalAlloc'd ACL.
    let built = unsafe { SetEntriesInAclW(entries.len() as u32, entries.as_ptr(), dacl, &mut merged) };
    let result = if built == ERROR_SUCCESS {
        // SAFETY: `merged` is a valid ACL for this kind of object.
        let set = unsafe {
            SetSecurityInfo(
                to,
                object_type,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                merged,
                std::ptr::null(),
            )
        };
        if set == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(set as i32))
        }
    } else {
        Err(io::Error::from_raw_os_error(built as i32))
    };
    // SAFETY: both were allocated by the calls above with LocalAlloc; null is fine to pass.
    unsafe {
        LocalFree(merged.cast());
        LocalFree(descriptor);
    }
    result
}

/// Make a user-owned directory and its contents private to its owner and inaccessible to restricted children.
pub fn make_private_directory(path: &std::path::Path) -> io::Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Security::Authorization::SE_FILE_OBJECT;

    let folder = std::fs::OpenOptions::new()
        // WRITE_DAC | READ_CONTROL: SetSecurityInfo reads the folder's rights to work out what its children inherit.
        .access_mode(0x0004_0000 | 0x0002_0000)
        .custom_flags(0x0220_0000) // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
        .open(path)?;
    set_owner_dacl(
        folder.as_raw_handle(),
        SE_FILE_OBJECT,
        "D:P(D;OICI;FA;;;RC)(A;OICI;FA;;;OW)",
    )
}

fn set_owner_dacl(
    handle: HANDLE,
    object_type: windows_sys::Win32::Security::Authorization::SE_OBJECT_TYPE,
    sddl: &str,
) -> io::Result<()> {
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION};

    // Owner Rights replaces the owner's implicit permissions. The deny also applies to a restricted owner.
    let spec: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: spec is NUL terminated. Windows allocates the descriptor on success.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(spec.as_ptr(), 1, &mut descriptor, std::ptr::null_mut())
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut dacl = std::ptr::null_mut();
    let mut present = 0;
    let mut defaulted = 0;
    // SAFETY: the returned ACL refers to the live descriptor and the other outputs are writable.
    let read = unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) };
    let result = if read == 0 || present == 0 || dacl.is_null() {
        Err(io::Error::other(
            "Windows could not prepare private folder permissions.",
        ))
    } else {
        // SAFETY: the caller holds handle with WRITE_DAC and dacl remains live until descriptor is freed.
        let status = unsafe {
            SetSecurityInfo(
                handle,
                object_type,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null_mut(),
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    };
    // SAFETY: ConvertStringSecurityDescriptorToSecurityDescriptorW allocated the descriptor.
    unsafe { LocalFree(descriptor) };
    result
}

/// Count the directory entries that name this open file.
pub fn file_link_count(file: &std::fs::File) -> io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns the handle and info is writable for the duration of the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.nNumberOfLinks)
}
