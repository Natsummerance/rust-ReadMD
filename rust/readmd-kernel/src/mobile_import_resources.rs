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

// image 0.25.10's WebP adapter does not enforce max_alloc. In the locked
// image-webp 0.2.4 (MIT OR Apache-2.0), VP8 partition sizes and VP8L entropy
// groups can allocate independently of the canvas. This is an admission check,
// not a pixel decoder: only a bounded lossless subset reaches that decoder.
// Lossy/ALPH, meta-Huffman and nonconstant transform images stay unsupported.
#[derive(Debug, PartialEq, Eq)]
struct WebpPlan {
    width: u32,
    height: u32,
    animated: bool,
    frames: u32,
    transform_bytes: u64,
}

fn webp_u24(bytes: &[u8]) -> u32 {
    u32::from(bytes[0]) | (u32::from(bytes[1]) << 8) | (u32::from(bytes[2]) << 16)
}

fn webp_chunk<'a>(remaining: &mut &'a [u8]) -> Result<([u8; 4], &'a [u8]), Error> {
    check()?;
    let header = remaining.get(..8).ok_or(Error::InvalidImage)?;
    let kind = header[..4].try_into().map_err(|_| Error::InvalidImage)?;
    let length = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let length = usize::try_from(length).map_err(|_| Error::Budget)?;
    let end = 8usize.checked_add(length).ok_or(Error::Budget)?;
    let padded_end = end.checked_add(length & 1).ok_or(Error::Budget)?;
    let payload = remaining.get(8..end).ok_or(Error::InvalidImage)?;
    if length & 1 != 0 && remaining.get(end) != Some(&0) {
        return Err(Error::InvalidImage);
    }
    *remaining = remaining.get(padded_end..).ok_or(Error::InvalidImage)?;
    Ok((kind, payload))
}

// VP8L reads least significant bits first. Only the fixed header/transform
// prefix is inspected here; the existing decoder still checks every pixel.
struct WebpBits<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl WebpBits<'_> {
    fn take(&mut self, count: usize) -> Result<u32, Error> {
        check()?;
        let end = self.at.checked_add(count).ok_or(Error::Budget)?;
        if end > self.bytes.len().checked_mul(8).ok_or(Error::Budget)? {
            return Err(Error::InvalidImage);
        }
        let mut value = 0;
        for bit in 0..count {
            value |=
                u32::from((self.bytes[(self.at + bit) / 8] >> ((self.at + bit) % 8)) & 1) << bit;
        }
        self.at = end;
        Ok(value)
    }

    fn color_cache(&mut self) -> Result<(), Error> {
        if self.take(1)? != 0 && !(1..=11).contains(&self.take(4)?) {
            return Err(Error::InvalidImage);
        }
        Ok(())
    }

    fn constant_transform(&mut self) -> Result<(), Error> {
        self.color_cache()?;
        // Transform images have no recursive transforms or meta-Huffman flag.
        // Five single-symbol trees with literal channels encode a constant
        // image without any pixel bits. No decompressor is duplicated here.
        for alphabet in [280, 256, 256, 256, 40] {
            if self.take(1)? == 0 || self.take(1)? != 0 {
                return Err(Error::UnsupportedImage);
            }
            let bits = if self.take(1)? == 0 { 1 } else { 8 };
            if self.take(bits)? >= alphabet {
                return Err(Error::InvalidImage);
            }
        }
        Ok(())
    }
}

fn webp_pixels(width: u32, height: u32) -> Result<u64, Error> {
    let pixels = u64::from(width) * u64::from(height);
    if width == 0 || height == 0 {
        return Err(Error::InvalidImage);
    }
    if width > 8192 || height > 8192 || pixels > MAX_PIXELS {
        return Err(Error::Budget);
    }
    Ok(pixels)
}

fn webp_lossless(payload: &[u8], expected: Option<(u32, u32)>) -> Result<WebpPlan, Error> {
    let header = payload.get(..5).ok_or(Error::InvalidImage)?;
    if header[0] != 0x2f {
        return Err(Error::InvalidImage);
    }
    let header = u32::from_le_bytes(header[1..5].try_into().unwrap());
    if header >> 29 != 0 {
        return Err(Error::InvalidImage);
    }
    let width = (header & 0x3fff) + 1;
    let height = ((header >> 14) & 0x3fff) + 1;
    if expected.is_some_and(|dimensions| dimensions != (width, height)) {
        return Err(Error::InvalidImage);
    }
    webp_pixels(width, height)?;
    let mut bits = WebpBits {
        bytes: &payload[5..],
        at: 0,
    };
    let mut seen = 0u32;
    let mut transformed_width = width;
    let mut transform_bytes = 0u64;
    while bits.take(1)? != 0 {
        let kind = bits.take(2)?;
        if seen & (1 << kind) != 0 {
            return Err(Error::InvalidImage);
        }
        seen |= 1 << kind;
        match kind {
            0 | 1 => {
                let block = 1 << (bits.take(3)? + 2);
                transform_bytes += u64::from(transformed_width.div_ceil(block))
                    * u64::from(height.div_ceil(block))
                    * 4;
                bits.constant_transform()?;
            }
            2 => (), // subtract-green operates in place
            3 => {
                let colors = bits.take(8)? + 1;
                transform_bytes += u64::from(colors) * 4;
                bits.constant_transform()?;
                let packed = if colors <= 2 {
                    8
                } else if colors <= 4 {
                    4
                } else if colors <= 16 {
                    2
                } else {
                    1
                };
                transformed_width = transformed_width.div_ceil(packed);
            }
            _ => unreachable!(),
        }
    }
    bits.color_cache()?;
    // Otherwise a 16-bit index in a tiny entropy image can request 65536
    // Huffman groups before pixel decoding, bypassing the canvas budget.
    if bits.take(1)? != 0 {
        return Err(Error::UnsupportedImage);
    }
    Ok(WebpPlan {
        width,
        height,
        animated: false,
        frames: 1,
        transform_bytes,
    })
}

impl WebpPlan {
    fn budget(&self, source_length: usize) -> Result<(), Error> {
        let pixels = webp_pixels(self.width, self.height)?;
        if self.frames == 0 || self.frames > 32 || pixels * u64::from(self.frames) > MAX_PIXELS {
            return Err(Error::Budget);
        }
        // At most output + animation canvas + frame RGBA (12 bytes/canvas
        // pixel). This also covers the opaque RGB-to-RGBA conversion peak.
        // Transform buffers are counted above. One entropy group (largest
        // alphabet 2328), code-length tables, <=8KiB cache, palette expansion
        // and row scratch fit well below the extra 1MiB in the locked decoder.
        // Count the borrowed compressed source too; no process-wide memory
        // guarantee is implied by this per-image admission budget.
        let peak = pixels * 12 + self.transform_bytes + source_length as u64 + 1024 * 1024;
        if peak > MAX_DECODED {
            return Err(Error::Budget);
        }
        Ok(())
    }
}

fn webp_plan(source: &[u8]) -> Result<WebpPlan, Error> {
    check()?;
    let header = source.get(..12).ok_or(Error::InvalidImage)?;
    if &header[..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return Err(Error::InvalidImage);
    }
    let size = u32::from_le_bytes(header[4..8].try_into().unwrap());
    if u64::from(size) + 8 != source.len() as u64 {
        return Err(Error::InvalidImage);
    }
    let mut remaining = &source[12..];
    let (kind, first) = webp_chunk(&mut remaining)?;
    if kind == *b"VP8L" {
        if !remaining.is_empty() {
            return Err(Error::InvalidImage);
        }
        let plan = webp_lossless(first, None)?;
        plan.budget(source.len())?;
        return Ok(plan);
    }
    if kind == *b"VP8 " || kind == *b"ALPH" {
        return Err(Error::UnsupportedImage);
    }
    if kind != *b"VP8X" {
        return Err(Error::UnsupportedImage);
    }
    if first.len() != 10 || first[0] & 0xc1 != 0 || first[1..4] != [0, 0, 0] {
        return Err(Error::InvalidImage);
    }
    let flags = first[0];
    let mut plan = WebpPlan {
        width: webp_u24(&first[4..7]) + 1,
        height: webp_u24(&first[7..10]) + 1,
        animated: flags & 2 != 0,
        frames: 0,
        transform_bytes: 0,
    };
    webp_pixels(plan.width, plan.height)?;
    let mut anim = false;
    let mut metadata = 0u8;
    let mut after_image = false;
    let mut count = 1;
    while !remaining.is_empty() {
        count += 1;
        if count > 128 {
            return Err(Error::Budget);
        }
        let (kind, payload) = webp_chunk(&mut remaining)?;
        let frame = match &kind {
            b"ICCP" => {
                if metadata & 0x20 != 0 || anim || plan.frames != 0 || after_image {
                    return Err(Error::InvalidImage);
                }
                metadata |= 0x20;
                continue;
            }
            b"EXIF" | b"XMP " => {
                let flag = if kind == *b"EXIF" { 8 } else { 4 };
                if metadata & flag != 0 || plan.frames == 0 {
                    return Err(Error::InvalidImage);
                }
                metadata |= flag;
                after_image = true;
                continue;
            }
            b"ANIM" => {
                if !plan.animated || anim || plan.frames != 0 || payload.len() != 6 {
                    return Err(Error::InvalidImage);
                }
                anim = true;
                continue;
            }
            b"ANMF" => {
                if !plan.animated || !anim || after_image || payload.len() < 24 {
                    return Err(Error::InvalidImage);
                }
                let x = u64::from(webp_u24(&payload[..3])) * 2;
                let y = u64::from(webp_u24(&payload[3..6])) * 2;
                let width = webp_u24(&payload[6..9]) + 1;
                let height = webp_u24(&payload[9..12]) + 1;
                if x + u64::from(width) > u64::from(plan.width)
                    || y + u64::from(height) > u64::from(plan.height)
                    || payload[15] & !3 != 0
                {
                    return Err(Error::InvalidImage);
                }
                let mut chunks = &payload[16..];
                let (kind, image) = webp_chunk(&mut chunks)?;
                if kind != *b"VP8L" {
                    return Err(Error::UnsupportedImage);
                }
                if !chunks.is_empty() {
                    return Err(Error::InvalidImage);
                }
                webp_lossless(image, Some((width, height)))?
            }
            b"VP8L" => {
                if plan.animated || plan.frames != 0 || after_image {
                    return Err(Error::InvalidImage);
                }
                webp_lossless(payload, Some((plan.width, plan.height)))?
            }
            b"VP8 " | b"ALPH" => return Err(Error::UnsupportedImage),
            _ => return Err(Error::UnsupportedImage),
        };
        plan.frames += 1;
        plan.transform_bytes = plan.transform_bytes.max(frame.transform_bytes);
        plan.budget(source.len())?;
    }
    if plan.frames == 0 || metadata != flags & 0x2c {
        return Err(Error::InvalidImage);
    }
    plan.budget(source.len())?;
    Ok(plan)
}

fn check_webp(source: &[u8]) -> Result<(), Error> {
    // Complete preflight of EVERY frame precedes even decoder construction.
    let plan = webp_plan(source)?;
    check()?;
    let decoder = image::codecs::webp::WebPDecoder::new(CancelReader(Cursor::new(source)))
        .map_err(image_error)?;
    if decoder.dimensions() != (plan.width, plan.height) || decoder.has_animation() != plan.animated
    {
        return Err(Error::InvalidImage);
    }
    if plan.animated {
        frames(decoder.into_frames())
    } else {
        still(decoder)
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
    if extension == "webp" {
        check_webp(source)?;
        check()?;
        return Ok(json!({"ok":true}));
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
