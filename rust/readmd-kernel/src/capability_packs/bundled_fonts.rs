//! Read-only mobile publication resources. Build staging validates the single
//! reviewed public package; runtime independently checks the application lock
//! and real glyphs. This never enables a managed installation or recovery write.
use super::*;
use crate::document_operations as operations;
const FILES: [&str; 7] = [
    "fonts/ReadMDSansSC-Regular.ttf",
    "fonts/ReadMDSansSC-Bold.ttf",
    "fonts/ReadMDSerifSC-Regular.ttf",
    "fonts/ReadMDSerifSC-Bold.ttf",
    "licenses/NotoSansSC-OFL.txt",
    "licenses/NotoSerifSC-OFL.txt",
    "NOTICE",
];

#[cfg(test)]
thread_local! { static TEST_ENABLED:std::cell::Cell<bool>=const { std::cell::Cell::new(false) }; }
#[cfg(test)]
thread_local! { static TEST_PINS:std::cell::Cell<u64>=const{std::cell::Cell::new(0)};static TEST_VALIDATIONS:std::cell::Cell<u64>=const{std::cell::Cell::new(0)}; }
fn enabled() -> bool {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        return true;
    }
    #[cfg(test)]
    if TEST_ENABLED.with(|value| value.get()) {
        return true;
    }
    false
}

pub(super) fn directory(assets: &Path, id: &str) -> ApiResult<Option<PathBuf>> {
    if id != "fonts" || !enabled() {
        return Ok(None);
    }
    // This root comes only from native App initialization, never the request.
    let assets = assets.canonicalize().map_err(|_| error())?;
    let parent = assets.join("publication-fonts");
    match fs::symlink_metadata(&parent) {
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(error()),
        Ok(_) => real_directory(&parent)?,
    }
    let directory = parent.join(crate::publication_fonts::VERSION);
    real_directory(&directory)?;
    if directory.canonicalize().map_err(|_| error())? != directory {
        return Err(error());
    }
    Ok(Some(directory))
}

fn inventory(
    root: &Path,
    relative: &str,
    result: &mut BTreeSet<String>,
    check: &dyn Fn() -> ApiResult<()>,
) -> ApiResult<()> {
    check()?;
    real_directory(&root.join(relative))?;
    for entry in fs::read_dir(root.join(relative)).map_err(|_| error())? {
        check()?;
        let entry = entry.map_err(|_| error())?;
        let name = entry.file_name().into_string().map_err(|_| error())?;
        let name = if relative.is_empty() {
            name
        } else {
            format!("{relative}/{name}")
        };
        if !crate::capability_archive::safe_name(&name) || result.len() > 16 {
            return Err(error());
        }
        let metadata = fs::symlink_metadata(entry.path()).map_err(|_| error())?;
        if metadata.file_type().is_symlink() {
            return Err(error());
        }
        if metadata.is_dir() {
            // The format has just these two fixed directories. No arbitrary
            // recursive walk, even if an external actor adds a directory.
            if !matches!(name.as_str(), "fonts" | "licenses") {
                return Err(error());
            }
            inventory(root, &name, result, check)?;
        } else if metadata.is_file() {
            if !result.insert(name) {
                return Err(error());
            }
        } else {
            return Err(error());
        }
    }
    Ok(())
}

/// Hash and probe the same anchored, bounded observations. Recheck the named
/// tree afterward; ready never means just a manifest/receipt or file prefix.
/// The returned owned bytes are the lease's resources. Android's private
/// asset copy may change later; consumers must not reopen those path names.
pub(super) fn validate(
    directory: &Path,
    lock: &Value,
    check: &dyn Fn() -> ApiResult<()>,
) -> ApiResult<Arc<crate::publication_fonts::FrozenFiles>> {
    #[cfg(test)]
    TEST_VALIDATIONS.with(|value| value.set(value.get() + 1));
    check()?;
    if lock["id"] != "fonts"
        || lock["platform"] != "universal"
        || lock["version"] != crate::publication_fonts::VERSION
    {
        return Err(error());
    }
    let files = checked_files(lock)?;
    if files.len() != 7 {
        return Err(error());
    }
    let expected = files
        .iter()
        .map(|item| item["path"].as_str().map(str::to_owned).ok_or_else(error))
        .collect::<ApiResult<BTreeSet<_>>>()?;
    if expected != FILES.into_iter().map(str::to_owned).collect()
        || files.iter().any(|item| {
            item["executable"] == true
                || item["size"]
                    .as_u64()
                    .is_none_or(|size| size > 16 * 1024 * 1024)
        })
        || files
            .iter()
            .try_fold(0u64, |total, item| {
                total.checked_add(item["size"].as_u64()?)
            })
            .is_none_or(|total| total > 64 * 1024 * 1024)
    {
        return Err(error());
    }
    let root_identity = operations::directory_identity(directory).map_err(|_| error())?;
    let assets = directory
        .parent()
        .and_then(Path::parent)
        .ok_or_else(error)?;
    let receipt_path = assets.join("publication-fonts.receipt.json");
    let lock_path = assets
        .join("capabilities")
        .join(spec("fonts")?.lock_filename());
    let observe_metadata = |path: &Path| -> ApiResult<operations::ObservedFile> {
        match operations::observe(path, 65536).map_err(|_| error())? {
            operations::Observation::Regular(file) => Ok(file),
            _ => Err(error()),
        }
    };
    let receipt_file = observe_metadata(&receipt_path)?;
    let lock_file = observe_metadata(&lock_path)?;
    let receipt: Value = serde_json::from_slice(receipt_file.bytes()).map_err(|_| error())?;
    let parsed_lock: Value = serde_json::from_slice(lock_file.bytes()).map_err(|_| error())?;
    let entry = crate::capability_delivery::checked_entry(assets, "fonts")?;
    let expected_receipt = json!({"schema":1,"provider":"readmd-bundled-publication-fonts-v1","id":"fonts","version":crate::publication_fonts::VERSION,
        "phase":"complete","package_sha256":entry["sha256"],"lock_sha256":lock_file.fingerprint().revision,
        "bytes":entry["installedBytes"],"files":lock["files"]});
    if &parsed_lock != lock || receipt != expected_receipt {
        return Err(error());
    }
    let mut names = BTreeSet::new();
    inventory(directory, "", &mut names, check)?;
    if names != expected {
        return Err(error());
    }
    let mut observed = Vec::new();
    for item in files {
        check()?;
        let name = item["path"].as_str().ok_or_else(error)?;
        let size = item["size"].as_u64().ok_or_else(error)?;
        let file = match operations::observe(&directory.join(name), size).map_err(|_| error())? {
            operations::Observation::Regular(file) => file,
            _ => return Err(error()),
        };
        if file.bytes().len() as u64 != size
            || Some(file.fingerprint().revision.as_str()) != item["sha256"].as_str()
        {
            return Err(error());
        }
        if name.starts_with("fonts/") {
            let face = ttf_parser::Face::parse(file.bytes(), 0).map_err(|_| error())?;
            if matches!(
                face.permissions(),
                Some(ttf_parser::Permissions::Restricted)
            ) || !face.is_subsetting_allowed()
            {
                return Err(error());
            }
            for character in "研究论文书籍α∑".chars() {
                let glyph = face
                    .glyph_index(character)
                    .filter(|glyph| glyph.0 != 0)
                    .ok_or_else(error)?;
                if face.glyph_hor_advance(glyph).is_none()
                    || face.glyph_bounding_box(glyph).is_none()
                {
                    return Err(error());
                }
            }
        }
        observed.push((name.to_owned(), file));
    }
    for (name, first) in &observed {
        check()?;
        if !operations::matches_publication(
            &directory.join(name),
            first.fingerprint().identity.as_str(),
            &first.fingerprint().revision,
            Some(first.bytes().len() as u64),
        )
        .map_err(|_| error())?
        {
            return Err(error());
        }
        check()?;
    }
    names.clear();
    inventory(directory, "", &mut names, check)?;
    if names != expected
        || operations::directory_identity(directory).map_err(|_| error())? != root_identity
    {
        return Err(error());
    }
    check()?;
    if observe_metadata(&receipt_path)?.fingerprint() != receipt_file.fingerprint()
        || observe_metadata(&lock_path)?.fingerprint() != lock_file.fingerprint()
    {
        return Err(error());
    }
    // Move the already verified buffers, retaining a single copy per file.
    let files = observed
        .into_iter()
        .map(|(name, file)| (name, Arc::new(file.into_bytes())))
        .collect();
    Ok(Arc::new(
        crate::publication_fonts::FrozenFiles::new(files)
            .map_err(|_| error())?
            .with_lock_revision(lock_file.fingerprint().revision.clone()),
    ))
}

pub(super) fn pin<T>(
    data: &Path,
    directory: PathBuf,
    expected: &Value,
    check: &dyn Fn() -> ApiResult<()>,
    reserve: impl FnOnce() -> ApiResult<T>,
) -> ApiResult<(ResourceLease, T)> {
    #[cfg(test)]
    TEST_PINS.with(|value| value.set(value.get() + 1));
    let guard = resource_guard_checked(check)?;
    check()?;
    let reservation = reserve()?;
    let key = lease_key(data, spec("fonts")?);
    *leases()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(key.clone())
        .or_default() += 1;
    let mut lease = ResourceLease {
        directory,
        key,
        // Bundled resources are frozen owned bytes, independent of managed
        // profile writers. No directory, lock file or recovery is created.
        _process: None,
        frozen: None,
    };
    drop(guard);
    lease.frozen = Some(validate(&lease.directory, expected, check)?);
    Ok((lease, reservation))
}

pub(super) fn status(
    app: &Arc<App>,
    id: &str,
    check: &dyn Fn() -> ApiResult<()>,
) -> ApiResult<Option<Response>> {
    let Some(directory) = directory(&app.paths.assets_dir, id)? else {
        return Ok(None);
    };
    let expected = lock_for(&app.paths.assets_dir, spec("fonts")?)?;
    let (lease, ()) = pin(&app.paths.data_dir, directory, &expected, check, || Ok(()))?;
    check()?;
    drop(lease);
    Ok(Some(ok_json(
        json!({"ok":true,"id":"fonts","version":crate::publication_fonts::VERSION,"platform":"universal",
        "installed":false,"ready":true,"bundled":true,"read_only":true,"provider":"readmd-bundled-publication-fonts-v1",
        "busy":false,"present":true,"cleanup_pending":false}),
    )?))
}

#[cfg(test)]
#[path = "bundled_fonts_tests.rs"]
mod tests;
