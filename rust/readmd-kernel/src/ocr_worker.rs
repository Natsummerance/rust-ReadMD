//! One isolated OCR process per input. Own its deadline, output bounds,
//! cancellation and scratch. No document path is delivered to a worker.
use std::{
    fs,
    io::Read,
    sync::atomic::AtomicUsize,
    time::{Duration, Instant},
};

pub(crate) const MAX_INPUT: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_OUTPUT: u64 = 1024 * 1024;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn check(deadline: Instant) -> Result<(), String> {
    if crate::speech::cancelled() {
        Err("cancelled".into())
    } else if Instant::now() >= deadline {
        Err("ocr_timeout".into())
    } else {
        Ok(())
    }
}

// Vision compiles its recognition model into Library/Caches. A new HOME for
// every page recompiles the same model and leaves unowned cache files in the
// task journal. Keep that framework cache separate from document bytes.
#[cfg(target_os = "macos")]
fn vision_home(data: &std::path::Path) -> Result<std::path::PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;
    let mut home = data.join("vision-runtime");
    let base = home.clone();
    for part in ["", "Library", "Caches"] {
        if !part.is_empty() {
            home.push(part);
        }
        match fs::DirBuilder::new().mode(0o700).create(&home) {
            Ok(()) => (),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&home).is_ok_and(|m| m.is_dir()) =>
            {
                ()
            }
            _ => return Err("ocr_failed".into()),
        }
    }
    Ok(base)
}

pub(crate) fn run(
    mut command: std::process::Command,
    bytes: &[u8],
    deadline: Instant,
    purpose: &'static str,
) -> Result<String, String> {
    check(deadline)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err("ocr_invalid_image".into());
    }
    let paths = crate::ocr_portable::paths();
    let _slot = crate::capability_process::reserve_worker(&paths.data_dir, "ocr", &ACTIVE)
        .map_err(|e| e.code)?;
    let work = crate::task_workspace::Workspace::create(&paths.data_dir, purpose)
        .map_err(|_| "ocr_failed")?;
    work.run_to_completion(|| {
        check(deadline)?;
        let input = work.path().join("input");
        crate::task_workspace::write(&input, bytes).map_err(|_| "ocr_failed")?;
        let input = fs::File::open(input).map_err(|_| "ocr_failed")?;
        let output = tempfile::NamedTempFile::new_in(work.path()).map_err(|_| "ocr_failed")?;
        let errors = tempfile::NamedTempFile::new_in(work.path()).map_err(|_| "ocr_failed")?;
        for file in [&output, &errors] {
            crate::task_workspace::track_created(file.path(), file.as_file())
                .map_err(|_| "ocr_failed")?;
        }
        let home = work.path().to_path_buf();
        #[cfg(target_os = "macos")]
        let home = if purpose == "macos-ocr" {
            vision_home(&paths.data_dir)?
        } else {
            home
        };
        command
            .env_clear()
            .env("HOME", &home)
            .env("CFFIXED_USER_HOME", &home)
            .env("TMPDIR", work.path())
            .env("LANG", "en_US.UTF-8");
        let mut child = crate::worker_sandbox::spawn_managed_with_input(
            &mut command,
            work.path(),
            &input,
            output.as_file(),
            errors.as_file(),
        )
        .map_err(|_| "ocr_failed")?;
        loop {
            check(deadline)?; // ManagedWorker drops/kills/reaps on every exit.
            if [output.as_file(), errors.as_file()]
                .iter()
                .any(|file| file.metadata().map_or(true, |m| m.len() > MAX_OUTPUT))
            {
                return Err("ocr_failed".into());
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut result = String::new();
                    output
                        .reopen()
                        .map_err(|_| "ocr_failed")?
                        .take(MAX_OUTPUT + 1)
                        .read_to_string(&mut result)
                        .map_err(|_| "ocr_failed")?;
                    check(deadline)?;
                    let value: serde_json::Value =
                        serde_json::from_str(&result).map_err(|_| "ocr_failed")?;
                    if status != 0 || !value["error"].is_null() {
                        return Err(match value["error"].as_str() {
                            Some("ocr_busy") => "ocr_busy",
                            Some("ocr_timeout") => "ocr_timeout",
                            Some("ocr_no_engine") => "ocr_no_engine",
                            Some("ocr_invalid_image") => "ocr_invalid_image",
                            Some("ocr_language_unavailable") => "ocr_language_unavailable",
                            _ => "ocr_failed",
                        }
                        .into());
                    }
                    return value["text"]
                        .as_str()
                        .filter(|s| s.len() as u64 <= MAX_OUTPUT / 2)
                        .map(str::to_owned)
                        .ok_or_else(|| "ocr_failed".into());
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => return Err("ocr_failed".into()),
            }
        }
    })
    .map_err(|_| "ocr_failed")?
}
