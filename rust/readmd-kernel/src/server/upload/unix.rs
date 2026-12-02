use super::*;
use std::{
    ffi::{CStr, CString, OsStr},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    sync::Arc,
};

// Directory-relative operations need search permission, not directory listing.
// O_PATH still retains the inode and preserves O_DIRECTORY/O_NOFOLLOW checks.
#[cfg(any(target_os = "linux", target_os = "android"))]
const DIR: i32 = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const DIR: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
#[derive(Clone)]
pub(crate) struct Directory {
    path: PathBuf,
    anchors: Vec<Arc<File>>,
    identities: Vec<(u64, u64)>,
}
fn descriptor(fd: i32) -> io::Result<File> {
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}
fn leaf(value: &str) -> io::Result<CString> {
    entry_name(OsStr::new(value))
}
fn entry_name(value: &OsStr) -> io::Result<CString> {
    let value = value.as_bytes();
    if value.is_empty() || value == b"." || value == b".." || value.contains(&b'/') {
        return Err(invalid());
    }
    CString::new(value).map_err(|_| invalid())
}
fn identity(file: &File) -> io::Result<(u64, u64)> {
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}
fn entry_identity(directory: &File, name: &CStr) -> io::Result<(u64, u64)> {
    let mut metadata = std::mem::MaybeUninit::<libc::stat>::uninit();
    if unsafe { libc::fstatat(directory.as_raw_fd(), name.as_ptr(), metadata.as_mut_ptr(), libc::AT_SYMLINK_NOFOLLOW) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let metadata = unsafe { metadata.assume_init() };
    let kind = metadata.st_mode & libc::S_IFMT;
    if kind != libc::S_IFREG && kind != libc::S_IFDIR {
        return Err(invalid());
    }
    Ok((metadata.st_dev as u64, metadata.st_ino as u64))
}
fn rename_noreplace(source: i32, name: &CStr, destination: i32, target: &CStr) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let result = unsafe { libc::renameatx_np(source, name.as_ptr(), destination, target.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let result = unsafe { libc::syscall(libc::SYS_renameat2, source, name.as_ptr(), destination, target.as_ptr(), libc::RENAME_NOREPLACE) };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android")))]
    {
        let _ = (source, name, destination, target);
        return Err(io::Error::new(io::ErrorKind::Unsupported, "atomic_move_unsupported"));
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android"))]
    if result == 0 {
        Ok(())
    } else {
        let cause = io::Error::last_os_error();
        if cause.raw_os_error().is_some_and(|code| code == libc::ENOSYS || code == libc::EOPNOTSUPP || code == libc::ENOTSUP || code == libc::EINVAL) {
            Err(io::Error::new(io::ErrorKind::Unsupported, "atomic_move_unsupported"))
        } else {
            Err(cause)
        }
    }
}
impl Directory {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(invalid());
        }
        let root = descriptor(unsafe { libc::open(c"/".as_ptr(), DIR) })?;
        let mut result = Self {
            path: PathBuf::from("/"),
            identities: vec![identity(&root)?],
            anchors: vec![Arc::new(root)],
        };
        for part in path.components() {
            match part {
                Component::RootDir => (),
                Component::Normal(name) => result = result.open_child(name.as_bytes())?,
                _ => return Err(invalid()),
            }
        }
        Ok(result)
    }
    fn open_child(&self, name: &[u8]) -> io::Result<Self> {
        let name = CString::new(name).map_err(|_| invalid())?;
        let file =
            descriptor(unsafe { libc::openat(self.file().as_raw_fd(), name.as_ptr(), DIR) })?;
        let mut anchors = self.anchors.clone();
        let mut identities = self.identities.clone();
        identities.push(identity(&file)?);
        anchors.push(Arc::new(file));
        Ok(Self {
            path: self.path.join(std::ffi::OsStr::from_bytes(name.as_bytes())),
            anchors,
            identities,
        })
    }
    pub(crate) fn child(&self, name: &str, exclusive: bool) -> io::Result<Self> {
        let value = leaf(name)?;
        let result = unsafe { libc::mkdirat(self.file().as_raw_fd(), value.as_ptr(), 0o700) };
        if result != 0 {
            let error = io::Error::last_os_error();
            if exclusive || error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        self.open_child(value.as_bytes())
    }
    pub(crate) fn existing_child(&self,name:&str)->io::Result<Self>{
        self.open_child(leaf(name)?.as_bytes())
    }
    pub(crate) fn open_rw_file(&self,name:&str,create:bool)->io::Result<File>{
        let name=leaf(name)?;
        descriptor(unsafe{libc::openat(self.file().as_raw_fd(),name.as_ptr(),
            libc::O_RDWR|libc::O_NOFOLLOW|libc::O_CLOEXEC|libc::O_NONBLOCK|if create{libc::O_CREAT}else{0},0o600)})
    }
    fn file(&self) -> &File {
        self.anchors.last().unwrap()
    }
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
    pub(crate) fn still_named(&self) -> bool {
        Self::open(&self.path).is_ok_and(|named| named.identities == self.identities)
    }
    pub(super) fn create_file(&self, name: &str) -> io::Result<File> {
        let name = leaf(name)?;
        descriptor(unsafe {
            libc::openat(
                self.file().as_raw_fd(),
                name.as_ptr(),
                libc::O_CREAT | libc::O_EXCL | libc::O_RDWR | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        })
    }
    pub(super) fn read_file(&self, name: &str) -> io::Result<File> {
        let name = leaf(name)?;
        descriptor(unsafe {
            libc::openat(
                self.file().as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        })
    }
    pub(crate) fn names_file(&self, name: &str, file: &File) -> io::Result<bool> {
        let named = self.read_file(name)?;
        let metadata = named.metadata()?;
        Ok(metadata.is_file() && metadata.nlink() == 1 && identity(file)? == identity(&named)?)
    }
    pub(crate) fn witness(&self) -> io::Result<File> {
        self.file().try_clone()
    }
    /// Move a regular file or directory between verified parents. The native
    /// operation never replaces an occupant and never follows a final link.
    /// An uncertain post-move identity is retained, never deleted or moved back.
    pub(crate) fn move_noreplace(&self, name: &OsStr, destination: &Self, target: &OsStr) -> io::Result<()> {
        self.move_noreplace_with(name, destination, target, || {}, rename_noreplace)
    }
    fn move_noreplace_with(
        &self, name: &OsStr, destination: &Self, target: &OsStr,
        before_native: impl FnOnce(),
        native: impl FnOnce(i32, &CStr, i32, &CStr) -> io::Result<()>,
    ) -> io::Result<()> {
        let name = entry_name(name)?;
        let target = entry_name(target)?;
        // Keep the source inode alive across the syscall, so an unlinked
        // source cannot be replaced by a newly allocated identical inode.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let flags = libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // Darwin O_EVTONLY still requests read access under the default process
        // policy. Reject unreadable sources rather than changing global policy
        // or dropping the live inode witness for a stat-only check.
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK;
        let source = descriptor(unsafe { libc::openat(self.file().as_raw_fd(), name.as_ptr(), flags) })?;
        let metadata = source.metadata()?;
        if (!metadata.is_file() && !metadata.is_dir())
            || !self.still_named() || !destination.still_named()
            || entry_identity(self.file(), &name)? != identity(&source)? {
            return Err(invalid());
        }
        // This private boundary reproduces the final check/syscall window in
        // regression tests. No production caller supplies callbacks or paths.
        before_native();
        native(self.file().as_raw_fd(), &name, destination.file().as_raw_fd(), &target)?;
        if !self.still_named() || !destination.still_named()
            || entry_identity(destination.file(), &target)? != identity(&source)? {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "atomic_move_retained"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "unix/move_tests.rs"]
mod move_tests;

#[cfg(test)]
#[path = "unix/permission_tests.rs"]
mod permission_tests;
