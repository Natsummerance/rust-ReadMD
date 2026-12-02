//! Read-only Markdown/image ZIP preparation for a trusted native-copy owner.
//!
//! The caller binds `FrozenDocument` to its already frozen visible editor text
//! and opened source fingerprint. This module grants no roots, reads no review
//! state, accepts no review changes, and never writes a source or destination.
//! `freeze` holds verified source/image observations through a final recheck;
//! `artifact` subsequently uses only those owned bytes. If the owner uses
//! separate prepare/artifact requests it must retain the returned frozen bytes,
//! rather than call `freeze` again against live images.
use crate::{document_operations as operations, paths::AppPaths};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

pub(crate) const MAX_BUNDLE_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_IMAGES: usize = 64;
pub(crate) const MIME: &str = "application/zip";
const MAX_PATH_BYTES: usize = 1024;
const MANIFEST: &str = "readmd-bundle.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Invalid,
    NotAuthorized,
    SourceChanged,
    ResourceMissing,
    ResourceChanged,
    UnsupportedReference,
    UnsupportedImage,
    Encoding,
    Budget,
    Cancelled,
    PathConflict,
    Packaging,
}
impl Error {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Invalid => "document_bundle_invalid",
            Self::NotAuthorized => "document_bundle_not_authorized",
            Self::SourceChanged => "document_bundle_source_changed",
            Self::ResourceMissing => "document_bundle_resource_missing",
            Self::ResourceChanged => "document_bundle_resource_changed",
            Self::UnsupportedReference => "document_bundle_unsupported_reference",
            Self::UnsupportedImage => "document_bundle_unsupported_image",
            Self::Encoding => "document_bundle_encoding",
            Self::Budget => "document_bundle_budget",
            Self::Cancelled => "cancelled",
            Self::PathConflict => "document_bundle_path_conflict",
            Self::Packaging => "document_bundle_failed",
        }
    }
}
type Result<T> = std::result::Result<T, Error>;

/// These are trusted frozen inputs, not an HTTP request or a file-access grant.
/// `visible_text` includes its exact CR/LF characters. No newline normalization
/// is performed. `encoding` is the owner's frozen document encoding, not a
/// fallback inferred from today's disk contents. BOMs follow that encoding.
pub(crate) struct FrozenDocument<'a> {
    pub source_path: &'a Path,
    pub source_fingerprint: &'a operations::FileFingerprint,
    pub visible_text: &'a str,
    pub text_revision: &'a str,
    pub encoding: &'a str,
    pub line_ending: &'a str,
}

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub(crate) struct EntryReceipt {
    pub path: String,
    pub size: usize,
    pub sha256: String,
}

/// Immutable owned input. No source paths or live file handles escape `freeze`.
pub(crate) struct FrozenBundle {
    entries: Vec<crate::mdexport::ZipEntry>,
    document_path: String,
    encoding: String,
    line_ending: String,
    text_revision: String,
    manifest_sha256: String,
    receipts: Vec<EntryReceipt>,
    expected_zip_size: usize,
}

/// Ready for the existing single-file native Save As bridge after the owner
/// has checked/bound its snapshot identity. `sha256` covers these exact bytes.
/// No field asserts that a user-selected destination has already been saved.
pub(crate) struct Artifact {
    pub bytes: Vec<u8>,
    pub size: usize,
    pub sha256: String,
    pub document_path: String,
    pub encoding: String,
    pub line_ending: String,
    pub text_revision: String,
    pub manifest_sha256: String,
    pub entries: Vec<EntryReceipt>,
    pub image_count: usize,
}
impl FrozenBundle {
    pub(crate) fn artifact(&self) -> Result<Artifact> {
        check()?;
        // Stored entries give an exact upper bound before the existing writer
        // allocates. Images remain byte-identical; no codec is invoked here.
        let bytes =
            crate::mdexport::write_zip_at(&self.entries, 0, 33).map_err(|_| Error::Packaging)?;
        check()?;
        if bytes.len() != self.expected_zip_size || bytes.len() > MAX_BUNDLE_BYTES {
            return Err(Error::Budget);
        }
        let size = bytes.len();
        let sha256 = digest(&bytes);
        Ok(Artifact {
            bytes,
            size,
            sha256,
            document_path: self.document_path.clone(),
            encoding: self.encoding.clone(),
            line_ending: self.line_ending.clone(),
            text_revision: self.text_revision.clone(),
            manifest_sha256: self.manifest_sha256.clone(),
            entries: self.receipts.clone(),
            image_count: self.receipts.len().saturating_sub(1),
        })
    }
}
fn check() -> Result<()> {
    if crate::speech::cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn body(input: &FrozenDocument<'_>) -> Result<(Vec<u8>, String)> {
    check()?;
    if input.visible_text.len() > MAX_BUNDLE_BYTES {
        return Err(Error::Budget);
    }
    if input.visible_text.contains('\0')
        || crate::document_transaction::revision(input.visible_text) != input.text_revision
        || crate::document_copy::line_ending(input.visible_text) != input.line_ending
    {
        return Err(Error::Invalid);
    }
    let encoding = crate::text_encoding::canonical_name(input.encoding).ok_or(Error::Encoding)?;
    let bytes =
        crate::text_encoding::encode(input.visible_text, encoding).map_err(|_| Error::Encoding)?;
    check()?;
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(Error::Budget);
    }
    if !crate::document_copy::round_trips(&bytes, input.visible_text, encoding) {
        return Err(Error::Encoding);
    }
    Ok((bytes, encoding.to_owned()))
}

fn allowed(paths: &AppPaths, path: &Path) -> Result<()> {
    check()?;
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(Error::NotAuthorized);
    }
    let canonical = dunce::canonicalize(path).map_err(|_| Error::ResourceMissing)?;
    if canonical != path {
        return Err(Error::NotAuthorized);
    }
    paths
        .check_doc_allowed(&canonical)
        .map_err(|_| Error::NotAuthorized)
}
fn scope(paths: &AppPaths, source: &Path) -> Result<PathBuf> {
    allowed(paths, source)?;
    paths
        .doc_roots()
        .into_iter()
        .filter_map(|root| dunce::canonicalize(root).ok())
        .filter(|root| source.starts_with(root) && source != root)
        .max_by_key(|root| root.components().count())
        .ok_or(Error::NotAuthorized)
}
fn segment(part: &str) -> Result<()> {
    if part.is_empty()
        || matches!(part, "." | "..")
        || part.encode_utf16().count() > 180
        || part
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':'))
    {
        return Err(Error::UnsupportedReference);
    }
    Ok(())
}
struct ResolvedReference {
    path: PathBuf,
    // Preserve the lowest intermediate ancestor even when the final target
    // returns to the document directory, e.g. ../docs/a.png. This is a ZIP
    // layout requirement, never a grant to read the ancestor's other files.
    lowest_ancestor: PathBuf,
}
fn relative(reference: &str, base: &Path, root: &Path) -> Result<ResolvedReference> {
    let encoded = reference.split(['?', '#']).next().unwrap_or("");
    if encoded.is_empty() || encoded.starts_with('/') || encoded.contains(['\\', ':']) {
        return Err(Error::UnsupportedReference);
    }
    let bytes = encoded.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            if at + 2 >= bytes.len()
                || !bytes[at + 1].is_ascii_hexdigit()
                || !bytes[at + 2].is_ascii_hexdigit()
            {
                return Err(Error::UnsupportedReference);
            }
            at += 3;
        } else {
            at += 1;
        }
    }
    let decoded = percent_encoding::percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| Error::UnsupportedReference)?;
    if decoded.starts_with('/') {
        return Err(Error::UnsupportedReference);
    }
    let parts = decoded.split('/').collect::<Vec<_>>();
    if parts.len() > 16 {
        return Err(Error::Budget);
    }
    let mut target = base.to_path_buf();
    let mut lowest_ancestor = base.to_path_buf();
    for part in parts {
        match part {
            "." => (),
            ".." => {
                if target == root || !target.pop() || !target.starts_with(root) {
                    return Err(Error::NotAuthorized);
                }
                if lowest_ancestor.starts_with(&target) {
                    lowest_ancestor = target.clone();
                }
            }
            part => {
                segment(part)?;
                target.push(part);
            }
        }
    }
    if target == root || !target.starts_with(root) {
        return Err(Error::NotAuthorized);
    }
    Ok(ResolvedReference {
        path: target,
        lowest_ancestor,
    })
}

fn widen_layout(root: &mut PathBuf, required: &Path, authorized_root: &Path) -> Result<()> {
    while !required.starts_with(&*root) {
        if !root.pop() || !root.starts_with(authorized_root) {
            return Err(Error::NotAuthorized);
        }
    }
    Ok(())
}

/// Do not interpret or transcode raster data: this is an opaque-byte package,
/// not a renderer. Signature/extension agreement excludes arbitrary attached
/// documents; SVG uses the existing no-external-resource validation policy.
fn image(name: &str, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        return Err(Error::UnsupportedImage);
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .ok_or(Error::UnsupportedImage)?;
    if ext == "svg" {
        return crate::svg_render::validate(bytes).map_err(|_| Error::UnsupportedImage);
    }
    let expected = match ext.as_str() {
        "png" => image::ImageFormat::Png,
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "gif" => image::ImageFormat::Gif,
        "webp" => image::ImageFormat::WebP,
        _ => return Err(Error::UnsupportedImage),
    };
    if image::guess_format(bytes).ok() == Some(expected) {
        Ok(())
    } else {
        Err(Error::UnsupportedImage)
    }
}
fn inline(reference: &str) -> Result<()> {
    let (header, payload) = reference
        .split_once(',')
        .ok_or(Error::UnsupportedReference)?;
    let ext = match header.to_ascii_lowercase().as_str() {
        "data:image/png;base64" => "png",
        "data:image/jpeg;base64" => "jpg",
        "data:image/gif;base64" => "gif",
        "data:image/webp;base64" => "webp",
        "data:image/svg+xml;base64" => "svg",
        _ => return Err(Error::UnsupportedReference),
    };
    if payload.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(Error::Budget);
    }
    let bytes = STANDARD
        .decode(payload)
        .map_err(|_| Error::UnsupportedReference)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(Error::Budget);
    }
    image(&format!("inline.{ext}"), &bytes)
}

// Image discovery is shared with native import, including the production
// Marked matrix. Other resource-bearing HTML is refused explicitly rather
// than advertising a partial package. Ordinary hyperlinks are never fetched.
fn supported_html(text: &str) -> Result<()> {
    use pulldown_cmark::Event;
    for event in pulldown_cmark::Parser::new_ext(text, crate::md_ast::options()) {
        check()?;
        let (Event::Html(raw) | Event::InlineHtml(raw)) = event else {
            continue;
        };
        let mut reader = quick_xml::Reader::from_str(&raw);
        reader.config_mut().check_end_names = false;
        reader.config_mut().allow_unmatched_ends = true;
        loop {
            match reader
                .read_event()
                .map_err(|_| Error::UnsupportedReference)?
            {
                quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag) => {
                    let name = tag.name().as_ref().to_ascii_lowercase();
                    if name == "style" {
                        return Err(Error::UnsupportedReference);
                    }
                    for attr in tag.html_attributes() {
                        let attr = attr.map_err(|_| Error::UnsupportedReference)?;
                        let key = attr.key.as_ref().to_ascii_lowercase();
                        if attr.value.is_empty() {
                            continue;
                        }
                        if key == "style"
                            || matches!(key.as_str(), "srcset" | "poster" | "background")
                            || key == "src" && name != "img"
                            || matches!(key.as_str(), "href" | "xlink:href")
                                && name != "a"
                                && !attr.value.starts_with('#')
                            || key == "data" && name == "object"
                        {
                            return Err(Error::UnsupportedReference);
                        }
                    }
                }
                quick_xml::events::Event::Eof => break,
                _ => (),
            }
        }
    }
    Ok(())
}

struct Capture {
    path: PathBuf,
    observed: operations::ObservedFile,
}
pub(crate) fn freeze(
    paths: &AppPaths,
    gate: &operations::Guard,
    input: FrozenDocument<'_>,
) -> Result<FrozenBundle> {
    freeze_inner(paths, gate, input, &mut || {})
}
fn freeze_inner(
    paths: &AppPaths,
    gate: &operations::Guard,
    input: FrozenDocument<'_>,
    after_capture: &mut dyn FnMut(),
) -> Result<FrozenBundle> {
    check()?;
    gate.verify_profile(&paths.data_dir)
        .map_err(|_| Error::NotAuthorized)?;
    let (document, encoding) = body(&input)?;
    let root = scope(paths, input.source_path)?;
    let root_identity = operations::directory_identity(&root).map_err(|_| Error::NotAuthorized)?;
    let source = gate
        .verify_existing(
            input.source_path,
            input.source_fingerprint,
            operations::MAX_CAPTURE_BYTES,
        )
        .map_err(|_| Error::SourceChanged)?;
    let name = input
        .source_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(Error::Invalid)?;
    segment(name)?;
    if !name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["md", "markdown", "mdown", "mkd", "mdx", "txt"]
            .iter()
            .any(|kind| ext.eq_ignore_ascii_case(kind))
    }) {
        return Err(Error::Invalid);
    }
    let base = input.source_path.parent().ok_or(Error::Invalid)?;
    supported_html(input.visible_text)?;
    let references =
        crate::document_assets::import_image_references(input.visible_text).map_err(|_| {
            if crate::speech::cancelled() {
                Error::Cancelled
            } else {
                Error::UnsupportedReference
            }
        })?;
    let mut seen = BTreeSet::new();
    let mut captured = Vec::new();
    let mut total = document.len();
    let mut archive_root = base.to_path_buf();
    for reference in &references {
        check()?;
        let reference = reference.trim_matches(|ch: char| ch.is_ascii_whitespace());
        if reference.to_ascii_lowercase().starts_with("data:") {
            inline(reference)?;
            continue;
        }
        let resolved = relative(reference, base, &root)?;
        // Every reference constrains layout, including aliases of an image
        // already captured. Deduplication must not discard an upward step.
        widen_layout(&mut archive_root, &resolved.lowest_ancestor, &root)?;
        let path = resolved.path;
        if path == input.source_path {
            return Err(Error::UnsupportedImage);
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        if seen.len() > MAX_IMAGES {
            return Err(Error::Budget);
        }
        allowed(paths, &path)?;
        let observed = match operations::observe(&path, MAX_IMAGE_BYTES as u64)
            .map_err(|_| Error::ResourceChanged)?
        {
            operations::Observation::Regular(file) => file,
            operations::Observation::Missing => return Err(Error::ResourceMissing),
            operations::Observation::Unsupported(operations::UnsupportedReason::TooLarge) => {
                return Err(Error::Budget)
            }
            operations::Observation::Unsupported(_) => return Err(Error::NotAuthorized),
        };
        total = total
            .checked_add(observed.bytes().len())
            .filter(|size| *size <= MAX_BUNDLE_BYTES)
            .ok_or(Error::Budget)?;
        image(
            path.file_name()
                .and_then(|name| name.to_str())
                .ok_or(Error::UnsupportedImage)?,
            observed.bytes(),
        )?;
        captured.push(Capture { path, observed });
    }
    after_capture();
    check()?;
    allowed(paths, input.source_path)?;
    gate.verify_existing(
        input.source_path,
        source.fingerprint(),
        operations::MAX_CAPTURE_BYTES,
    )
    .map_err(|_| Error::SourceChanged)?;
    for item in &captured {
        check()?;
        allowed(paths, &item.path)?;
        gate.verify_existing(
            &item.path,
            item.observed.fingerprint(),
            MAX_IMAGE_BYTES as u64,
        )
        .map_err(|_| Error::ResourceChanged)?;
    }
    if operations::directory_identity(&root).ok().as_ref() != Some(&root_identity) {
        return Err(Error::ResourceChanged);
    }
    // Deriving a common ZIP layout is not an authorization decision. Every
    // source above was independently checked against existing configured roots.
    for item in &captured {
        widen_layout(&mut archive_root, &item.path, &root)?;
    }
    let document_path = archive_path(input.source_path, &archive_root)?;
    let mut entries = BTreeMap::new();
    entries.insert(document_path.clone(), document);
    for item in &captured {
        let name = archive_path(&item.path, &archive_root)?;
        if entries
            .insert(name, item.observed.bytes().to_vec())
            .is_some()
        {
            return Err(Error::PathConflict);
        }
    }
    // Independently resolve every original URL in the final ZIP coordinates.
    // A correct file set alone is insufficient if a preserved URL escapes the
    // archive or resolves to a different entry. No source text is rewritten.
    let zip_root = Path::new(std::path::MAIN_SEPARATOR_STR);
    let zip_document = zip_root.join(&document_path);
    let zip_base = zip_document.parent().ok_or(Error::PathConflict)?;
    for reference in &references {
        check()?;
        let reference = reference.trim_matches(|ch: char| ch.is_ascii_whitespace());
        if reference.to_ascii_lowercase().starts_with("data:") {
            continue;
        }
        let actual = relative(reference, base, &root)?;
        let expected = archive_path(&actual.path, &archive_root)?;
        let in_zip = relative(reference, zip_base, zip_root)?;
        let resolved = archive_path(&in_zip.path, zip_root)?;
        if resolved != expected || !entries.contains_key(&resolved) {
            return Err(Error::PathConflict);
        }
    }
    let mut receipts = Vec::new();
    let mut folded = BTreeSet::new();
    let mut names = Vec::new();
    for (path, bytes) in &entries {
        if !folded.insert(path.to_ascii_lowercase()) {
            return Err(Error::PathConflict);
        }
        names.push(path.clone());
        receipts.push(EntryReceipt {
            path: path.clone(),
            size: bytes.len(),
            sha256: digest(bytes),
        });
    }
    names.push(MANIFEST.into());
    for (at, left) in names.iter().enumerate() {
        for right in &names[at + 1..] {
            let left = left.to_ascii_lowercase();
            let right = right.to_ascii_lowercase();
            if left == right
                || left.starts_with(&format!("{right}/"))
                || right.starts_with(&format!("{left}/"))
            {
                return Err(Error::PathConflict);
            }
        }
    }
    let manifest = serde_json::to_vec(&serde_json::json!({"schema":1,"format":"readmd-markdown-bundle-v1",
        "document":document_path,"encoding":encoding,"line_ending":input.line_ending,"text_revision":input.text_revision,"files":receipts})).map_err(|_| Error::Packaging)?;
    let manifest_sha256 = digest(&manifest);
    entries.insert(MANIFEST.into(), manifest);
    let expected_zip_size = entries.iter().try_fold(22usize, |size, (name, data)| {
        size.checked_add(76 + 2 * name.len())
            .and_then(|size| size.checked_add(data.len()))
            .filter(|size| *size <= MAX_BUNDLE_BYTES)
            .ok_or(Error::Budget)
    })?;
    check()?;
    Ok(FrozenBundle {
        entries: entries
            .into_iter()
            .map(|(path, data)| crate::mdexport::ZipEntry {
                path,
                data,
                compress: false,
            })
            .collect(),
        document_path,
        encoding,
        line_ending: input.line_ending.into(),
        text_revision: input.text_revision.into(),
        manifest_sha256,
        receipts,
        expected_zip_size,
    })
}
fn archive_path(path: &Path, root: &Path) -> Result<String> {
    let relative = path.strip_prefix(root).map_err(|_| Error::NotAuthorized)?;
    let mut parts = Vec::new();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err(Error::NotAuthorized);
        };
        let part = part.to_str().ok_or(Error::UnsupportedReference)?;
        segment(part)?;
        parts.push(part);
    }
    let name = parts.join("/");
    if name.is_empty() || name.len() > MAX_PATH_BYTES {
        return Err(Error::Budget);
    }
    Ok(name)
}

#[cfg(test)]
#[path = "mobile_document_bundle_tests.rs"]
mod tests;
