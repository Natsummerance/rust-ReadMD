//! Host roots are normalized by managed_parent/Stage. Only Apple's fixed,
//! root-owned system aliases may also appear in an otherwise no-follow path.
use super::*;
use crate::server::AnchoredDirectory;
use std::io;

fn lookup(parent: &Path) -> io::Result<PathBuf> {
    if !parent.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid_move_parent",
        ));
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    for (alias, expected) in [("/var", "/private/var"), ("/tmp", "/private/tmp")] {
        if let Ok(suffix) = parent.strip_prefix(alias) {
            use std::os::unix::fs::MetadataExt;
            let metadata = fs::symlink_metadata(alias)?;
            let target = fs::read_link(alias)?;
            let target = if target.is_absolute() {
                target
            } else {
                Path::new("/").join(target)
            };
            if !trusted_alias(
                metadata.file_type().is_symlink(),
                metadata.uid(),
                &target,
                Path::new(expected),
            ) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "untrusted_move_alias",
                ));
            }
            return Ok(Path::new(expected).join(suffix));
        }
    }
    Ok(parent.to_path_buf())
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn trusted_alias(is_link: bool, uid: u32, target: &Path, expected: &Path) -> bool {
    is_link && uid == 0 && target == expected
}
pub(super) fn move_checked(source: &Path, destination: &Path) -> ApiResult<()> {
    let source_parent = source.parent().ok_or_else(error)?;
    let destination_parent = destination.parent().ok_or_else(error)?;
    let from = AnchoredDirectory::open(&lookup(source_parent).map_err(|_| error())?)
        .map_err(|_| error())?;
    let to = AnchoredDirectory::open(&lookup(destination_parent).map_err(|_| error())?)
        .map_err(|_| error())?;
    from.move_noreplace(
        source.file_name().ok_or_else(error)?,
        &to,
        destination.file_name().ok_or_else(error)?,
    )
    .map_err(|cause| {
        if cause.kind() == io::ErrorKind::Unsupported {
            ApiError::new(422, "capability_install_failed")
                .noted("reason", "atomic_move_unsupported")
        } else {
            error()
        }
    })?;
    // An alias changing after validation cannot redirect the FD operation, but
    // the original spelling is no longer a success receipt. Retain both trees.
    if lookup(source_parent).map_err(|_| error())? != from.path()
        || lookup(destination_parent).map_err(|_| error())? != to.path()
    {
        return Err(error());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
