//! Unwired mobile font-space primitives. These do not grant an installation
//! permit, hold install admission, create a staging journal, or publish a pack.
//! A future caller must do all four under the existing exclusive guards.
//! Reservations belong to the actual new payload inode; there is no dummy
//! file whose deletion is mistaken for a transferable space reservation.
#![allow(dead_code)]
use super::*;
use crate::server::AnchoredDirectory;
use std::{
    ffi::CString,
    io::{self, Read, Seek, SeekFrom, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
};

#[path = "mobile/native.rs"]
mod native;

fn fail(reason: &str) -> ApiError {
    ApiError::new(422, "capability_install_failed").noted("reason", reason)
}
fn native_error(cause: io::Error, retained: bool) -> ApiError {
    let code = cause.raw_os_error();
    let reason = if code.is_some_and(|n| n == libc::ENOSPC || n == libc::EDQUOT) {
        "insufficient_space"
    } else if cause.kind() == io::ErrorKind::Unsupported
        || code.is_some_and(|n| {
            n == libc::ENOSYS || n == libc::ENOTSUP || n == libc::EOPNOTSUPP || n == libc::EINVAL
        })
    {
        "space_reservation_unsupported"
    } else {
        "space_reservation_failed"
    };
    let status = if reason == "insufficient_space" {
        507
    } else {
        422
    };
    ApiError::new(status, "capability_install_failed")
        .noted("reason", reason)
        .noted_json("retained", json!(retained))
}
fn cancelled() -> ApiResult<()> {
    if crate::speech::cancelled() {
        Err(ApiError::new(422, "cancelled"))
    } else {
        Ok(())
    }
}

struct Expected {
    size: u64,
    digest: String,
}

/// The Plan is a preflight for the whole transaction. Only each successfully
/// returned Reservation reserves that payload's own data blocks; input files,
/// journals, directories and the safety margin are NOT reserved by this object.
pub(in crate::capability_packs) struct Admission {
    plan: Plan,
    anchor: Arc<native::Anchor>,
    manifest: String,
    files: BTreeMap<String, Expected>,
    reserved: BTreeSet<String>,
}
impl Admission {
    /// `data` is the native host-selected private App root, never a request
    /// path. Only that boundary may resolve aliases; all managed descendants
    /// are descriptor-relative no-follow lookups. No directories are created.
    pub(in crate::capability_packs) fn read(data: &Path, lock: &Value) -> ApiResult<Self> {
        if lock["id"] != "fonts"
            || lock["platform"] != "universal"
            || lock["version"] != crate::publication_fonts::VERSION
        {
            return Err(error());
        }
        let files = checked_files(lock)?;
        let mut expected = BTreeMap::new();
        for file in files {
            if file["executable"] == true {
                return Err(error());
            }
            let size = file["size"].as_u64().ok_or_else(error)?;
            native::length(size).map_err(|cause| native_error(cause, false))?;
            expected.insert(
                file["path"].as_str().ok_or_else(error)?.to_owned(),
                Expected {
                    size,
                    digest: file["sha256"].as_str().ok_or_else(error)?.to_owned(),
                },
            );
        }
        let data = data.canonicalize().map_err(|_| fail("space_query"))?;
        let mut directory = AnchoredDirectory::open(&data).map_err(|_| fail("space_query"))?;
        for name in ["capabilities", crate::capability_store::PROTOCOL, "fonts"] {
            if !directory.still_named() {
                return Err(fail("space_identity_changed"));
            }
            directory = directory
                .existing_child(name)
                .map_err(|_| fail("space_query"))?;
        }
        let anchor = native::Anchor::read(directory).map_err(|cause| native_error(cause, false))?;
        let capacity = anchor
            .capacity()
            .map_err(|cause| native_error(cause, false))?;
        let mut plan = estimate(lock, capacity.unit)?;
        fits(&plan, capacity.bytes)?;
        fits_inodes(&plan, capacity.inodes)?;
        plan.available_bytes = Some(capacity.bytes);
        plan.available_inodes = capacity.inodes;
        plan.volume_identity = Some(capacity.identity);
        Ok(Self {
            plan,
            anchor: Arc::new(anchor),
            manifest: hash(&serde_json::to_vec(lock).map_err(|_| error())?),
            files: expected,
            reserved: BTreeSet::new(),
        })
    }
    pub(in crate::capability_packs) fn plan(&self) -> &Plan {
        &self.plan
    }
    pub(in crate::capability_packs) fn verify(&self) -> ApiResult<()> {
        self.anchor
            .verify()
            .map_err(|cause| native_error(cause, false))
    }
    /// The caller has already journalled and created this one payload root
    /// and its manifest directories. Existing files are never opened for write.
    /// All errors after exclusive create retain the inode and allocated space.
    pub(in crate::capability_packs) fn reserve_file(
        &mut self,
        staging: &Path,
        relative: &str,
    ) -> ApiResult<Reservation> {
        self.reserve_with(staging, relative, native::allocate)
    }
    fn reserve_with(
        &mut self,
        staging: &Path,
        relative: &str,
        allocate: impl FnOnce(&fs::File, u64) -> io::Result<()>,
    ) -> ApiResult<Reservation> {
        cancelled()?;
        self.verify()?;
        let expected = self.files.get(relative).ok_or_else(error)?;
        if self.reserved.contains(relative) || staging.parent() != Some(self.anchor.path()) {
            return Err(error());
        }
        let stage = staging
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(error)?;
        let suffix = stage.strip_prefix("install-").ok_or_else(error)?;
        if uuid::Uuid::parse_str(suffix).is_err() {
            return Err(error());
        }
        let mut parent = self
            .anchor
            .directory()
            .existing_child(stage)
            .map_err(|_| fail("space_identity_changed"))?;
        let mut parts = relative.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                break;
            }
            parent = parent
                .existing_child(part)
                .map_err(|_| fail("space_identity_changed"))?;
        }
        if !parent.still_named() {
            return Err(fail("space_identity_changed"));
        }
        let name = Path::new(relative)
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(error)?
            .to_owned();
        let c_name = CString::new(name.as_bytes()).map_err(|_| error())?;
        let witness = parent.witness().map_err(|_| fail("space_query"))?;
        let fd = unsafe {
            libc::openat(
                witness.as_raw_fd(),
                c_name.as_ptr(),
                libc::O_CREAT | libc::O_EXCL | libc::O_RDWR | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(native_error(io::Error::last_os_error(), false));
        }
        let file = unsafe { fs::File::from_raw_fd(fd) };
        let reservation = Reservation {
            file,
            parent,
            name,
            relative: relative.into(),
            expected_size: expected.size,
            expected_digest: expected.digest.clone(),
            manifest: self.manifest.clone(),
            anchor: self.anchor.clone(),
            written: 0,
            poisoned: false,
            digest: Sha256::new(),
        };
        reservation
            .verify()
            .map_err(|cause| native_error(cause, true))?;
        cancelled().map_err(|cause| cause.noted_json("retained", json!(true)))?;
        allocate(&reservation.file, expected.size).map_err(|cause| native_error(cause, true))?;
        reservation
            .verify()
            .map_err(|cause| native_error(cause, true))?;
        native::verify_allocation(&reservation.file, expected.size)
            .map_err(|cause| native_error(cause, true))?;
        cancelled().map_err(|cause| cause.noted_json("retained", json!(true)))?;
        self.reserved.insert(relative.into());
        Ok(reservation)
    }
}

pub(in crate::capability_packs) struct Reservation {
    file: fs::File,
    parent: AnchoredDirectory,
    name: String,
    relative: String,
    expected_size: u64,
    expected_digest: String,
    manifest: String,
    anchor: Arc<native::Anchor>,
    written: u64,
    poisoned: bool,
    digest: Sha256,
}
pub(in crate::capability_packs) struct Receipt {
    pub relative: String,
    pub bytes: u64,
    pub sha256: String,
    pub manifest_sha256: String,
    // Retain the checked inode and directory anchors through the receipt's
    // lifetime. This still is not a content CAS or a commit authorization.
    _owner: Reservation,
}
impl std::fmt::Debug for Receipt {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("ReservedPayload")
            .field("relative", &self.relative)
            .field("bytes", &self.bytes)
            .field("sha256", &self.sha256)
            .finish()
    }
}
impl Reservation {
    fn verify(&self) -> io::Result<()> {
        self.anchor.verify()?;
        let metadata = self.file.metadata()?;
        if !self.parent.still_named()
            || !metadata.is_file()
            || metadata.nlink() != 1
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
            || !self.parent.names_file(&self.name, &self.file)?
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "space_identity_changed",
            ));
        }
        self.anchor.same_volume(&self.file)
    }
    /// A receipt proves a checked temporary payload, not a committed font pack
    /// or power-loss durability. No filename or prefix authorizes cleanup.
    pub(in crate::capability_packs) fn finish(mut self) -> ApiResult<Receipt> {
        cancelled().map_err(|cause| cause.noted_json("retained", json!(true)))?;
        if self.poisoned
            || self.written != self.expected_size
            || format!("{:x}", self.digest.clone().finalize()) != self.expected_digest
        {
            return Err(fail("space_payload_incomplete").noted_json("retained", json!(true)));
        }
        let mut read_cancelled = None;
        let verified = (|| -> io::Result<String> {
            self.verify()?;
            if self.file.metadata()?.len() != self.expected_size {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.file.sync_all()?;
            self.file.seek(SeekFrom::Start(0))?;
            let mut actual = Sha256::new();
            let mut body = (&mut self.file).take(self.expected_size + 1);
            let mut buffer = [0u8; 8192];
            let mut read = 0u64;
            loop {
                if let Err(cause) = cancelled() {
                    read_cancelled = Some(cause);
                    return Err(io::Error::other("reservation_read_cancelled"));
                }
                let count = body.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                read = read
                    .checked_add(count as u64)
                    .ok_or(io::ErrorKind::InvalidData)?;
                actual.update(&buffer[..count]);
            }
            if read != self.expected_size {
                return Err(io::ErrorKind::InvalidData.into());
            }
            drop(body);
            self.verify()?;
            Ok(format!("{:x}", actual.finalize()))
        })()
        .map_err(|cause| match read_cancelled {
            Some(cancelled) => cancelled.noted_json("retained", json!(true)),
            None => native_error(cause, true),
        })?;
        if verified != self.expected_digest {
            return Err(fail("space_payload_changed").noted_json("retained", json!(true)));
        }
        cancelled().map_err(|cause| cause.noted_json("retained", json!(true)))?;
        Ok(Receipt {
            relative: self.relative.clone(),
            bytes: self.expected_size,
            sha256: verified,
            manifest_sha256: self.manifest.clone(),
            _owner: self,
        })
    }
}
impl Write for Reservation {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Write::write_all retries Interrupted forever. Cancellation and a
        // poisoned reservation must be terminal errors for that caller too.
        if self.poisoned || crate::speech::cancelled() {
            self.poisoned = true;
            return Err(io::Error::other("reservation_cancelled_or_failed"));
        }
        let end = self
            .written
            .checked_add(bytes.len() as u64)
            .ok_or(io::ErrorKind::InvalidInput)?;
        if end > self.expected_size {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.verify()?;
        match self.file.write(bytes) {
            Ok(count) => {
                self.written += count as u64;
                self.digest.update(&bytes[..count]);
                Ok(count)
            }
            Err(cause) => {
                self.poisoned = true;
                Err(cause)
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.verify()?;
        self.file.flush()
    }
}
// No Drop implementation: no failure, cancellation, crash recovery or unknown
// object can trigger deletion from this primitive.

// A Linux desktop temp directory may be overlayfs/tmpfs rather than an Android
// App's ext4/F2FS volume. Compile that adapter there, but do not pretend those
// volumes are Android private-storage acceptance fixtures.
#[cfg(all(test, not(target_os = "linux")))]
#[path = "mobile/tests.rs"]
mod tests;

#[cfg(all(test, not(target_os = "linux")))]
#[path = "mobile/read_cancel_tests.rs"]
mod read_cancel_tests;
