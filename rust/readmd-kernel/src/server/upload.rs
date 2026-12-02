//! Upload selections have independent object identities while keeping their
//! display name as the leaf. No upload, derived sibling or existing file is
//! ever a replacement target. Parent lookups refuse links on every platform.
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

#[cfg(unix)]
pub(super) mod unix;
#[cfg(unix)]
use unix::Directory;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Directory;

#[derive(Debug)]
pub(super) struct Failure {
    pub cause: io::Error,
    pub retained: Option<PathBuf>,
}
impl From<io::Error> for Failure {
    fn from(cause: io::Error) -> Self {
        Self {
            cause,
            retained: None,
        }
    }
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "invalid_upload_target")
}

pub(super) fn checked_name(name: &str, ext: &str) -> Result<String, &'static str> {
    let suffix = ext.strip_prefix('.').unwrap_or(ext);
    if suffix.len() > 32
        || !suffix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err("unsupported_format");
    }
    if name.chars().any(char::is_control) {
        return Err("invalid_upload_name");
    }
    let sanitized: String = name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | '*' | '?' | '"' | ':' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim();
    let name = if trimmed.is_empty() {
        format!(
            "document.{}",
            if suffix.is_empty() { "bin" } else { suffix }
        )
    } else {
        trimmed.to_string()
    };
    let mut components = Path::new(&name).components();
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    if name.len() > 240
        || name.ends_with('.')
        || !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
        || super::PY_WINDOWS_RESERVED_NAMES.contains(&stem.as_str())
        || matches!(
            stem.as_str(),
            "CLOCK$" | "CONIN$" | "CONOUT$" | "COM¹" | "COM²" | "COM³" | "LPT¹" | "LPT²" | "LPT³"
        )
    {
        return Err("invalid_upload_name");
    }
    Ok(name)
}

pub(super) fn store(data: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, Failure> {
    store_with(data, name, bytes, |_, file, written| {
        write_body(file, bytes, written)?;
        file.sync_all()
    })
}

/// The hook is a private operation boundary used to inject write failure or
/// replacement in tests. No production request chooses a staging path or hook.
fn store_with(
    data: &Path,
    name: &str,
    bytes: &[u8],
    write: impl FnOnce(&Path, &mut File, &mut usize) -> io::Result<()>,
) -> Result<PathBuf, Failure> {
    store_with_failure_hook(data, name, bytes, write, |_| {})
}

fn store_with_failure_hook(
    data: &Path,
    name: &str,
    bytes: &[u8],
    write: impl FnOnce(&Path, &mut File, &mut usize) -> io::Result<()>,
    before_failure: impl FnOnce(&Path),
) -> Result<PathBuf, Failure> {
    // Only the host-selected data root may contain trusted OS aliases (for
    // example /var on Apple platforms). No request can choose this root.
    let data = crate::paths::strip_verbatim(std::fs::canonicalize(data)?);
    let root = Directory::open(&data)?;
    let uploads = root.child("uploads", false)?;
    let stage_name = format!("upload-{}", uuid::Uuid::new_v4().simple());
    let stage = uploads.child(&stage_name, true).map_err(|cause| Failure {
        cause,
        retained: Some(uploads.path().join(&stage_name)),
    })?;
    let target = stage.path().join(name);
    let mut created = None;
    let mut written = 0usize;
    let result = (|| {
        if !stage.still_named() {
            return Err(invalid());
        }
        let file = stage.create_file(name)?;
        created = Some(file);
        let file = created.as_mut().unwrap();
        write(&target, file, &mut written)?;
        if written != bytes.len()
            || !stage.still_named()
            || !stage.names_file(name, file)?
            || !matches_bytes(file, bytes)?
        {
            return Err(invalid());
        }
        Ok(target.clone())
    })();
    match result {
        Ok(path) => Ok(path),
        Err(cause) => {
            let retained_path = stage.path().to_path_buf();
            let file_existed = created.is_some();
            drop(created);
            before_failure(&target);
            // A same-inode writer can change bytes after any pre-unlink check
            // on Unix. Once a file exists, retain it on every failure on all
            // platforms; never trade another writer's bytes for temp cleanup.
            if file_existed {
                return Err(Failure {
                    cause,
                    retained: Some(retained_path),
                });
            }
            // Only a never-populated directory is eligible for automatic
            // reclamation. The final rmdir refuses any newly inserted child.
            let directory_witness = if stage.still_named() {
                stage.witness()
            } else {
                Err(invalid())
            };
            let parent_witness = if uploads.still_named() {
                uploads.witness()
            } else {
                Err(invalid())
            };
            drop(stage);
            drop(uploads);
            drop(root);
            let removed_directory = directory_witness.as_ref().is_ok_and(|directory| {
                parent_witness.as_ref().is_ok_and(|parent| {
                    crate::task_workspace::remove_empty_upload_directory(
                        &retained_path,
                        directory,
                        parent,
                    )
                    .unwrap_or(false)
                })
            });
            Err(Failure {
                cause,
                retained: (!removed_directory).then_some(retained_path),
            })
        }
    }
}

fn write_body(file: &mut File, bytes: &[u8], written: &mut usize) -> io::Result<()> {
    // Track completeness without treating an earlier prefix as deletion proof.
    while *written < bytes.len() {
        match file.write(&bytes[*written..]) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "upload_write_failed",
                ))
            }
            Ok(count) => *written += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn matches_bytes(file: &mut File, expected: &[u8]) -> io::Result<bool> {
    if file.metadata()?.len() != expected.len() as u64 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(0))?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut remaining = expected.len();
    while remaining > 0 {
        let limit = remaining.min(buffer.len());
        let count = file.read(&mut buffer[..limit])?;
        if count == 0 {
            return Ok(false);
        }
        digest.update(&buffer[..count]);
        remaining -= count;
    }
    let mut extra = [0u8; 1];
    Ok(file.read(&mut extra)? == 0
        && digest.finalize().as_slice() == Sha256::digest(expected).as_slice())
}

#[cfg(test)]
mod tests;
