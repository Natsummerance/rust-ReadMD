//! Byte-only directory-import analysis. No filesystem, provider, network, path
//! grant or document mutation is available through this module.
use image::{AnimationDecoder, ImageDecoder, ImageFormat};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    io::{self, BufRead, Cursor, Read, Seek, SeekFrom},
};

pub(super) const MAX_SOURCE: usize = 32 * 1024 * 1024;
pub(super) const MAX_IMAGE: usize = 8 * 1024 * 1024;
pub(super) const MAX_NAME: usize = 4096;
const MAX_PIXELS: u64 = 16_000_000;
const MAX_DECODED: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    Encoding,
    Budget,
    References,
    Scope,
    InvalidImage,
    UnsupportedImage,
    Cancelled,
    AnalysisFailed,
}
impl Error {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Encoding => "directory_import_encoding",
            Self::Budget => "directory_import_budget",
            Self::References => "directory_import_references",
            Self::Scope => "directory_import_scope",
            Self::InvalidImage => "directory_import_invalid_image",
            Self::UnsupportedImage => "directory_import_unsupported_image",
            Self::Cancelled => "directory_import_cancelled",
            Self::AnalysisFailed => "directory_import_analysis_failed",
        }
    }
}
fn check() -> Result<(), Error> {
    if crate::speech::cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

pub(super) fn references(source: &[u8]) -> Result<Value, Error> {
    check()?;
    if source.len() > MAX_SOURCE {
        return Err(Error::Budget);
    }
    // Keep the desktop detector, but never let its BOM/lossy fallback invent
    // references. Java imports these original bytes, not the decoded string.
    let (text, encoding) = crate::text_encoding::detect_and_decode(source);
    check()?;
    if text.len() > MAX_SOURCE {
        return Err(Error::Budget);
    }
    if text.contains('\0')
        || crate::text_encoding::encode(&text, encoding).map_err(|_| Error::Encoding)? != source
    {
        return Err(Error::Encoding);
    }
    let raw = crate::document_assets::import_image_references(&text).map_err(|code| {
        if code == "cancelled" || crate::speech::cancelled() {
            Error::Cancelled
        } else if code.contains("budget") || code.contains("limit") {
            Error::Budget
        } else {
            Error::References
        }
    })?;
    let mut images = Vec::new();
    let mut seen = HashSet::new();
    let mut remote = 0usize;
    for reference in raw {
        check()?;
        let reference = reference.trim_matches(|ch: char| ch.is_ascii_whitespace());
        let lower = reference.to_ascii_lowercase();
        if lower.starts_with("data:") {
            continue;
        }
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || reference.starts_with("//")
        {
            remote = remote.checked_add(1).ok_or(Error::Budget)?;
            continue;
        }
        let encoded = reference.split(['?', '#']).next().unwrap_or("");
        if encoded.is_empty() || encoded.starts_with('/') || encoded.contains(['\\', ':']) {
            return Err(Error::Scope);
        }
        let bytes = encoded.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'%' {
                if at + 2 >= bytes.len()
                    || !bytes[at + 1].is_ascii_hexdigit()
                    || !bytes[at + 2].is_ascii_hexdigit()
                {
                    return Err(Error::References);
                }
                at += 3;
            } else {
                at += 1;
            }
        }
        let decoded = percent_encoding::percent_decode_str(encoded)
            .decode_utf8()
            .map_err(|_| Error::Encoding)?;
        if decoded.starts_with('/')
            || decoded.contains(['\\', ':'])
            || decoded.chars().any(char::is_control)
        {
            return Err(Error::Scope);
        }
        let components = decoded.split('/').map(str::to_owned).collect::<Vec<_>>();
        if components.len() > 16 {
            return Err(Error::Budget);
        }
        if components
            .iter()
            .any(|part| part.is_empty() || part.encode_utf16().count() > 180)
        {
            return Err(Error::Scope);
        }
        if seen.insert(components.clone()) {
            images.push(components);
        }
        if images.len() > 64 {
            return Err(Error::Budget);
        }
    }
    check()?;
    let value = json!({"ok":true,"relative_images":images,"remote_images":remote});
    if value.to_string().len() > 256 * 1024 {
        return Err(Error::Budget);
    }
    Ok(value)
}

struct CancelReader<'a>(Cursor<&'a [u8]>);
impl Read for CancelReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if crate::speech::cancelled() {
            return Err(io::Error::other("directory_import_cancelled"));
        }
        let length = out.len().min(32 * 1024);
        self.0.read(&mut out[..length])
    }
}
impl BufRead for CancelReader<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if crate::speech::cancelled() {
            return Err(io::Error::other("directory_import_cancelled"));
        }
        let bytes = self.0.fill_buf()?;
        Ok(&bytes[..bytes.len().min(32 * 1024)])
    }
    fn consume(&mut self, amount: usize) {
        self.0.consume(amount);
    }
}
impl Seek for CancelReader<'_> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        if crate::speech::cancelled() {
            return Err(io::Error::other("directory_import_cancelled"));
        }
        self.0.seek(position)
    }
}
fn image_error(error: image::ImageError) -> Error {
    if crate::speech::cancelled() {
        Error::Cancelled
    } else if matches!(error, image::ImageError::Limits(_)) {
        Error::Budget
    } else {
        Error::InvalidImage
    }
}
fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(MAX_DECODED);
    limits
}
fn dimensions(decoder: &impl ImageDecoder) -> Result<(), Error> {
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(Error::InvalidImage);
    }
    if width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || decoder.total_bytes() > MAX_DECODED
    {
        return Err(Error::Budget);
    }
    Ok(())
}
fn still(mut decoder: impl ImageDecoder) -> Result<(), Error> {
    check()?;
    dimensions(&decoder)?;
    decoder.set_limits(limits()).map_err(image_error)?;
    let _decoded = image::DynamicImage::from_decoder(decoder).map_err(image_error)?;
    check()
}
fn frames(frames: image::Frames<'_>) -> Result<(), Error> {
    let mut count = 0usize;
    let mut pixels = 0u64;
    for frame in frames {
        check()?;
        let frame = frame.map_err(image_error)?;
        count += 1;
        pixels = pixels
            .checked_add(u64::from(frame.buffer().width()) * u64::from(frame.buffer().height()))
            .ok_or(Error::Budget)?;
        if count > 32 || pixels > MAX_PIXELS {
            return Err(Error::Budget);
        }
    }
    check()?;
    if count == 0 {
        Err(Error::InvalidImage)
    } else {
        Ok(())
    }
}
fn check_svg(source: &[u8]) -> Result<Value, Error> {
    // Reuse the established offline SVG policy without invoking its renderer,
    // font loader or worker. Its 4MiB / 50k-node / 128-depth limits remain.
    let validation = crate::svg_render::validate(source);
    check()?;
    validation.map_err(|code| {
        if code == "svg_budget" {
            Error::Budget
        } else {
            Error::InvalidImage
        }
    })?;
    let text = std::str::from_utf8(source).map_err(|_| Error::Encoding)?;
    let mut reader = quick_xml::Reader::from_str(text);
    loop {
        check()?;
        match reader.read_event().map_err(|_| Error::InvalidImage)? {
            quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag) => {
                let name = tag.local_name();
                if name.as_ref().eq_ignore_ascii_case("image")
                    || name.as_ref().eq_ignore_ascii_case("feImage")
                {
                    return Err(Error::UnsupportedImage);
                }
                for attribute in tag.attributes() {
                    check()?;
                    let attribute = attribute.map_err(|_| Error::InvalidImage)?;
                    if attribute
                        .key
                        .local_name()
                        .as_ref()
                        .eq_ignore_ascii_case("href")
                    {
                        let value = attribute
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| Error::InvalidImage)?;
                        if !value.starts_with('#') {
                            return Err(Error::UnsupportedImage);
                        }
                    }
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => (),
        }
    }
    check()?;
    Ok(json!({"ok":true}))
}
pub(super) fn check_image(name: &[u8], source: &[u8]) -> Result<Value, Error> {
    check()?;
    if source.len() > MAX_IMAGE || name.len() > MAX_NAME {
        return Err(Error::Budget);
    }
    if source.is_empty() {
        return Err(Error::InvalidImage);
    }
    let name = std::str::from_utf8(name).map_err(|_| Error::Encoding)?;
    if name.is_empty()
        || matches!(name, "." | "..")
        || name.encode_utf16().count() > 180
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err(Error::Scope);
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .ok_or(Error::UnsupportedImage)?;
    if extension == "svg" {
        return check_svg(source);
    }
    // image-webp can allocate from inner VP8 dimensions before comparing them
    // with the checked outer canvas. Do not invoke it in the importing App.
    // Re-enable only with an independently reviewed full bitstream preflight.
    if extension == "webp" {
        return Err(Error::UnsupportedImage);
    }
    let expected = match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        _ => return Err(Error::UnsupportedImage),
    };
    let actual = image::guess_format(source).map_err(|_| Error::InvalidImage)?;
    if actual != expected {
        return Err(Error::InvalidImage);
    }
    let reader = CancelReader(Cursor::new(source));
    match actual {
        ImageFormat::Png => {
            let decoder = image::codecs::png::PngDecoder::with_limits(reader, limits())
                .map_err(image_error)?;
            dimensions(&decoder)?;
            if decoder.is_apng().map_err(image_error)? {
                frames(decoder.apng().map_err(image_error)?.into_frames())?;
            } else {
                still(decoder)?;
            }
        }
        ImageFormat::Gif => {
            let mut decoder = image::codecs::gif::GifDecoder::new(reader).map_err(image_error)?;
            dimensions(&decoder)?;
            decoder.set_limits(limits()).map_err(image_error)?;
            frames(decoder.into_frames())?;
        }
        ImageFormat::Jpeg => {
            still(image::codecs::jpeg::JpegDecoder::new(reader).map_err(image_error)?)?
        }
        _ => return Err(Error::UnsupportedImage),
    }
    check()?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
#[path = "mobile_import_resources_tests.rs"]
mod tests;
