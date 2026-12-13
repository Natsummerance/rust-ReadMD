//! Receipt of a successful staging probe, bound to platform and exact manifest.
//! Runtime callers must also hold a verified lease and check loader inventory.
use crate::{capability_packs, ApiError, ApiResult};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn probe_receipt(parent: &Path, id: &str, version: &str, fingerprint: &str) -> (PathBuf, Vec<u8>) {
    let prefix = if id == crate::ocr_vl::PACK {
        "ocr"
    } else {
        "media"
    };
    let path = parent.join(format!("{prefix}-probe-v1-{fingerprint}.json"));
    let expected = json!({
        "schema":1,"id":id,"version":version,"platform":capability_packs::platform(),
        "manifest_sha256":fingerprint,"result":"passed"
    });
    (
        path,
        serde_json::to_vec(&expected).expect("fixed capability receipt"),
    )
}

fn receipt_matches(path: &Path, expected: &[u8]) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|meta| meta.file_type().is_file() && meta.len() == expected.len() as u64)
        && File::open(path).is_ok_and(|file| {
            let mut bytes = Vec::new();
            file.take(expected.len() as u64 + 1)
                .read_to_end(&mut bytes)
                .is_ok()
                && bytes == expected
        })
}

fn lock_fingerprint(lock: &Value) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(lock).expect("JSON manifest"))
    )
}

pub(crate) fn installed_probe(directory: &Path, lock: &Value) -> Result<(), String> {
    let id = lock["id"].as_str().ok_or("capability_pack_invalid")?;
    let version = lock["version"].as_str().ok_or("capability_pack_invalid")?;
    require_receipt(directory, id, version, &lock_fingerprint(lock))
}

pub(crate) fn require_receipt(
    directory: &Path,
    id: &str,
    version: &str,
    fingerprint: &str,
) -> Result<(), String> {
    let parent = directory.parent().ok_or("capability_pack_invalid")?;
    let (path, expected) = probe_receipt(parent, id, version, fingerprint);
    if !receipt_matches(&path, &expected) {
        return Err("capability_pack_invalid".into());
    }
    Ok(())
}

pub(crate) fn record_install_probe(parent: &Path, lock: &Value) -> ApiResult<()> {
    let failure = || ApiError::new(422, "capability_install_failed");
    let (path, expected) = probe_receipt(
        parent,
        lock["id"].as_str().ok_or_else(failure)?,
        lock["version"].as_str().ok_or_else(failure)?,
        &lock_fingerprint(lock),
    );
    if receipt_matches(&path, &expected) {
        return Ok(());
    }
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| failure())?;
    temporary
        .write_all(&expected)
        .and_then(|_| temporary.as_file().sync_all())
        .map_err(|_| failure())?;
    temporary.persist_noclobber(path).map_err(|_| failure())?;
    Ok(())
}

pub(crate) fn clear_install_probe(parent: &Path, lock: &Value) -> bool {
    let (Some(id), Some(version)) = (lock["id"].as_str(), lock["version"].as_str()) else {
        return false;
    };
    let (path, expected) = probe_receipt(parent, id, version, &lock_fingerprint(lock));
    !receipt_matches(&path, &expected) || fs::remove_file(path).is_ok()
}
