//! Optional on-device PaddleOCR-VL-1.8 bridge. The application never discovers
//! programs in PATH or a document folder, or downloads/loads a model on startup.
use crate::ocr::{OcrError, OCR_IMAGE_EXTS, OCR_MAX_PAGES};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
mod managed;
mod table;
pub(crate) use managed::{
    check_directory, decode_response, probe_directory, supported, PACK, VERSION,
};
pub(crate) struct Recognition {
    pub(crate) mode: Mode,
    runtime: Option<crate::capability_packs::ResourceLease>,
}
impl Recognition {
    pub(crate) fn image(&self, bytes: &[u8]) -> Result<String, OcrError> {
        if let Some(lease) = &self.runtime {
            let raw = managed::infer(
                &lease.directory,
                &crate::ocr_portable::paths().data_dir,
                self.mode,
                bytes,
            )
            .map_err(OcrError::from_portable)?;
            return self.mode.markdown(&raw).map_err(OcrError::from_portable);
        }
        self.mode.image(bytes)
    }
}

pub(crate) const ENGINE: &str = "paddleocr-vl-1.8";
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mode {
    Text,
    Table,
    Formula,
}

fn program() -> Option<PathBuf> {
    let path = if let Some(value) = std::env::var_os("READMD_PADDLEOCR_WORKER") {
        PathBuf::from(value)
    } else {
        #[cfg(target_os = "macos")]
        {
            let exe = std::env::current_exe().ok()?;
            let mac = exe.parent()?;
            let contents = mac.parent()?;
            if mac.file_name()? != "MacOS"
                || contents.file_name()? != "Contents"
                || contents.parent()?.extension()? != "app"
            {
                return None;
            }
            contents.join("Resources/ReadMD-PaddleOCR/recognize")
        }
        #[cfg(not(target_os = "macos"))]
        {
            return None;
        }
    };
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.metadata().ok()?.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(path)
}

// Configuration is distinct from a successful recognition.
pub(crate) fn configured() -> bool {
    managed::present() || program().is_some()
}
fn invalid() -> String {
    "ocr_failed".to_owned()
}

impl Mode {
    pub(crate) fn parse(engine: Option<&str>, mode: Option<&str>) -> Result<Option<Self>, ()> {
        match (engine, mode) {
            (None | Some("auto"), None) => Ok(None),
            (Some(ENGINE), Some("text") | None) => Ok(Some(Self::Text)),
            (Some(ENGINE), Some("table")) => Ok(Some(Self::Table)),
            (Some(ENGINE), Some("formula")) => Ok(Some(Self::Formula)),
            _ => Err(()),
        }
    }

    pub(crate) fn recognize(self, path: &str) -> Result<String, OcrError> {
        let runtime = if managed::present() {
            Some(managed::acquire().map_err(OcrError::from_portable)?)
        } else {
            None
        };
        let job = Recognition {
            mode: self,
            runtime,
        };
        if job.runtime.is_none() && program().is_none() {
            return Err(OcrError::from_portable("ocr_no_engine".into()));
        }
        let ext = crate::ocr::splitext_lower(path);
        if ext == ".pdf" {
            return crate::ocr::pdf_with_mode(path, OCR_MAX_PAGES, Some(&job));
        }
        if !OCR_IMAGE_EXTS.contains(&ext.as_str()) {
            return Err(OcrError::from_portable("ocr_invalid_image".into()));
        }
        let bytes = crate::ocr::read_image(path)?;
        let result = job.image(&bytes)?;
        Ok(if result.is_empty() {
            String::new()
        } else {
            crate::ocr::with_source_image(path, &result)
        })
    }

    pub(crate) fn image(self, bytes: &[u8]) -> Result<String, OcrError> {
        let executable =
            program().ok_or_else(|| OcrError::from_portable("ocr_no_engine".into()))?;
        let mut command = crate::silent_command(executable);
        command.arg("--readmd-ocr-v1").arg(match self {
            Self::Text => "text",
            Self::Table => "table",
            Self::Formula => "formula",
        });
        let raw = crate::ocr_worker::run(
            command,
            bytes,
            Instant::now() + Duration::from_secs(180),
            "ocr-recognize",
        )
        .map_err(OcrError::from_portable)?;
        self.markdown(raw.trim()).map_err(OcrError::from_portable)
    }

    fn markdown(self, text: &str) -> Result<String, String> {
        if text.is_empty() {
            return Ok(String::new());
        }
        if text.contains('\0') {
            return Err(invalid());
        }
        if self == Self::Table
            || (self == Self::Text && (text.starts_with("<fcel>") || text.starts_with("<ecel>")))
        {
            return table::markdown(text);
        }
        if self == Self::Formula {
            let mut inner = text;
            for (start, end) in [(r"\[", r"\]"), (r"\(", r"\)"), ("$$", "$$"), ("$", "$")] {
                if let Some(rest) = text.strip_prefix(start) {
                    inner = rest.strip_suffix(end).ok_or_else(invalid)?.trim();
                    break;
                }
            }
            if inner.is_empty()
                || inner.contains("$$")
                || inner.contains(r"\]")
                || inner.contains(r"\[")
            {
                return Err(invalid());
            }
            return Ok(format!("$$\n{inner}\n$$"));
        }
        Ok(text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_modes_only() {
        assert_eq!(Mode::parse(None, None), Ok(None));
        assert_eq!(
            Mode::parse(Some(ENGINE), Some("table")),
            Ok(Some(Mode::Table))
        );
        assert!(Mode::parse(None, Some("table")).is_err());
        assert!(Mode::parse(Some("unknown"), None).is_err());
        assert!(Mode::parse(Some(ENGINE), Some("unknown")).is_err());
    }
    #[test]
    fn math_has_one_display_wrapper() {
        for text in [r"\[E=mc^{2}\]", "E=mc^{2}", "$$E=mc^{2}$$", "$E=mc^{2}$"] {
            assert_eq!(Mode::Formula.markdown(text).unwrap(), "$$\nE=mc^{2}\n$$");
        }
        assert!(Mode::Formula.markdown(r"\[incomplete").is_err());
        assert_eq!(Mode::Formula.markdown("").unwrap(), "");
    }
}
