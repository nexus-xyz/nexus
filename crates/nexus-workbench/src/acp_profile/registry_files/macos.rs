use std::{ffi::CString, io, os::unix::ffi::OsStrExt, path::Path};

// From <sys/acl.h>. Darwin ACLs can grant access independently of the mode bits.
const ACL_TYPE_EXTENDED: libc::c_int = 0x100;

unsafe extern "C" {
    fn acl_get_link_np(path: *const libc::c_char, kind: libc::c_int) -> *mut libc::c_void;
    fn acl_free(acl: *mut libc::c_void) -> libc::c_int;
}

pub(super) fn check_no_extended_acl(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: path is NUL-terminated and lives through the call. This API does not follow the final link.
    let acl = unsafe { acl_get_link_np(path.as_ptr(), ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        let error = io::Error::last_os_error();
        return if error.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(error)
        };
    }
    // SAFETY: acl is the non-null result of acl_get_link_np and is freed once.
    unsafe { acl_free(acl) };
    Err(io::ErrorKind::PermissionDenied.into())
}
