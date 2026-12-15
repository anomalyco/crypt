//! Windows filesystem handling: owner-only protected DACLs, extended-length paths, a move-based
//! atomic replace that survives an open reader, free space, and the Mark-of-the-Web zone stream.
//! Paths reaching a `…W` call go through [`long_path`] first.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_NOT_SAME_DEVICE, ERROR_SHARING_VIOLATION, ERROR_SUCCESS, HANDLE,
    HLOCAL, LocalFree, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_FLAGS, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION,
    EqualSid, GetAce, GetAclInformation, GetTokenInformation, NO_INHERITANCE, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, GetDiskFreeSpaceExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::{PCWSTR, PWSTR};

/// `GetCurrentProcessToken` is inline in the SDK, so `windows` does not bind it: the token handle
/// is the pseudo-handle `(HANDLE)-4`, which must not be closed.
const CURRENT_PROCESS_TOKEN: HANDLE = HANDLE(-4isize as _);

/// `ACCESS_ALLOWED_ACE_TYPE`, which `windows` does not export.
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

/// `path` in extended-length form (`\\?\` or `\\?\UNC\`) when it is long enough to need it.
pub(crate) fn long_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if !path.is_absolute()
        || path.as_os_str().encode_wide().count() < 240
        || text.starts_with("\\\\?\\")
        || text.starts_with("\\\\.\\")
    {
        return path.to_path_buf();
    }
    // `\\?\` turns off the usual path parsing, so `.` and `..` must be gone before it is added.
    let mut out = OsString::new();
    let mut names: Vec<OsString> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::UNC(server, share) => {
                    out.push("\\\\?\\UNC\\");
                    out.push(server);
                    out.push("\\");
                    out.push(share);
                }
                _ => {
                    out.push("\\\\?\\");
                    out.push(prefix.as_os_str());
                }
            },
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                names.pop();
            }
            Component::Normal(name) => names.push(name.to_owned()),
        }
    }
    for name in names {
        out.push("\\");
        out.push(name);
    }
    PathBuf::from(out)
}

/// Gives an existing file a protected DACL granting only the current user full access.
pub(crate) fn restrict_owner_file(path: &Path) -> io::Result<()> {
    set_owner_only_dacl(path, NO_INHERITANCE)
}

/// Creates `dir` if needed and gives it a protected DACL of full access for the current user,
/// inherited by everything created inside it.
pub(crate) fn restrict_owner_dir(dir: &Path) -> io::Result<()> {
    let lp = long_path(dir);
    std::fs::create_dir_all(&lp)?;
    set_owner_only_dacl(&lp, SUB_CONTAINERS_AND_OBJECTS_INHERIT)
}

/// Whether an existing regular file's DACL grants access only to the current user.
pub(crate) fn is_owner_only(path: &Path) -> io::Result<bool> {
    let lp = long_path(path);
    if !std::fs::metadata(&lp)?.is_file() {
        return Ok(false);
    }
    let name = wide(&lp);
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `name` is NUL-terminated, both out-pointers are writable, and `sd` is freed below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut dacl),
            None,
            &mut sd,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.0 as i32));
    }
    let result = if dacl.is_null() {
        // A null DACL lets everyone in.
        Ok(false)
    } else {
        current_user_sid().and_then(|(_token_buffer, sid)| dacl_is_owner_only(dacl, sid))
    };
    // SAFETY: GetNamedSecurityInfoW allocated `sd` with LocalAlloc and `dacl` points into it, so it
    // is freed only after the DACL has been read.
    unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    result
}

/// Replaces `dest` with `tmp`: `MoveFileExW` with replace and write-through, retried while a
/// reader holds `dest` open, then a copy and remove across volumes.
pub(crate) fn atomic_replace(tmp: &Path, dest: &Path) -> io::Result<()> {
    let from = wide(&long_path(tmp));
    let to = wide(&long_path(dest));
    let mut last = ERROR_SUCCESS;
    for attempt in 1..=30 {
        // SAFETY: both paths are NUL-terminated and outlive the call; write-through makes the
        // rename durable before it returns.
        match unsafe {
            MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)
        } {
            Ok(()) => return Ok(()),
            Err(err) => {
                let code = WIN32_ERROR(win32_code(err));
                if code == ERROR_NOT_SAME_DEVICE {
                    return copy_and_remove(tmp, dest);
                }
                if code != ERROR_SHARING_VIOLATION && code != ERROR_ACCESS_DENIED && code != ERROR_LOCK_VIOLATION {
                    return Err(io::Error::from_raw_os_error(code.0 as i32));
                }
                last = code;
                if attempt < 30 {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
    Err(io::Error::from_raw_os_error(last.0 as i32))
}

/// Free bytes available on the volume holding `path`, looked up from its nearest existing
/// directory ancestor when `path` is a file or does not exist yet.
pub(crate) fn free_bytes(path: &Path) -> Option<u64> {
    let mut dir = std::path::absolute(path).ok()?;
    while !dir.is_dir() {
        if !dir.pop() {
            return None;
        }
    }
    let name = wide(&long_path(&dir));
    let mut free = 0u64;
    // SAFETY: `name` is NUL-terminated and `free` is a writable out-parameter; the total sizes
    // are not needed.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Marks `path` as downloaded from the Internet with the NTFS zone stream (`ZoneId=3`), best
/// effort: a file that cannot take the stream is left alone.
pub(crate) fn mark_downloaded(path: &Path) {
    let mut ads = long_path(path).into_os_string();
    ads.push(":Zone.Identifier");
    let _ignored = std::fs::write(ads, b"[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// Replaces the DACL on `path` with a protected one granting only the current user full access,
/// with `inheritance` on its single ACE.
fn set_owner_only_dacl(path: &Path, inheritance: ACE_FLAGS) -> io::Result<()> {
    let (_token_buffer, sid) = current_user_sid()?;
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_ALL_ACCESS.0,
        grfAccessMode: SET_ACCESS,
        grfInheritance: inheritance,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: PWSTR(sid.0.cast()),
        },
    };
    let mut dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: the entry borrows `sid`, which `_token_buffer` keeps alive for this call, and a null
    // old ACL builds a new list rather than merging with an existing one.
    let status = unsafe { SetEntriesInAclW(Some(&[entry]), None, &mut dacl) };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.0 as i32));
    }
    let name = wide(&long_path(path));
    // SAFETY: `name` is NUL-terminated and outlives the call; `dacl` was allocated above and
    // SetNamedSecurityInfoW copies it before returning.
    let status = unsafe {
        SetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
    };
    // SAFETY: SetEntriesInAclW allocated `dacl` with LocalAlloc; this is its only free.
    unsafe { LocalFree(Some(HLOCAL(dacl.cast()))) };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.0 as i32));
    }
    Ok(())
}

/// Whether every allowed ACE in `dacl` names `user_sid`. Denied and audit ACEs grant nothing and
/// are ignored.
fn dacl_is_owner_only(dacl: *const ACL, user_sid: PSID) -> io::Result<bool> {
    let mut info = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` is the ACL GetNamedSecurityInfoW returned and `info` is writable storage of
    // exactly the size AclSizeInformation writes.
    unsafe {
        GetAclInformation(
            dacl,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    }
    .map_err(win32_io)?;
    for index in 0..info.AceCount {
        let mut ace: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `index` is below the ACE count just read and `ace` is a writable out-pointer.
        unsafe { GetAce(dacl, index, &mut ace) }.map_err(win32_io)?;
        // SAFETY: every ACE begins with an ACE_HEADER.
        const ACCESS_DENIED_ACE_TYPE: u8 = 1;
        const SYSTEM_AUDIT_ACE_TYPE: u8 = 2;
        const SYSTEM_ALARM_ACE_TYPE: u8 = 3;
        match unsafe { (*ace.cast::<ACE_HEADER>()).AceType } {
            ACCESS_ALLOWED_ACE_TYPE => {}
            ACCESS_DENIED_ACE_TYPE | SYSTEM_AUDIT_ACE_TYPE | SYSTEM_ALARM_ACE_TYPE => continue,
            // Object/callback allow ACEs (5, 9, 11, ...) can grant access to another trustee: fail closed.
            _ => return Ok(false),
        }
        let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
        // SAFETY: an ACCESS_ALLOWED_ACE_TYPE ACE is an ACCESS_ALLOWED_ACE whose trailing bytes are
        // the SID; both SIDs stay alive for the comparison.
        let sid = PSID(unsafe { std::ptr::addr_of!((*allowed).SidStart) }.cast_mut().cast());
        if unsafe { EqualSid(sid, user_sid) }.is_err() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The SID of the user this process runs as, with the token buffer it points into kept alive.
fn current_user_sid() -> io::Result<(Vec<usize>, PSID)> {
    // The first call sizes the TOKEN_USER; failing with ERROR_INSUFFICIENT_BUFFER is how it reports
    // the size it needs.
    let mut needed = 0u32;
    // SAFETY: a null buffer with a zero length asks only for the size, and the token is the current
    // process's pseudo-handle, which stays valid and must not be closed.
    let _sized = unsafe { GetTokenInformation(CURRENT_PROCESS_TOKEN, TokenUser, None, 0, &mut needed) };
    // Bytes, rounded up to usize elements so TOKEN_USER's pointer is aligned inside the buffer.
    let bytes = (needed as usize).max(std::mem::size_of::<TOKEN_USER>());
    let mut buffer = vec![0usize; bytes.div_ceil(std::mem::size_of::<usize>())];
    // SAFETY: `buffer` is aligned, writable and at least `needed` bytes; the SID it holds is read
    // below while the buffer is still alive.
    unsafe {
        GetTokenInformation(CURRENT_PROCESS_TOKEN, TokenUser, Some(buffer.as_mut_ptr().cast()), needed, &mut needed)
    }
    .map_err(win32_io)?;
    // SAFETY: the successful query wrote a TOKEN_USER at the start of the buffer, and the SID it
    // names lives in the same buffer, which is returned to keep it alive.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    Ok((buffer, sid))
}

/// The cross-volume fallback for [`atomic_replace`]: copy `tmp` over `dest`, then remove `tmp`.
fn copy_and_remove(tmp: &Path, dest: &Path) -> io::Result<()> {
    let tmp = long_path(tmp);
    std::fs::copy(&tmp, long_path(dest))?;
    std::fs::remove_file(tmp)
}

/// `path` as a NUL-terminated UTF-16 string for a `…W` call.
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Local files explicitly selected for compose suggestions. Metadata probes never
/// request file data; only an accepted document is opened with read access.
pub mod local_files {
    use super::{Component, HANDLE, PCWSTR, Path, PathBuf, Prefix, wide};
    use std::fs::{File, OpenOptions};
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SYSTEM, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FileBasicInfo,
        GetDriveTypeW, GetFileInformationByHandle, GetFileInformationByHandleEx,
    };

    pub struct Info {
        pub identity: (u64, u64),
        pub modified: i64,
        pub changed: i64,
        pub size: u64,
    }

    const NO_RECALL: u32 = FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_OPEN_NO_RECALL.0;

    pub fn info(file: &File, directory: bool) -> Option<Info> {
        let handle = HANDLE(file.as_raw_handle());
        let mut raw = BY_HANDLE_FILE_INFORMATION::default();
        let mut times = FILE_BASIC_INFO::default();
        // SAFETY: file owns the handle for both calls. Each output points to a live,
        // correctly sized Win32 struct matching the requested information class.
        unsafe {
            GetFileInformationByHandle(handle, &mut raw).ok()?;
            GetFileInformationByHandleEx(handle, FileBasicInfo, (&raw mut times).cast(), size_of::<FILE_BASIC_INFO>() as u32).ok()?;
        }
        let attr = raw.dwFileAttributes;
        if attr & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_OFFLINE.0 |
            FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0) != 0
            || (attr & FILE_ATTRIBUTE_DIRECTORY.0 != 0) != directory
            || (!directory && (raw.nNumberOfLinks != 1 || attr & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0))
        {
            return None;
        }
        let pair = |hi: u32, lo: u32| (u64::from(hi) << 32) | u64::from(lo);
        Some(Info {
            identity: (u64::from(raw.dwVolumeSerialNumber), pair(raw.nFileIndexHigh, raw.nFileIndexLow)),
            modified: times.LastWriteTime,
            changed: times.ChangeTime,
            size: pair(raw.nFileSizeHigh, raw.nFileSizeLow),
        })
    }

    /// Hold every directory without delete sharing, so no ancestor can be renamed
    /// or swapped while enumerating the chosen folder or opening its document.
    pub struct Directory {
        pub path: PathBuf,
        holds: Vec<File>,
    }

    impl Directory {
        pub fn open(path: &Path) -> Option<Self> {
            let mut parts = path.components();
            let Component::Prefix(drive) = parts.next()? else { return None };
            if !matches!(drive.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) || parts.next()? != Component::RootDir {
                return None;
            }
            let mut path = PathBuf::from(drive.as_os_str());
            path.push(r"\");
            let root = wide(&path);
            // SAFETY: root is a live, NUL-terminated drive root. Only removable,
            // fixed and RAM disks are local; skip mapped network drives.
            if !matches!(unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) }, 2 | 3 | 6) {
                return None;
            }
            let mut holds = Vec::new();
            for part in parts {
                let Component::Normal(name) = part else { return None };
                path.push(name);
                let dir = OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES.0)
                    .custom_flags(NO_RECALL | FILE_FLAG_BACKUP_SEMANTICS.0)
                    .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0).open(&path).ok()?;
                info(&dir, true)?;
                holds.push(dir);
            }
            Some(Self { path, holds })
        }

        pub fn stamp(&self) -> Option<((u64, u64), i64)> {
            let m = info(self.holds.last()?, true)?;
            Some((m.identity, m.modified))
        }

        pub fn document(&self, name: &str, read: bool) -> Option<File> {
            if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name))
                || name.contains(':') || name.ends_with(['.', ' '])
            {
                return None;
            }
            let mut open = OpenOptions::new();
            open.custom_flags(NO_RECALL).share_mode(FILE_SHARE_READ.0);
            if read { open.read(true); } else { open.access_mode(FILE_READ_ATTRIBUTES.0); }
            open.open(self.path.join(name)).ok()
        }
    }
}

/// The Win32 code behind a `windows` error: `windows` wraps it with `HRESULT_FROM_WIN32`, which
/// keeps the code in the low 16 bits.
fn win32_code(err: windows::core::Error) -> u32 {
    (err.code().0 as u32) & 0xFFFF
}

/// An `io::Error` for a `windows` error.
fn win32_io(err: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(win32_code(err) as i32)
}

pub fn roaming_app_data() -> io::Result<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    use windows::Win32::System::Com::CoTaskMemFree;
    use std::os::windows::ffi::OsStringExt;
    // SAFETY: the current token supplies the folder; Shell returns a terminated, COM-allocated string.
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)?;
        let path = OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(path))
    }
}
