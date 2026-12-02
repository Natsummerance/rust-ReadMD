//! A single read-only native-copy request. The process-owned open authorization
//! binds the disk source; caller-owned visible text need not equal review state.
use super::{real_key, save_authorization, with_document_access, Request, Response};
use crate::{
    document_operations as operations, mobile_document_bundle as bundle, ApiError, ApiResult, App,
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use serde_json::json;
use std::{
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, TryLockError},
    time::Duration,
};

// No queued render work or persistent snapshots. Body/response buffers retain
// the ordinary HTTP lifetime; this guard bounds concurrent packaging work.
static PACKAGING: Mutex<()> = Mutex::new(());

fn error(code: &str) -> ApiError {
    let status = match code {
        "document_bundle_not_authorized" => 403,
        "document_bundle_source_changed"
        | "document_bundle_resource_changed"
        | "document_bundle_resource_missing"
        | "document_bundle_busy" => 409,
        "document_bundle_budget" => 413,
        "document_bundle_failed" => 500,
        _ => 422,
    };
    ApiError::new(status, code)
}
fn check() -> ApiResult<()> {
    if crate::speech::cancelled() {
        Err(error("cancelled"))
    } else {
        Ok(())
    }
}
fn try_lock(lock: &Mutex<()>) -> ApiResult<MutexGuard<'_, ()>> {
    match lock.try_lock() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => Err(error("document_bundle_busy")),
    }
}

struct Input<'a> {
    text: &'a str,
    revision: &'a str,
    encoding: &'a str,
    ending: &'a str,
    snapshot_id: &'a str,
    path: PathBuf,
}
fn input<'a>(app: &App, request: &'a Request) -> ApiResult<Input<'a>> {
    if request.body.len() > bundle::MAX_BUNDLE_BYTES {
        return Err(error("document_bundle_budget"));
    }
    if request.header("content-type") != Some("application/octet-stream")
        || !request.query.is_empty()
        || request.headers.keys().any(|key| {
            (key.starts_with("x-readmd-copy-") || key.starts_with("x-readmd-bundle-"))
                && !matches!(
                    key.as_str(),
                    "x-readmd-copy-encoding"
                        | "x-readmd-copy-revision"
                        | "x-readmd-copy-line-ending"
                        | "x-readmd-bundle-snapshot-id"
                        | "x-readmd-bundle-source-path-b64"
                )
        })
    {
        return Err(error("document_bundle_invalid"));
    }
    let header = |key: &str, limit: usize| {
        request
            .header(key)
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= limit
                    && value.bytes().all(|byte| byte.is_ascii_graphic())
            })
            .ok_or_else(|| error("document_bundle_invalid"))
    };
    let snapshot_id = header("x-readmd-bundle-snapshot-id", 36)?;
    if uuid::Uuid::parse_str(snapshot_id)
        .ok()
        .is_none_or(|id| id.hyphenated().to_string() != snapshot_id)
    {
        return Err(error("document_bundle_invalid"));
    }
    let encoded = header("x-readmd-bundle-source-path-b64", 4096usize.div_ceil(3) * 4)?;
    let path_bytes = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| error("document_bundle_invalid"))?;
    if path_bytes.len() > 4096 || URL_SAFE_NO_PAD.encode(&path_bytes) != encoded {
        return Err(error("document_bundle_invalid"));
    }
    let raw = std::str::from_utf8(&path_bytes).map_err(|_| error("document_bundle_invalid"))?;
    let requested = Path::new(raw);
    if !requested.is_absolute()
        || raw.chars().any(char::is_control)
        || requested
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(error("document_bundle_invalid"));
    }
    let path = source_name(app, requested)?;
    Ok(Input {
        text: std::str::from_utf8(&request.body).map_err(|_| error("document_bundle_invalid"))?,
        revision: header("x-readmd-copy-revision", 64)?,
        encoding: header("x-readmd-copy-encoding", 64)?,
        ending: header("x-readmd-copy-line-ending", 64)?,
        snapshot_id,
        path,
    })
}

fn source_name(app: &App, requested: &Path) -> ApiResult<PathBuf> {
    let parent = requested
        .parent()
        .ok_or_else(|| error("document_bundle_invalid"))?;
    let leaf = requested
        .file_name()
        .ok_or_else(|| error("document_bundle_invalid"))?;
    // System aliases above the workspace are legitimate, but resolving the
    // document leaf would change a symlink's resource base to its target's.
    // Retain that leaf so the core's anchored no-follow observation rejects it.
    let path = crate::paths::canonicalize_or_clean(parent).join(leaf);
    let root = app
        .paths
        .doc_roots()
        .into_iter()
        .filter_map(|root| dunce::canonicalize(root).ok())
        .filter(|root| path.starts_with(root) && path != *root)
        .max_by_key(|root| root.components().count());
    if let Some(root) = root {
        // Only a prefix for the whole independently authorized root may alias.
        // An alias inside it must not silently change ../image.png's meaning.
        let mut root_alias = None;
        for ancestor in parent.ancestors() {
            check()?;
            if dunce::canonicalize(ancestor).ok().as_ref() == Some(&root) {
                root_alias = Some(ancestor);
                break;
            }
        }
        let suffix = requested
            .strip_prefix(root_alias.ok_or_else(|| error("document_bundle_not_authorized"))?)
            .map_err(|_| error("document_bundle_not_authorized"))?;
        if root.join(suffix) != path {
            return Err(error("document_bundle_not_authorized"));
        }
    }
    Ok(path)
}

fn freeze_authorized(app: &Arc<App>, input: &Input<'_>) -> ApiResult<bundle::FrozenBundle> {
    check()?;
    let key = real_key(&input.path);
    let authorization =
        save_authorization(&key).ok_or_else(|| error("document_bundle_not_authorized"))?;
    let fingerprint = authorization
        .raw_fingerprint
        .as_ref()
        .filter(|fingerprint| fingerprint.identity == authorization.identity)
        .ok_or_else(|| error("document_bundle_source_changed"))?;
    // iOS coordination precedes the existing SAVE_LOCK -> profile gate order.
    // No scope is started here and no source directory is granted by the file.
    with_document_access(app, &input.path, false, || {
        let _save = try_lock(&crate::document_history::SAVE_LOCK)?;
        let gate = operations::acquire_existing(&app.paths.data_dir, Duration::from_secs(3))
            .map_err(|failure| {
                if failure.kind == operations::ErrorKind::Busy {
                    error("document_bundle_busy")
                } else {
                    error("document_bundle_not_authorized")
                }
            })?;
        if save_authorization(&key).as_ref() != Some(&authorization) {
            return Err(error("document_bundle_source_changed"));
        }
        check()?;
        bundle::freeze(
            &app.paths,
            &gate,
            bundle::FrozenDocument {
                source_path: &input.path,
                source_fingerprint: fingerprint,
                visible_text: input.text,
                text_revision: input.revision,
                encoding: input.encoding,
                line_ending: input.ending,
            },
        )
        .map_err(|failure| error(failure.code()))
    })
}

fn artifact_response(frozen: &bundle::FrozenBundle, snapshot_id: &str) -> ApiResult<Response> {
    check()?;
    let artifact = frozen.artifact().map_err(|failure| error(failure.code()))?;
    check()?;
    let value = json!({"ok":true,"snapshot_id":snapshot_id,"format":"markdown-bundle","mime":bundle::MIME,
        "mode":"artifact","transfer_encoding":"base64","bytes_base64":STANDARD.encode(&artifact.bytes),
        "size":artifact.size,"sha256":artifact.sha256,"text_revision":artifact.text_revision,"encoding":artifact.encoding,
        "line_ending":artifact.line_ending,"document_path":artifact.document_path,"manifest_sha256":artifact.manifest_sha256,
        "entries":artifact.entries,"image_count":artifact.image_count,"artifact_only":true,"exported_copy":true});
    check()?;
    let response = Response::json(&value).header("Cache-Control", "no-store");
    check()?;
    Ok(response)
}

pub(super) fn handle(app: &Arc<App>, request: &Request) -> ApiResult<Response> {
    if request.method != "POST" {
        return Err(ApiError::new(405, "method_not_allowed"));
    }
    if !super::app_token_authorized(app, request) {
        return Err(error("document_bundle_not_authorized"));
    }
    check()?;
    let input = input(app, request)?;
    let _packaging = try_lock(&PACKAGING)?;
    let frozen = freeze_authorized(app, &input)?;
    // The filesystem/profile guards have ended. ZIP/hash/base64 now consume
    // only owned bytes; there is no second freeze, review action, or file write.
    artifact_response(&frozen, input.snapshot_id)
}

#[cfg(test)]
#[path = "mobile_document_bundle_api_tests.rs"]
mod tests;
