use super::*;
use std::{
    ffi::CString,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    sync::Arc,
};

#[cfg(target_os = "android")]
const DIR: i32 = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
#[cfg(not(target_os = "android"))]
const DIR: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
pub(super) struct Directory {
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
    if value.is_empty() || value == "." || value == ".." || value.contains('/') {
        return Err(invalid());
    }
    CString::new(value).map_err(|_| invalid())
}
fn identity(file: &File) -> io::Result<(u64, u64)> {
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}
impl Directory {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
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
    pub(super) fn child(&self, name: &str, exclusive: bool) -> io::Result<Self> {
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
    fn file(&self) -> &File {
        self.anchors.last().unwrap()
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    pub(super) fn still_named(&self) -> bool {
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
    pub(super) fn names_file(&self, name: &str, file: &File) -> io::Result<bool> {
        let named = self.read_file(name)?;
        let metadata = named.metadata()?;
        Ok(metadata.is_file() && metadata.nlink() == 1 && identity(file)? == identity(&named)?)
    }
    pub(super) fn witness(&self) -> io::Result<File> {
        self.file().try_clone()
    }
}
