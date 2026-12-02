use super::*;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "space_identity_changed")
}
fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "space_reservation_unsupported")
}

pub(super) fn length(size: u64) -> io::Result<i64> {
    i64::try_from(size).map_err(|_| io::ErrorKind::InvalidInput.into())
}
fn stat(file: &fs::File) -> io::Result<libc::statvfs> {
    let mut result = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::fstatvfs(file.as_raw_fd(), result.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { result.assume_init() })
}
fn filesystem(file: &fs::File) -> io::Result<()> {
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let stat = unsafe { stat.assume_init() };
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if stat.f_fstypename[..5]
        .iter()
        .map(|n| *n as u8)
        .ne(b"apfs\0".iter().copied())
    {
        return Err(unsupported());
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if !matches!(stat.f_type as u32, 0xef53 | 0xf2f52010) {
        return Err(unsupported());
    }
    Ok(())
}
pub(super) struct Capacity {
    pub bytes: u64,
    pub unit: u64,
    pub inodes: Option<u64>,
    pub identity: String,
}
pub(super) struct Anchor {
    directory: AnchoredDirectory,
    file: fs::File,
    device: u64,
    inode: u64,
    fsid: u64,
    unit: u64,
}
impl Anchor {
    pub(super) fn read(directory: AnchoredDirectory) -> io::Result<Self> {
        if !directory.still_named() {
            return Err(invalid());
        }
        // Android directory anchors are O_PATH; obtain a stat-capable read FD
        // through that anchor, not through a second mutable pathname lookup.
        let witness = directory.witness()?;
        let fd = unsafe {
            libc::openat(
                witness.as_raw_fd(),
                c".".as_ptr(),
                libc::O_RDONLY
                    | libc::O_DIRECTORY
                    | libc::O_NOFOLLOW
                    | libc::O_CLOEXEC
                    | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { fs::File::from_raw_fd(fd) };
        let metadata = file.metadata()?;
        if !metadata.is_dir() || metadata.uid() != unsafe { libc::geteuid() } {
            return Err(invalid());
        }
        filesystem(&file)?;
        let capacity = stat(&file)?;
        let unit = capacity.f_frsize as u64;
        if unit == 0 || unit > 16 * 1024 * 1024 {
            return Err(invalid());
        }
        let anchor = Self {
            directory,
            file,
            device: metadata.dev(),
            inode: metadata.ino(),
            fsid: capacity.f_fsid as u64,
            unit,
        };
        anchor.verify()?;
        Ok(anchor)
    }
    pub(super) fn path(&self) -> &Path {
        self.directory.path()
    }
    pub(super) fn directory(&self) -> &AnchoredDirectory {
        &self.directory
    }
    pub(super) fn same_volume(&self, file: &fs::File) -> io::Result<()> {
        let capacity = stat(file)?;
        if file.metadata()?.dev() != self.device
            || capacity.f_fsid as u64 != self.fsid
            || capacity.f_frsize as u64 != self.unit
        {
            return Err(invalid());
        }
        filesystem(file)
    }
    pub(super) fn verify(&self) -> io::Result<()> {
        if !self.directory.still_named() {
            return Err(invalid());
        }
        let current = self.directory.witness()?;
        let metadata = current.metadata()?;
        if metadata.dev() != self.device || metadata.ino() != self.inode {
            return Err(invalid());
        }
        self.same_volume(&self.file)
    }
    pub(super) fn capacity(&self) -> io::Result<Capacity> {
        self.verify()?;
        let capacity = stat(&self.file)?;
        let bytes = (capacity.f_bavail as u64)
            .checked_mul(self.unit)
            .ok_or_else(invalid)?;
        // This is a filesystem preflight, not app/project quota entitlement.
        // The actual payload fallocate/F_PREALLOCATE must succeed separately.
        Ok(Capacity {
            bytes,
            unit: self.unit,
            inodes: (capacity.f_files > 0).then_some(capacity.f_favail as u64),
            identity: format!("mobile:{}:{:016x}", self.device, self.fsid),
        })
    }
}

pub(super) fn allocate(file: &fs::File, size: u64) -> io::Result<()> {
    let metadata = file.metadata()?;
    // This is only called immediately after our O_EXCL create. No existing
    // installed file, document, or caller-supplied descriptor is allocated.
    if !metadata.is_file() || metadata.len() != 0 || metadata.nlink() != 1 || metadata.blocks() != 0
    {
        return Err(invalid());
    }
    let size = length(size)?;
    if size == 0 {
        return Ok(());
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let mut store = libc::fstore_t {
            fst_flags: libc::F_ALLOCATEALL,
            fst_posmode: libc::F_PEOFPOSMODE,
            fst_offset: 0,
            fst_length: size,
            fst_bytesalloc: 0,
        };
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &mut store) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if store.fst_bytesalloc < size {
            return Err(unsupported());
        }
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        // Direct native operation: never glibc posix_fallocate's zero-writing
        // emulation. KEEP_SIZE prevents zero tails being mistaken for input.
        if unsafe { libc::fallocate64(file.as_raw_fd(), libc::FALLOC_FL_KEEP_SIZE, 0, size) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    verify_allocation(file, size as u64)
}
pub(super) fn verify_allocation(file: &fs::File, size: u64) -> io::Result<()> {
    let metadata = file.metadata()?;
    if metadata.len() != 0 || metadata.blocks().checked_mul(512).ok_or_else(invalid)? < size {
        return Err(unsupported());
    }
    Ok(())
}
