//! One encoding decision for an in-place provider save.
//!
//! This module has no iOS or provider I/O. The durable review operation owns
//! these exact bytes before a platform writer receives its publication permit.
use crate::text_encoding::{self, EncodeError};
use sha2::{Digest, Sha256};

pub(crate) const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PlanError {
    Budget,
    EncodingChanged,
    SourceNotRoundTrippable,
    MixedLineEndings,
    MathMigrationRequired,
    Migration(&'static str),
    Encode(EncodeError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineEnding { None, Lf, CrLf, Cr, Mixed }

fn line_ending(text: &str) -> LineEnding {
    let mut crlf = false;
    let mut cr = false;
    let mut lf = false;
    let mut bytes = text.bytes().peekable();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\r' if bytes.peek() == Some(&b'\n') => { bytes.next(); crlf = true; }
            b'\r' => cr = true,
            b'\n' => lf = true,
            _ => (),
        }
    }
    match (crlf, cr, lf) {
        (false, false, false) => LineEnding::None,
        (false, false, true) => LineEnding::Lf,
        (true, false, false) => LineEnding::CrLf,
        (false, true, false) => LineEnding::Cr,
        _ => LineEnding::Mixed,
    }
}

fn lf(text: &str) -> String { text.replace("\r\n", "\n").replace('\r', "\n") }
fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

/// Fields are frozen after construction. In particular, a writer must not
/// repeat migration or encoding after the journal has accepted this plan.
#[derive(Debug)]
pub(crate) struct PreparedWrite {
    source_bytes: Vec<u8>,
    encoded_bytes: Vec<u8>,
    source_revision: String,
    target_revision: String,
    saved_source: String,
    normalized_source: String,
    encoding: &'static str,
    line_ending: &'static str,
}

impl PreparedWrite {
    pub(crate) fn new(source_bytes: &[u8], saved_source: &str, requested_encoding: &str, markdown: bool) -> Result<Self, PlanError> {
        if source_bytes.len() > MAX_BYTES || saved_source.len() > MAX_BYTES { return Err(PlanError::Budget); }
        let (source, encoding) = text_encoding::detect_and_decode(source_bytes);
        // Detection can decode malformed BOM streams with replacement, and
        // legacy encodings have byte aliases. Neither may be rewritten silently.
        let round_trip = text_encoding::encode(&source, encoding).map_err(PlanError::Encode)?;
        if round_trip != source_bytes { return Err(PlanError::SourceNotRoundTrippable); }
        if text_encoding::canonical_name(requested_encoding) != Some(encoding) { return Err(PlanError::EncodingChanged); }
        let source_ending = line_ending(&source);
        let saved_source = if saved_source == source { source } else {
            if source_ending == LineEnding::Mixed || line_ending(saved_source) == LineEnding::Mixed {
                return Err(PlanError::MixedLineEndings);
            }
            let normalized = lf(saved_source);
            match source_ending {
                LineEnding::CrLf => normalized.replace('\n', "\r\n"),
                LineEnding::Cr => normalized.replace('\n', "\r"),
                _ => normalized,
            }
        };
        if markdown && saved_source.contains("<!--readmd:math:") {
            let migration = crate::math_migration::plan(&saved_source).map_err(PlanError::Migration)?;
            if migration.content != saved_source || !migration.recoveries.is_empty() { return Err(PlanError::MathMigrationRequired); }
        }
        let encoded_bytes = text_encoding::encode(&saved_source, encoding).map_err(PlanError::Encode)?;
        if encoded_bytes.len() > MAX_BYTES { return Err(PlanError::Budget); }
        let actual_ending = line_ending(&saved_source);
        // An unchanged mixed-ending document is byte-preserving, but the
        // review checkpoint has no mixed-ending representation in this slice.
        if actual_ending == LineEnding::Mixed { return Err(PlanError::MixedLineEndings); }
        Ok(Self {
            source_revision: digest(source_bytes),
            target_revision: digest(&encoded_bytes),
            normalized_source: lf(&saved_source),
            source_bytes: source_bytes.to_vec(),
            encoded_bytes,
            saved_source,
            encoding,
            line_ending: match actual_ending { LineEnding::CrLf => "crlf", LineEnding::Cr => "cr", _ => "lf" },
        })
    }
    pub(crate) fn source_bytes(&self) -> &[u8] { &self.source_bytes }
    pub(crate) fn encoded_bytes(&self) -> &[u8] { &self.encoded_bytes }
    pub(crate) fn source_revision(&self) -> &str { &self.source_revision }
    pub(crate) fn target_revision(&self) -> &str { &self.target_revision }
    pub(crate) fn saved_source(&self) -> &str { &self.saved_source }
    pub(crate) fn normalized_source(&self) -> &str { &self.normalized_source }
    pub(crate) fn encoding(&self) -> &str { self.encoding }
    pub(crate) fn line_ending(&self) -> &str { self.line_ending }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_and_uniform_eol_are_preserved_in_the_only_encoded_plan() {
        for encoding in ["utf-8", "utf-8-sig", "utf-16-le", "utf-16-be"] {
            for eol in ["\n", "\r\n", "\r"] {
                let original = format!("甲{eol}乙{eol}");
                let original_bytes = text_encoding::encode(&original, encoding).unwrap();
                let plan = PreparedWrite::new(&original_bytes, "甲\n改😀\n", encoding, false).unwrap();
                assert_eq!(plan.encoded_bytes(), text_encoding::encode(&format!("甲{eol}改😀{eol}"), encoding).unwrap());
                assert_eq!(plan.normalized_source(), "甲\n改😀\n");
                assert_eq!(plan.source_bytes(), original_bytes);
                assert_eq!(plan.target_revision(), digest(plan.encoded_bytes()));
                assert_eq!(plan.source_revision(), digest(&original_bytes));
            }
        }
    }

    #[test]
    fn unchanged_bom_bytes_are_exact() {
        for encoding in ["utf-8-sig", "utf-16-le", "utf-16-be", "gb18030"] {
            let bytes = text_encoding::encode("你好\r\n", encoding).unwrap();
            let plan = PreparedWrite::new(&bytes, "你好\r\n", encoding, false).unwrap();
            assert_eq!(plan.encoded_bytes(), bytes);
        }
    }

    #[test]
    fn malformed_bom_streams_cannot_be_lossily_rewritten() {
        for bytes in [&b"\xEF\xBB\xBF\xFF"[..], &b"\xFF\xFEa"[..], &b"\xFE\xFF\xD8\x00"[..]] {
            let (_, encoding) = text_encoding::detect_and_decode(bytes);
            assert_eq!(PreparedWrite::new(bytes, "new", encoding, false).unwrap_err(), PlanError::SourceNotRoundTrippable);
        }
    }

    #[test]
    fn mixed_line_endings_and_encoding_changes_are_refused() {
        assert_eq!(PreparedWrite::new(b"a\r\nb\nc\r", "edited\n", "utf-8", false).unwrap_err(), PlanError::MixedLineEndings);
        assert_eq!(PreparedWrite::new(b"a\r\nb\nc\r", "a\r\nb\nc\r", "utf-8", false).unwrap_err(), PlanError::MixedLineEndings);
        assert_eq!(PreparedWrite::new(b"abc\n", "edited\n", "utf-8-sig", false).unwrap_err(), PlanError::EncodingChanged);
    }

    #[test]
    fn legacy_encoding_never_falls_back_to_utf8() {
        let plan = PreparedWrite::new(b"\xff\n", "ÿ\n", "cp1252", false).unwrap();
        assert_eq!(plan.encoded_bytes(), b"\xff\n");
        assert!(matches!(PreparedWrite::new(b"\xff\n", "😀\n", "cp1252", false), Err(PlanError::Encode(EncodeError::Unrepresentable { .. }))));
    }

    #[test]
    fn utf16_target_byte_budget_is_checked_after_encoding() {
        let source = text_encoding::encode("x", "utf-16-le").unwrap();
        let text = "x".repeat(MAX_BYTES / 2);
        assert_eq!(PreparedWrite::new(&source, &text, "utf-16-le", false).unwrap_err(), PlanError::Budget);
    }
}
