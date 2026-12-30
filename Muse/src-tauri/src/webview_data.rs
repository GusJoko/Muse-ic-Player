//! WebView2 data-directory preparation.
//!
//! The WebView2 browser process runs at Low integrity level, so it cannot create
//! its data directory inside a Medium-integrity location such as `%LOCALAPPDATA%`
//! or `%TEMP%` (directory creation fails with access denied and the browser
//! aborts during startup). Pre-creating the directory with a matching Low
//! mandatory label lets WebView2 initialise normally.

use std::path::Path;

/// Creates `dir` (if missing) and lowers its mandatory integrity label to Low.
///
/// Failures are reported but not fatal: on a system where the label is not
/// required, WebView2 can still start.
pub fn prepare_webview_data_dir(dir: &Path) {
    if let Err(error) = std::fs::create_dir_all(dir) {
        eprintln!(
            "cannot create webview data directory {}: {error}",
            dir.display()
        );
        return;
    }
    #[cfg(target_os = "windows")]
    if let Err(error) = set_low_integrity_label(dir) {
        eprintln!(
            "cannot set Low integrity label on {}: {error}",
            dir.display()
        );
    }
}

#[cfg(target_os = "windows")]
fn set_low_integrity_label(dir: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSidToSidW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL_REVISION, AddMandatoryAce, CONTAINER_INHERIT_ACE, InitializeAcl,
        LABEL_SECURITY_INFORMATION, OBJECT_INHERIT_ACE,
    };

    /// `SYSTEM_MANDATORY_LABEL_NO_WRITE_UP` (winnt.h): lower-integrity processes
    /// may read but not modify the labelled data.
    const NO_WRITE_UP: u32 = 0x1;

    // A 64-byte buffer is enough for a two-ACE DACL (mandatory label ACE plus
    // the ACL header); the SID is allocated by the API.
    let mut acl = [0u8; 64];
    // SAFETY: `acl` is a live, writable buffer of the given length and
    // `ACL_REVISION` is the documented revision value.
    let acl_len = u32::try_from(acl.len()).expect("ACL buffer fits u32");
    let init = unsafe { InitializeAcl(acl.as_mut_ptr().cast(), acl_len, ACL_REVISION) };
    if init == 0 {
        return Err(std::io::Error::last_os_error());
    }

    let mut sid: *mut core::ffi::c_void = std::ptr::null_mut();
    let sid_text: Vec<u16> = "S-1-16-4096\0".encode_utf16().collect();
    // SAFETY: `sid_text` is a NUL-terminated wide string and `sid` is a valid
    // out-pointer; the returned SID is freed with `LocalFree` below.
    let converted = unsafe { ConvertStringSidToSidW(sid_text.as_ptr(), &raw mut sid) };
    if converted == 0 {
        return Err(std::io::Error::last_os_error());
    }

    // SAFETY: `acl` was initialized above and `sid` points to the Low integrity
    // SID owned by this function; the ACE is no larger than the ACL buffer.
    let added = unsafe {
        let result = AddMandatoryAce(
            acl.as_mut_ptr().cast(),
            ACL_REVISION,
            // Inherit the label in child directories and files.
            OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
            // No write-up: lower-integrity processes may not modify higher data.
            NO_WRITE_UP,
            sid,
        );
        LocalFree(sid.cast());
        result
    };
    if added == 0 {
        return Err(std::io::Error::last_os_error());
    }

    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    wide.push(0);
    // SAFETY: `wide` is NUL-terminated and the ACL is valid. The mandatory label
    // is a SACL entry, so the ACL goes in the `psacl` argument while owner,
    // group and DACL stay null (unchanged).
    let status = unsafe {
        SetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            acl.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Err(std::io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}
