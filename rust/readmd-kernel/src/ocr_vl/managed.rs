//! The model and executable are selected by the trusted application lock only.
//! Hold one shared, verified lease for the whole document, including all pages.
use super::{invalid, Mode};
use crate::{capability_packs, ocr_worker};
use std::{
    collections::BTreeSet,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) const PACK: &str = "paddleocr";
pub(crate) const VERSION: &str = "1.8.0-r1";
pub(crate) fn supported() -> bool {
    matches!(
        capability_packs::platform(),
        "macos-arm64" | "macos-x64" | "windows-x64" | "linux-x64"
    )
}
fn bin(root: &Path) -> PathBuf {
    root.join("bin").join(capability_packs::platform())
}

pub(crate) fn check_directory(root: &Path, lock: &serde_json::Value) -> Result<(), String> {
    capability_packs::receipt::installed_probe(root, lock)?;
    // Dynamic backends are enumerated by the runtime. Reject additions, links
    // and directories, even if the expected files themselves are untouched.
    let prefix = format!("bin/{}/", capability_packs::platform());
    let mut names: BTreeSet<_> = lock["files"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .filter_map(|entry| entry["path"].as_str()?.strip_prefix(&prefix))
        .collect();
    if names.is_empty() {
        return Err(invalid());
    }
    for item in fs::read_dir(bin(root)).map_err(|_| invalid())? {
        let item = item.map_err(|_| invalid())?;
        if !item.file_type().is_ok_and(|f| f.is_file())
            || !names.remove(item.file_name().to_str().ok_or_else(invalid)?)
        {
            return Err(invalid());
        }
    }
    if !names.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn present() -> bool {
    if !supported() {
        return false;
    }
    let paths = crate::ocr_portable::paths();
    let root = crate::capability_store::root(&paths.data_dir)
        .join(PACK)
        .join(VERSION);
    root.is_dir()
        && capability_packs::resource_lock(&paths.assets_dir, PACK)
            .is_ok_and(|lock| check_directory(&root, &lock).is_ok())
}

pub(super) fn acquire() -> Result<capability_packs::ResourceLease, String> {
    let paths = crate::ocr_portable::paths();
    let check = || {
        if crate::speech::cancelled() {
            Err(crate::ApiError::new(422, "cancelled"))
        } else {
            Ok(())
        }
    };
    let lease = capability_packs::lease_checked(&paths.data_dir, &paths.assets_dir, PACK, &check)
        .map_err(|e| e.code)?;
    let lock = capability_packs::resource_lock(&paths.assets_dir, PACK).map_err(|e| e.code)?;
    check_directory(&lease.directory, &lock)?;
    Ok(lease)
}

pub(crate) fn probe_directory(root: &Path, data: &Path) -> Result<(), String> {
    let result = infer(
        root,
        data,
        Mode::Text,
        include_bytes!("../../../../assets/engines/ocr-probe.png"),
    )?;
    if !result.contains("READMD") || !result.contains("12345") {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn infer(root: &Path, data: &Path, mode: Mode, bytes: &[u8]) -> Result<String, String> {
    let end = Instant::now() + Duration::from_secs(180);
    let Some(png) = prepare(bytes, end)? else {
        return Ok(String::new());
    };
    let exe = bin(root).join(if cfg!(windows) {
        "llama-mtmd-cli.exe"
    } else {
        "llama-mtmd-cli"
    });
    let mut cmd = crate::silent_command(exe);
    cmd.arg("-m")
        .arg(root.join("models/ocr.gguf"))
        .arg("--mmproj")
        .arg(root.join("models/vision.gguf"))
        .args([
            "--jinja",
            "--temp",
            "0",
            "-n",
            "4096",
            "-c",
            "8192",
            "-t",
            "2",
            "-tb",
            "2",
            "--no-warmup",
            "--log-colors",
            "off",
            "-p",
        ])
        .arg(match mode {
            Mode::Text => "OCR:",
            Mode::Table => "Table Recognition:",
            Mode::Formula => "Formula Recognition:",
        });
    ocr_worker::run_in(cmd, &png, end, "ocr-recognize", data, true)
}

fn prepare(bytes: &[u8], end: Instant) -> Result<Option<Vec<u8>>, String> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
    let bad = || "ocr_invalid_image".to_string();
    ocr_worker::check(end)?;
    if bytes.len() as u64 > ocr_worker::MAX_INPUT {
        return Err(bad());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| bad())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| bad())?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > 25_000_000 {
        return Err(bad());
    }
    let orientation = decoder.orientation().map_err(|_| bad())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| bad())?;
    image.apply_orientation(orientation);
    ocr_worker::check(end)?;
    let image = if w.max(h) > 2200 {
        image.thumbnail(2200, 2200)
    } else {
        image
    };
    let mut rgba = image.into_rgba8();
    let (mut low, mut high) = ([255u8; 3], [0u8; 3]);
    for (i, pixel) in rgba.pixels_mut().enumerate() {
        if i % 16384 == 0 {
            ocr_worker::check(end)?;
        }
        let a = u16::from(pixel[3]);
        for c in 0..3 {
            let v = 255 - ((255 - u16::from(pixel[c])) * a / 255) as u8;
            pixel[c] = v;
            low[c] = low[c].min(v);
            high[c] = high[c].max(v);
        }
        pixel[3] = 255;
    }
    if (0..3).all(|i| high[i] - low[i] <= 2) {
        return Ok(None);
    }
    let mut out = Cursor::new(Vec::new());
    rgba.write_to(&mut out, ImageFormat::Png)
        .map_err(|_| bad())?;
    Ok(Some(out.into_inner()))
}

// b12675 prints a line break on EOG, then two on exit. A generation hitting
// the token limit lacks the EOG break and must not become a saved transcript.
pub(crate) fn decode_response(raw: &str) -> Result<String, String> {
    let raw = raw.replace("\r\n", "\n");
    let answer = raw.strip_suffix("\n\n\n").ok_or_else(invalid)?.trim();
    if answer.len() as u64 > ocr_worker::MAX_OUTPUT / 2 || answer.contains('\0') {
        return Err(invalid());
    }
    Ok(answer.to_owned())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ocr_cli_completion_is_required() {
        assert_eq!(decode_response("\r\n表格\r\n\r\n\r\n").unwrap(), "表格");
        assert!(decode_response("partial\n\n").is_err());
        assert!(prepare(b"xxx", Instant::now() + Duration::from_secs(2)).is_err());
    }
}
