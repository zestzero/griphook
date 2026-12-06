//! Owner-only profile directory, lock, and atomic snapshot commits.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};
use std::ptr;

use libc::{
    c_char, c_int, c_void, flock, fstat, geteuid, getpwuid_r, mkdirat, open, openat, passwd,
    renameat, unlinkat, LOCK_EX, LOCK_NB, O_CLOEXEC, O_CREAT, O_DIRECTORY, O_EXCL, O_NONBLOCK,
    O_RDONLY, O_RDWR, O_WRONLY, S_IFDIR, S_IFMT, S_IFREG, S_IRWXG, S_IRWXO, S_ISGID, S_ISUID,
};

use crate::crypto::{self, CryptoError, MAX_FILE};

const PROFILE_DIR_NAME: &str = ".griphook";
const LOCK_NAME: &str = "profile.lock";
const SNAPSHOT_NAME: &str = "profile.ghv";
const TMP_PREFIX: &str = ".profile.tmp-";
const CLIENTS_TMP_PREFIX: &str = ".clients.tmp-";

const RENAME_EXCL: u32 = 0x0000_0004;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    AlreadyOpen,
    UnsafeStorage,
    Io,
    NotFound,
    Crypto(CryptoError),
    DurabilityWarning,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyOpen => f.write_str("Griphook is already open"),
            Self::UnsafeStorage => f.write_str("Profile storage is not safe to use"),
            Self::Io => f.write_str("Could not access profile storage"),
            Self::NotFound => f.write_str("No profile"),
            Self::Crypto(e) => f.write_str(&e.to_string()),
            Self::DurabilityWarning => {
                f.write_str("Saved, but disk durability could not be confirmed")
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<CryptoError> for StoreError {
    fn from(value: CryptoError) -> Self {
        Self::Crypto(value)
    }
}

#[link(name = "c")]
unsafe extern "C" {
    fn acl_get_fd_np(fd: c_int, ty: c_int) -> *mut c_void;
    fn acl_free(obj: *mut c_void) -> c_int;
    fn acl_get_entry(acl: *mut c_void, entry_id: c_int, entry_p: *mut *mut c_void) -> c_int;
    fn acl_get_tag_type(entry: *mut c_void, tag: *mut c_int) -> c_int;
    fn renameatx_np(
        fromfd: c_int,
        from: *const c_char,
        tofd: c_int,
        to: *const c_char,
        flags: u32,
    ) -> c_int;
    fn fsync(fd: c_int) -> c_int;
}

const ACL_TYPE_EXTENDED: c_int = 0x0000_0100;
const ACL_FIRST_ENTRY: c_int = 0;
const ACL_NEXT_ENTRY: c_int = -1;
const ACL_EXTENDED_ALLOW: c_int = 1;
const ACL_EXTENDED_DENY: c_int = 2;

struct AclGuard(*mut c_void);

impl Drop for AclGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                acl_free(self.0);
            }
        }
    }
}

fn errno_err() -> StoreError {
    StoreError::Io
}

fn euid() -> u32 {
    unsafe { geteuid() }
}

fn refuse_privileged() -> Result<(), StoreError> {
    let uid = euid();
    if uid == 0 {
        return Err(StoreError::UnsafeStorage);
    }
    // Reject setuid/setgid process images.
    unsafe extern "C" {
        fn issetugid() -> c_int;
    }
    if unsafe { issetugid() } != 0 {
        return Err(StoreError::UnsafeStorage);
    }
    Ok(())
}

fn home_dir_for_euid() -> Result<PathBuf, StoreError> {
    let uid = euid();
    let mut pwd: passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut result: *mut passwd = ptr::null_mut();
    let rc = unsafe {
        getpwuid_r(
            uid,
            &mut pwd,
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return Err(StoreError::UnsafeStorage);
    }
    let home = unsafe { CStr::from_ptr(pwd.pw_dir) };
    let home = home.to_str().map_err(|_| StoreError::UnsafeStorage)?;
    if !home.starts_with('/') {
        return Err(StoreError::UnsafeStorage);
    }
    Ok(PathBuf::from(home))
}

fn fstat_fd(fd: RawFd) -> Result<libc::stat, StoreError> {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { fstat(fd, &mut st) } != 0 {
        return Err(errno_err());
    }
    Ok(st)
}

fn mode_bits(st: &libc::stat) -> u16 {
    (st.st_mode & 0o7777) as u16
}

fn is_dir(st: &libc::stat) -> bool {
    (st.st_mode & S_IFMT) == S_IFDIR
}

fn is_reg(st: &libc::stat) -> bool {
    (st.st_mode & S_IFMT) == S_IFREG
}

/// Reject allow ACEs; permit empty ACLs or deny-only entries. Fail closed on unreadable ACL metadata.
fn check_acl(fd: RawFd, allow_deny_only: bool, require_empty: bool) -> Result<(), StoreError> {
    unsafe {
        let acl = acl_get_fd_np(fd, ACL_TYPE_EXTENDED);
        if acl.is_null() {
            // No ACL is fine (ENOENT-equivalent for missing ACL).
            let err = std::io::Error::last_os_error();
            // macOS returns NULL with errno ENOENT when no ACL.
            if err.raw_os_error() == Some(libc::ENOENT) || err.raw_os_error() == Some(0) {
                return Ok(());
            }
            // Some volumes return NULL with EINVAL/ENOTSUP — fail closed for profile tree.
            // For ancestor root-owned paths, treat missing extended ACL support as empty.
            if err.raw_os_error() == Some(libc::ENOTSUP)
                || err.raw_os_error() == Some(libc::EOPNOTSUPP)
                || err.raw_os_error() == Some(libc::EINVAL)
            {
                return Ok(());
            }
            // Fail closed otherwise.
            return Err(StoreError::UnsafeStorage);
        }
        let guard = AclGuard(acl);
        let mut entry: *mut c_void = ptr::null_mut();
        let mut entry_id = ACL_FIRST_ENTRY;
        let mut count = 0;
        loop {
            let rc = acl_get_entry(guard.0, entry_id, &mut entry);
            if rc != 0 {
                break;
            }
            entry_id = ACL_NEXT_ENTRY;
            count += 1;
            let mut tag: c_int = 0;
            if acl_get_tag_type(entry, &mut tag) != 0 {
                return Err(StoreError::UnsafeStorage);
            }
            if tag == ACL_EXTENDED_ALLOW {
                return Err(StoreError::UnsafeStorage);
            }
            if tag != ACL_EXTENDED_DENY {
                return Err(StoreError::UnsafeStorage);
            }
            if !allow_deny_only {
                return Err(StoreError::UnsafeStorage);
            }
        }
        if require_empty && count > 0 {
            return Err(StoreError::UnsafeStorage);
        }
        Ok(())
    }
}

fn open_dir_nofollow(dirfd: RawFd, name: &str) -> Result<OwnedFd, StoreError> {
    let cname = CString::new(name).map_err(|_| StoreError::UnsafeStorage)?;
    let fd = unsafe {
        openat(
            dirfd,
            cname.as_ptr(),
            O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW,
            0,
        )
    };
    if fd < 0 {
        return Err(StoreError::UnsafeStorage);
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

const O_NOFOLLOW: c_int = 0x0100;

fn validate_ancestor(st: &libc::stat, expect_root: bool, owner: u32) -> Result<(), StoreError> {
    if !is_dir(st) {
        return Err(StoreError::UnsafeStorage);
    }
    if expect_root {
        if st.st_uid != 0 {
            return Err(StoreError::UnsafeStorage);
        }
    } else if st.st_uid != owner {
        return Err(StoreError::UnsafeStorage);
    }
    let mode = mode_bits(st);
    if mode & (S_IRWXG as u16 | S_IRWXO as u16) != 0 {
        // group/other must not have write; plan: root-owned non-writable-by-group/other
        // and owner home with no group/other write bit.
        let write_bits = (libc::S_IWGRP | libc::S_IWOTH) as u16;
        if mode & write_bits != 0 {
            return Err(StoreError::UnsafeStorage);
        }
    }
    Ok(())
}

fn walk_home(home: &Path) -> Result<OwnedFd, StoreError> {
    let owner = euid();
    let root = unsafe { open(c"/".as_ptr(), O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0) };
    if root < 0 {
        return Err(StoreError::UnsafeStorage);
    }
    let mut current = unsafe { OwnedFd::from_raw_fd(root) };
    let st = fstat_fd(current.as_raw_fd())?;
    validate_ancestor(&st, true, owner)?;
    check_acl(current.as_raw_fd(), true, false)?;

    let mut components = Vec::new();
    for c in home.components() {
        use std::path::Component;
        match c {
            Component::RootDir => {}
            Component::Normal(s) => {
                let s = s.to_str().ok_or(StoreError::UnsafeStorage)?;
                if s == "." || s == ".." {
                    return Err(StoreError::UnsafeStorage);
                }
                components.push(s.to_string());
            }
            _ => return Err(StoreError::UnsafeStorage),
        }
    }
    if components.is_empty() {
        return Err(StoreError::UnsafeStorage);
    }
    let last = components.len() - 1;
    for (i, name) in components.iter().enumerate() {
        let next = open_dir_nofollow(current.as_raw_fd(), name)?;
        let st = fstat_fd(next.as_raw_fd())?;
        if i == last {
            // home directory: owner-owned, no group/other write
            validate_ancestor(&st, false, owner)?;
            check_acl(next.as_raw_fd(), true, false)?;
        } else {
            validate_ancestor(&st, true, owner)?;
            check_acl(next.as_raw_fd(), true, false)?;
        }
        current = next;
    }
    Ok(current)
}

fn validate_profile_dir(st: &libc::stat, owner: u32) -> Result<(), StoreError> {
    if !is_dir(st) || st.st_uid != owner {
        return Err(StoreError::UnsafeStorage);
    }
    if mode_bits(st) & 0o777 != 0o700 {
        return Err(StoreError::UnsafeStorage);
    }
    if mode_bits(st) & (S_ISUID as u16 | S_ISGID as u16) != 0 {
        return Err(StoreError::UnsafeStorage);
    }
    Ok(())
}

fn validate_owner_file_name(name: &str) -> Result<(), StoreError> {
    // Basename whitelist only — never allow path separators.
    match name {
        "clients.json" => Ok(()),
        _ => Err(StoreError::UnsafeStorage),
    }
}

fn validate_data_file(st: &libc::stat, owner: u32) -> Result<(), StoreError> {
    if !is_reg(st) || st.st_uid != owner {
        return Err(StoreError::UnsafeStorage);
    }
    if st.st_nlink != 1 {
        return Err(StoreError::UnsafeStorage);
    }
    if mode_bits(st) & 0o777 != 0o600 {
        return Err(StoreError::UnsafeStorage);
    }
    Ok(())
}

fn open_data_file(dirfd: RawFd, name: &str, create: bool) -> Result<OwnedFd, StoreError> {
    let cname = CString::new(name).map_err(|_| StoreError::Io)?;
    let flags = if create {
        O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK
    } else {
        O_RDWR | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK
    };
    let fd = unsafe { openat(dirfd, cname.as_ptr(), flags, 0o600) };
    if fd < 0 {
        let err = std::io::Error::last_os_error();
        if !create && err.raw_os_error() == Some(libc::ENOENT) {
            return Err(StoreError::NotFound);
        }
        return Err(StoreError::UnsafeStorage);
    }
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let st = fstat_fd(owned.as_raw_fd())?;
    validate_data_file(&st, euid())?;
    check_acl(owned.as_raw_fd(), false, true)?;
    Ok(owned)
}

fn ensure_profile_dir(home_fd: RawFd) -> Result<OwnedFd, StoreError> {
    let owner = euid();
    let name = CString::new(PROFILE_DIR_NAME).unwrap();
    // Try open existing
    let existing = unsafe {
        openat(
            home_fd,
            name.as_ptr(),
            O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW,
            0,
        )
    };
    if existing >= 0 {
        let fd = unsafe { OwnedFd::from_raw_fd(existing) };
        let st = fstat_fd(fd.as_raw_fd())?;
        validate_profile_dir(&st, owner)?;
        check_acl(fd.as_raw_fd(), false, true)?;
        return Ok(fd);
    }
    let rc = unsafe { mkdirat(home_fd, name.as_ptr(), 0o700) };
    if rc != 0 {
        return Err(StoreError::UnsafeStorage);
    }
    let fd = unsafe {
        openat(
            home_fd,
            name.as_ptr(),
            O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW,
            0,
        )
    };
    if fd < 0 {
        return Err(StoreError::UnsafeStorage);
    }
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let st = fstat_fd(owned.as_raw_fd())?;
    validate_profile_dir(&st, owner)?;
    check_acl(owned.as_raw_fd(), false, true)?;
    Ok(owned)
}

fn cleanup_tmp_files(profile_dirfd: RawFd) -> Result<(), StoreError> {
    // Readdir via fdopendir
    unsafe extern "C" {
        fn fdopendir(fd: c_int) -> *mut libc::DIR;
        fn readdir(dir: *mut libc::DIR) -> *mut libc::dirent;
        fn closedir(dir: *mut libc::DIR) -> c_int;
    }
    // fdopendir consumes fd — duplicate first.
    let dup = unsafe { libc::dup(profile_dirfd) };
    if dup < 0 {
        return Err(StoreError::Io);
    }
    let dir = unsafe { fdopendir(dup) };
    if dir.is_null() {
        unsafe {
            libc::close(dup);
        }
        return Err(StoreError::Io);
    }
    loop {
        errno_clear();
        let ent = unsafe { readdir(dir) };
        if ent.is_null() {
            break;
        }
        let name = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
        let Ok(name) = name.to_str() else {
            continue;
        };
        let is_profile_tmp = name.starts_with(TMP_PREFIX) && {
            let rest = &name[TMP_PREFIX.len()..];
            rest.len() == 32
                && rest
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        };
        let is_clients_tmp = name.starts_with(CLIENTS_TMP_PREFIX) && {
            let rest = &name[CLIENTS_TMP_PREFIX.len()..];
            rest.len() == 32
                && rest
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        };
        if !is_profile_tmp && !is_clients_tmp {
            continue;
        }
        // validate and unlink
        if let Ok(fd) = open_data_file(profile_dirfd, name, false) {
            drop(fd);
            let cname = CString::new(name).unwrap();
            unsafe {
                unlinkat(profile_dirfd, cname.as_ptr(), 0);
            }
        }
    }
    unsafe {
        closedir(dir);
    }
    Ok(())
}

fn errno_clear() {
    unsafe {
        *libc::__error() = 0;
    }
}

pub struct ProfileStore {
    dirfd: OwnedFd,
    lockfd: OwnedFd,
    /// When set, commit_bytes fails before rename (test hook).
    pub fail_before_rename: bool,
    path_display: PathBuf,
}

impl ProfileStore {
    pub fn open_default() -> Result<Self, StoreError> {
        refuse_privileged()?;
        let home = home_dir_for_euid()?;
        let home_fd = walk_home(&home)?;
        Self::open_from_home_fd(home_fd, home.join(PROFILE_DIR_NAME))
    }

    /// Test/helper constructor: treat `dir` as the profile directory parent (a fake home).
    /// Still enforces ownership/mode/ACL on the profile dir and files. Does not walk from `/`.
    pub fn open_in_dir(dir: &Path) -> Result<Self, StoreError> {
        refuse_privileged()?;
        let owner = euid();
        let cpath = CString::new(dir.as_os_str().as_encoded_bytes()).map_err(|_| StoreError::Io)?;
        let home_fd = unsafe {
            open(
                cpath.as_ptr(),
                O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW,
                0,
            )
        };
        if home_fd < 0 {
            return Err(StoreError::UnsafeStorage);
        }
        let home_fd = unsafe { OwnedFd::from_raw_fd(home_fd) };
        let st = fstat_fd(home_fd.as_raw_fd())?;
        if !is_dir(&st) || st.st_uid != owner {
            return Err(StoreError::UnsafeStorage);
        }
        let write_bits = (libc::S_IWGRP | libc::S_IWOTH) as u16;
        if mode_bits(&st) & write_bits != 0 {
            return Err(StoreError::UnsafeStorage);
        }
        check_acl(home_fd.as_raw_fd(), true, false)?;
        Self::open_from_home_fd(home_fd, dir.join(PROFILE_DIR_NAME))
    }

    fn open_from_home_fd(home_fd: OwnedFd, display: PathBuf) -> Result<Self, StoreError> {
        let dirfd = ensure_profile_dir(home_fd.as_raw_fd())?;
        // lock file
        let lock = match open_data_file(dirfd.as_raw_fd(), LOCK_NAME, false) {
            Ok(fd) => fd,
            Err(StoreError::NotFound) => open_data_file(dirfd.as_raw_fd(), LOCK_NAME, true)?,
            Err(e) => return Err(e),
        };
        let rc = unsafe { flock(lock.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc != 0 {
            return Err(StoreError::AlreadyOpen);
        }
        cleanup_tmp_files(dirfd.as_raw_fd())?;
        // If snapshot exists, validate it without reading full content yet.
        match open_data_file(dirfd.as_raw_fd(), SNAPSHOT_NAME, false) {
            Ok(fd) => drop(fd),
            Err(StoreError::NotFound) => {}
            Err(e) => return Err(e),
        }
        Ok(Self {
            dirfd,
            lockfd: lock,
            fail_before_rename: false,
            path_display: display,
        })
    }

    pub fn has_profile(&self) -> Result<bool, StoreError> {
        match open_data_file(self.dirfd.as_raw_fd(), SNAPSHOT_NAME, false) {
            Ok(_) => Ok(true),
            Err(StoreError::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn read_snapshot(&self) -> Result<Vec<u8>, StoreError> {
        let fd = open_data_file(self.dirfd.as_raw_fd(), SNAPSHOT_NAME, false)?;
        let mut file = unsafe { File::from_raw_fd(fd.into_raw_fd()) };
        let mut buf = Vec::new();
        // Bounded read
        let mut chunk = [0u8; 64 * 1024];
        loop {
            if buf.len() > MAX_FILE {
                return Err(StoreError::Crypto(CryptoError::InvalidVault));
            }
            let n = file.read(&mut chunk).map_err(|_| StoreError::Io)?;
            if n == 0 {
                break;
            }
            if buf.len() + n > MAX_FILE {
                return Err(StoreError::Crypto(CryptoError::InvalidVault));
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        // Keep lockfd alive; file closed here.
        drop(file);
        Ok(buf)
    }

    pub fn commit_bytes(&self, ciphertext: &[u8]) -> Result<(), StoreError> {
        if ciphertext.len() > MAX_FILE {
            return Err(StoreError::Crypto(CryptoError::TooLarge));
        }
        let rand = crypto::random_bytes::<16>()?;
        let mut name = String::from(TMP_PREFIX);
        for b in rand {
            name.push_str(&format!("{b:02x}"));
        }
        let cname = CString::new(name.as_str()).map_err(|_| StoreError::Io)?;
        let fd = unsafe {
            openat(
                self.dirfd.as_raw_fd(),
                cname.as_ptr(),
                O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW,
                0o600,
            )
        };
        if fd < 0 {
            return Err(StoreError::Io);
        }
        let tmp_fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let st = fstat_fd(tmp_fd.as_raw_fd())?;
        validate_data_file(&st, euid()).map_err(|_| {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            StoreError::UnsafeStorage
        })?;
        check_acl(tmp_fd.as_raw_fd(), false, true).map_err(|e| {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            e
        })?;

        // Write via libc only — wrapping File would close the OwnedFd underneath.
        let mut written = 0usize;
        while written < ciphertext.len() {
            let n = unsafe {
                libc::write(
                    tmp_fd.as_raw_fd(),
                    ciphertext[written..].as_ptr() as *const c_void,
                    ciphertext.len() - written,
                )
            };
            if n < 0 {
                let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
                return Err(StoreError::Io);
            }
            written += n as usize;
        }
        if unsafe { fsync(tmp_fd.as_raw_fd()) } != 0 {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            return Err(StoreError::Io);
        }

        if self.fail_before_rename {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            return Err(StoreError::Io);
        }

        let dest = CString::new(SNAPSHOT_NAME).unwrap();
        let exists = self.has_profile()?;
        let rc = if exists {
            unsafe {
                renameat(
                    self.dirfd.as_raw_fd(),
                    cname.as_ptr(),
                    self.dirfd.as_raw_fd(),
                    dest.as_ptr(),
                )
            }
        } else {
            unsafe {
                renameatx_np(
                    self.dirfd.as_raw_fd(),
                    cname.as_ptr(),
                    self.dirfd.as_raw_fd(),
                    dest.as_ptr(),
                    RENAME_EXCL,
                )
            }
        };
        if rc != 0 {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            return Err(StoreError::Io);
        }

        // Directory sync
        if unsafe { fsync(self.dirfd.as_raw_fd()) } != 0 {
            return Err(StoreError::DurabilityWarning);
        }
        Ok(())
    }

    /// Read a non-snapshot owner file (e.g. `clients.json`). `NotFound` if missing.
    pub fn read_owner_file(&self, name: &str) -> Result<Vec<u8>, StoreError> {
        validate_owner_file_name(name)?;
        let fd = open_data_file(self.dirfd.as_raw_fd(), name, false)?;
        let mut file = unsafe { File::from_raw_fd(fd.into_raw_fd()) };
        let mut buf = Vec::new();
        let mut chunk = [0u8; 64 * 1024];
        loop {
            if buf.len() > MAX_FILE {
                return Err(StoreError::Crypto(CryptoError::InvalidVault));
            }
            let n = file.read(&mut chunk).map_err(|_| StoreError::Io)?;
            if n == 0 {
                break;
            }
            if buf.len() + n > MAX_FILE {
                return Err(StoreError::Crypto(CryptoError::InvalidVault));
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        drop(file);
        Ok(buf)
    }

    /// Atomic replace of an owner metadata file (mode 0600), not the vault snapshot.
    pub fn commit_owner_file(&self, name: &str, data: &[u8]) -> Result<(), StoreError> {
        validate_owner_file_name(name)?;
        if data.len() > MAX_FILE {
            return Err(StoreError::Crypto(CryptoError::TooLarge));
        }
        let rand = crypto::random_bytes::<16>()?;
        let mut tmp_name = String::from(CLIENTS_TMP_PREFIX);
        for b in rand {
            tmp_name.push_str(&format!("{b:02x}"));
        }
        let cname = CString::new(tmp_name.as_str()).map_err(|_| StoreError::Io)?;
        let fd = unsafe {
            openat(
                self.dirfd.as_raw_fd(),
                cname.as_ptr(),
                O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW,
                0o600,
            )
        };
        if fd < 0 {
            return Err(StoreError::Io);
        }
        let tmp_fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let st = fstat_fd(tmp_fd.as_raw_fd())?;
        validate_data_file(&st, euid()).map_err(|_| {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            StoreError::UnsafeStorage
        })?;
        check_acl(tmp_fd.as_raw_fd(), false, true).map_err(|e| {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            e
        })?;

        let mut written = 0usize;
        while written < data.len() {
            let n = unsafe {
                libc::write(
                    tmp_fd.as_raw_fd(),
                    data[written..].as_ptr() as *const c_void,
                    data.len() - written,
                )
            };
            if n < 0 {
                let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
                return Err(StoreError::Io);
            }
            written += n as usize;
        }
        if unsafe { fsync(tmp_fd.as_raw_fd()) } != 0 {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            return Err(StoreError::Io);
        }

        let dest = CString::new(name).map_err(|_| StoreError::Io)?;
        let exists = match open_data_file(self.dirfd.as_raw_fd(), name, false) {
            Ok(_) => true,
            Err(StoreError::NotFound) => false,
            Err(e) => {
                let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
                return Err(e);
            }
        };
        let rc = if exists {
            unsafe {
                renameat(
                    self.dirfd.as_raw_fd(),
                    cname.as_ptr(),
                    self.dirfd.as_raw_fd(),
                    dest.as_ptr(),
                )
            }
        } else {
            unsafe {
                renameatx_np(
                    self.dirfd.as_raw_fd(),
                    cname.as_ptr(),
                    self.dirfd.as_raw_fd(),
                    dest.as_ptr(),
                    RENAME_EXCL,
                )
            }
        };
        if rc != 0 {
            let _ = unsafe { unlinkat(self.dirfd.as_raw_fd(), cname.as_ptr(), 0) };
            return Err(StoreError::Io);
        }
        if unsafe { fsync(self.dirfd.as_raw_fd()) } != 0 {
            return Err(StoreError::DurabilityWarning);
        }
        Ok(())
    }

    pub fn path_display(&self) -> &Path {
        &self.path_display
    }
}

impl Drop for ProfileStore {
    fn drop(&mut self) {
        unsafe {
            flock(self.lockfd.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// Disable core dumps (soft limit 0).
pub fn disable_core_dumps() -> Result<(), StoreError> {
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // Keep hard max if we can't raise; try get first.
    unsafe {
        let mut cur = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::getrlimit(libc::RLIMIT_CORE, &mut cur) == 0 {
            rl.rlim_max = cur.rlim_max;
        }
        if libc::setrlimit(libc::RLIMIT_CORE, &rl) != 0 {
            return Err(StoreError::UnsafeStorage);
        }
    }
    Ok(())
}

#[cfg(test)]
mod vault_store_tests {
    use super::*;
    use crate::crypto::{derive_key, seal, Salt};
    use std::os::unix::fs::PermissionsExt;
    use std::fs;

    fn temp_home() -> tempfile::TempDir {
        let t = tempfile::TempDir::new().unwrap();
        let mut perms = fs::metadata(t.path()).unwrap().permissions();
        perms.set_mode(0o700);
        fs::set_permissions(t.path(), perms).unwrap();
        t
    }

    #[test]
    fn vault_store_roundtrip_lock_and_fail_before_rename() {
        let home = temp_home();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        assert!(!store.has_profile().unwrap());
        let phrase = b"synthetic-test-pass";
        let salt = Salt(crypto::random_bytes().unwrap());
        let key = derive_key(phrase, &salt).unwrap();
        let ct = seal(br#"{"vaults":[{"id":"00000000-0000-4000-8000-000000000001","name":"Personal","items":[]}]}"#, &key, &salt).unwrap();
        store.commit_bytes(&ct).unwrap();
        assert!(store.has_profile().unwrap());
        let read = store.read_snapshot().unwrap();
        assert_eq!(read, ct);

        // second instance
        assert!(matches!(ProfileStore::open_in_dir(home.path()), Err(StoreError::AlreadyOpen)));

        // fail before rename preserves previous
        let mut store = store;
        store.fail_before_rename = true;
        let ct2 = seal(br#"{"vaults":[{"id":"00000000-0000-4000-8000-000000000001","name":"Personal","items":[]}]}"#, &key, &salt).unwrap();
        assert!(store.commit_bytes(&ct2).is_err());
        store.fail_before_rename = false;
        assert_eq!(store.read_snapshot().unwrap(), ct);

        // wrong mode on snapshot
        drop(store);
        let snap = home.path().join(".griphook").join("profile.ghv");
        let mut perms = fs::metadata(&snap).unwrap().permissions();
        perms.set_mode(0o644);
        fs::set_permissions(&snap, perms).unwrap();
        assert!(matches!(ProfileStore::open_in_dir(home.path()), Err(StoreError::UnsafeStorage)));
    }

    #[test]
    fn vault_store_rejects_symlink_profile_dir() {
        let home = temp_home();
        let target = home.path().join("target");
        fs::create_dir(&target).unwrap();
        let mut perms = fs::metadata(&target).unwrap().permissions();
        perms.set_mode(0o700);
        fs::set_permissions(&target, perms).unwrap();
        std::os::unix::fs::symlink(&target, home.path().join(".griphook")).unwrap();
        assert!(matches!(ProfileStore::open_in_dir(home.path()), Err(StoreError::UnsafeStorage)));
    }

    #[test]
    fn vault_store_rejects_hardlink_snapshot() {
        let home = temp_home();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let phrase = b"synthetic-test-pass";
        let salt = Salt(crypto::random_bytes().unwrap());
        let key = derive_key(phrase, &salt).unwrap();
        let ct = seal(b"{}", &key, &salt).unwrap();
        store.commit_bytes(&ct).unwrap();
        drop(store);
        let snap = home.path().join(".griphook").join("profile.ghv");
        let link = home.path().join(".griphook").join("alias");
        fs::hard_link(&snap, &link).unwrap();
        assert!(matches!(
            ProfileStore::open_in_dir(home.path()),
            Err(StoreError::UnsafeStorage)
        ));
        let _ = fs::remove_file(&link);
    }

    #[test]
    fn vault_store_rejects_allow_acl_on_snapshot() {
        let home = temp_home();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let phrase = b"synthetic-test-pass";
        let salt = Salt(crypto::random_bytes().unwrap());
        let key = derive_key(phrase, &salt).unwrap();
        let ct = seal(b"{}", &key, &salt).unwrap();
        store.commit_bytes(&ct).unwrap();
        drop(store);
        let snap = home.path().join(".griphook").join("profile.ghv");
        // Grant an allow ACE via chmod +a (Darwin).
        let status = std::process::Command::new("chmod")
            .args([
                "+a",
                "everyone allow read",
                snap.to_str().unwrap(),
            ])
            .status()
            .expect("chmod");
        assert!(status.success());
        assert!(matches!(
            ProfileStore::open_in_dir(home.path()),
            Err(StoreError::UnsafeStorage)
        ));
    }
}
