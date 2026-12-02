//! ReadMD native kernel: storage, documents, HTTP API and desktop host.
//!
//! The kernel owns the authorities the legacy Python server owned: filesystem
//! access to markdown sources, the SQLite metadata index, settings and the
//! loopback HTTP contract consumed by the web UI.

pub mod ai;
pub mod ai_completion;
#[cfg(feature = "mobile-ffi")]
pub mod mobile_ffi;
#[cfg(test)]
mod production_audit_tests;
pub mod batch2;
pub mod bibtex;
pub mod academic;
#[cfg(test)]mod academic_display_punctuation_tests;
#[cfg(test)]mod academic_citation_intext_tests;
#[cfg(test)]mod academic_empty_names_tests;
pub mod publication;
pub mod publication_rich;
pub mod publication_docx_citations;
pub mod publication_sections;
#[cfg(test)]mod publication_structure_export_tests;
pub mod publication_metadata;
pub mod publication_profile;
#[cfg(test)]mod publication_profile_api_tests;
pub mod publication_note_policies;
mod rust_pdf_notes;
pub mod publication_inline_text;
pub mod publication_inline_view;
pub mod publication_text_runs;
#[cfg(test)]mod publication_inline_api_tests;
#[cfg(test)]mod publication_caption_author_guard_tests;
pub mod publication_navigation;
pub mod publication_metadata_formats;
pub mod publication_pdf_metadata;
#[cfg(test)]mod publication_export_tests;
pub mod cross_references;
pub mod code_chunk_runner;
mod code_chunk_output;
pub mod codecs;
pub mod content;
#[cfg(windows)]
mod atomic_replace;
pub mod document_history;
pub mod document_transaction;
pub mod document_operations;
pub mod document_refactor_links;
pub mod document_refactor;
mod settings_persistence;
pub mod review;
mod review_store;
pub mod review_api;
mod manuscript;
mod ink;
pub mod ai_review;
pub mod ai_harness;
mod ai_task_store;
pub mod ai_task_api;
pub mod export_snapshot;
pub mod export_snapshot_api;
mod review_route;
mod review_transport;
pub mod document_assets;
pub mod openapi_document;
pub mod collaboration;
pub mod collaboration_host;
pub mod mobile_handoff;
pub mod capabilities;
pub mod document_intelligence;
pub mod convert;
pub(crate) mod conversion_errors;
pub mod convert_ext;
pub mod crypto;
pub mod diagrams;
pub mod headless_renderer;
pub mod import_processor;
pub mod latex2omml;
pub mod math_catalog;
pub mod math_document;
pub mod math_dsl;
pub mod math_extension;
pub mod math_migration;
pub mod math_formats;
mod math_word;
mod math_word_projection;
pub(crate) mod math_defaults;
mod math_document_defaults;
mod math_render_json;
#[cfg(test)]
mod math_document_defaults_export_tests;
mod math_source_context;
mod math_context;
mod math_theme;
mod math_font_theme;
pub mod unicode_math;
pub mod upgrade_api;
pub mod worker_sandbox;
pub mod task_workspace;
pub mod capability_archive;

/// Tests that temporarily override the shared data root must also serialize
/// ambient readers of that root. This is absent from production builds.
#[cfg(test)]
pub(crate) fn test_data_dir_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
pub mod link_indexer;
pub mod mdexport;
pub mod native_diagrams;
/// Shared pulldown-cmark AST for the DOCX / LaTeX / PDF exporters.
pub mod md_ast;
pub mod table_geometry;
/// AST-based Markdown → LaTeX writer used by the LaTeX export.
pub mod latex_writer;
/// AST-based Markdown → DOCX (WordprocessingML) writer.
pub mod docx_writer;
/// Rule-based syntax colouring for exported code blocks.
pub mod code_highlight;
/// Encoding detection and non-lossy encoding for the editor save path.
pub mod text_encoding;
pub(crate) mod document_copy;
pub(crate) mod mobile_document_bundle;
/// TrueType subset embedding (CIDFontType2 / Identity-H) for the PDF writer.
pub mod pdf_fonts;
/// OMML tree reader + MathML writer shared by EPUB/PDF math.
pub mod omml;
pub mod math_equation_array;
pub mod math_spacing;
/// OpenType MATH layout → vector glyph paths for PDF formulas.
pub mod math_layout;
mod html_math;
mod html_footnotes;
/// AST-based EPUB chapter (XHTML) writer.
pub mod epub_writer;
/// In-process Win32 `IFileDialog` pickers (no PowerShell spawn).
pub mod win_dialogs;
/// Cross-platform dialogs (Win32 / osascript / zenity·kdialog) and open/reveal.
pub mod native_dialogs;
/// Excel 97-2003 (BIFF5/8) → Markdown tables.
pub mod xls_biff;
/// PowerPoint 97-2003 record stream → Markdown.
pub mod ppt_binary;
pub(crate) mod pptx_export;
/// MOBI / AZW / PalmDOC → HTML → Markdown.
pub mod mobi;
pub mod ocr;
pub(crate) mod ocr_portable;
#[cfg(target_os = "macos")]
pub mod ocr_macos;
#[cfg(all(target_os = "macos", feature = "desktop"))]
pub mod macos_file_dialog;
/// Windows.Media.Ocr / Windows.Data.Pdf native OCR (no-op elsewhere).
pub mod ocr_winrt;
#[cfg(target_os="macos")]
mod macos_pdf_render;
pub mod parity_aichat;
pub mod parity_diagram;
pub mod parity_pets;
/// P10 parity layer for `/api/ocr`, `/api/transcribe`, `/api/url`,
/// `/api/web/extract` and `/api/web/cancel`.  Declared at the crate root (not
/// nested via `#[path]` the way `parity_code` is) and routed from
/// `server.rs::ROUTES`.
pub mod parity_web;
pub mod pet_host;
pub mod pet_paths;
pub mod pet_window_state;
pub mod plugin_manager;
pub mod readmd_fix;
pub mod server;
pub mod store;
pub mod transcribe;
pub mod speech;
pub(crate) mod whisper_cpp;
pub mod mail;
pub mod export_preview;
pub mod svg_render;
pub mod validators;
pub mod version_spec;
pub mod lan_guard;
pub mod desktop_pet;
pub mod window_state;
pub mod ole2;
pub mod pet_queue;
pub mod texmd;
pub mod pdf_editor;
mod office_package;
mod office_preview;
mod office_render;
pub mod pdf_workspace;
pub mod capability_packs;
pub mod capability_store;
pub(crate) mod capability_process;
pub mod capability_delivery;
/// Legacy `.doc` (Word 6/95 WordDocument stream) text extraction, line-for-line
/// against `src/readmd_modules/convert.py::parse_doc_stream_to_md`.
pub mod doc_legacy;
/// `src/readmd_modules/updater.py` tiers 2 and 3 (302 redirect sniffing
/// and `SHA256SUMS.txt` asset re-assembly) plus `readmd.py::check_latest_release`.
pub mod updater;
pub mod toc_engine;
pub mod source_map;
pub mod epub_render;
pub mod epub_preview;
pub mod export_profiles;
pub mod pdf_text;
pub mod native_system;
pub mod win_registry;
pub mod update_install;
#[cfg(all(windows, feature = "desktop"))]
pub mod native_tray;

pub mod pet_launcher;
pub mod pet_probe;

/// `src/readmd_modules/mdexport/formula.py::repair_latex` plus the PNG sizing
/// helpers `png_size` / `_needs_cjk_font`, byte-for-byte against CPython
/// (117-row oracle table).
pub mod formula_repair;
/// `src/readmd_modules/mdexport/styles.py` -- the whole export style schema:
/// defaults, presets, `deep_merge`, `_clamp` (including its int/float taint),
/// `sanitize`, `page_dimensions`, `preset_style`, `_hex`/`_font`.
pub mod export_styles;
/// `src/readmd_modules/skill_import.py` — skill package import.
pub mod skill_import;
pub mod skill_workbench;
pub mod conversation_history;
/// `src/readmd_modules/ai.py` provider transports (skill_messages/chat_anthropic).
pub mod ai_providers;
/// `src/readmd_modules/mdexport/pdf_render.py` native PDF renderer.
pub mod pdf_render;
/// Stable error / note / warning codes riding next to the legacy Chinese text.
pub mod api_codes;
pub mod cancel;
pub mod latex_compile;
pub mod typst_compile;
pub mod publication_fonts;
mod publication_budget;
pub mod typst_writer;
pub mod publication_layout;
pub mod publication_blocks;
pub mod publication_typography;
#[cfg(test)] mod publication_typography_docx_tests;
#[cfg(test)]
mod publication_typography_entry_tests;
pub mod publication_pagination;
mod docx_local_style;
pub mod scientific_figures;
/// `readmd --mcp`: Model Context Protocol server on stdio.
pub mod mcp;

pub use crate::error::{ApiError, ApiResult, Error, Result};
pub use crate::process::silent_command;

/// `parity_code` is declared with `#[path]` **inside** `code_chunk_runner`
/// (`code_chunk_runner.rs`, `pub mod parity_code`), because its body reaches
/// `super::execute_code_chunk_dict` / `super::EXECUTION_TIMEOUT` /
/// `super::MAX_TIMEOUT_SECONDS` in that parent.  Declaring it here as well would
/// compile the 30 KB file a second time as a second module *and* fail to
/// type-check (`super::` has no parent at the crate root), so the crate-root
/// spelling `crate::parity_code::h_code_run` is provided by re-export instead.
/// `code_chunk_runner.rs:645 fn which` therefore needs no visibility change:
/// the module tree is unchanged and `super::super::which` still resolves.
pub use crate::code_chunk_runner::parity_code;

pub mod process {
    use std::process::Command;

    pub fn silent_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
        let mut cmd = Command::new(program);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        cmd
    }
}

use std::sync::Mutex;
use std::time::Instant;

pub mod error {
    use serde_json::{json, Value};
    use std::fmt;

    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        #[error("io: {0}")]
        Io(#[from] std::io::Error),
        #[error("sqlite: {0}")]
        Sql(#[from] rusqlite::Error),
        #[error("json: {0}")]
        Json(#[from] serde_json::Error),
        #[error("utf8: {0}")]
        Utf8(#[from] std::string::FromUtf8Error),
        #[error("crypto: {0}")]
        Crypto(String),
        #[error("{0}")]
        Msg(String),
    }

    pub type Result<T> = std::result::Result<T, Error>;

    /// How the failure becomes an HTTP body.
    ///
    /// `readmd.py` only ever emits three shapes, and the parity harness diffs
    /// the key set of each one, so a handler may not invent a fourth:
    ///
    /// * [`ErrorShape::ApiCode`] — `Handler._send_api_error(status, code, **extra)`
    ///   at `readmd.py:1421`: `{"ok": false, "error_code": "<code>", ...extra}`.
    /// * [`ErrorShape::LegacyError`] — `Handler._send_json(status, {'error': text})`,
    ///   the pre-`error_code` envelope the reader/save/control routes still use.
    /// * [`ErrorShape::PlainText`] — `Handler._send(status, 'text/plain; charset=utf-8', body)`,
    ///   used by the dispatcher itself (`missing p`, `not found`, `forbidden`).
    #[derive(Debug, Clone)]
    pub enum ErrorShape {
        ApiCode { extras: Vec<(String, Value)> },
        LegacyError { text: String },
        PlainText { body: String },
    }

    /// HTTP facing failure. `code` is the stable machine string the UI localizes.
    #[derive(Debug, Clone)]
    pub struct ApiError {
        pub status: u16,
        pub code: String,
        /// Diagnostics only: never part of a response body, matching the legacy
        /// server's rule that exception text must not leave the process.
        pub detail: Option<String>,
        pub shape: ErrorShape,
    }

    impl ApiError {
        fn api_code(status: u16, code: String) -> ApiError {
            ApiError {
                status,
                code,
                detail: None,
                shape: ErrorShape::ApiCode { extras: Vec::new() },
            }
        }

        pub fn new<S: Into<String>>(status: u16, code: S) -> ApiError {
            ApiError::api_code(status, code.into())
        }
        pub fn with<S: Into<String>, D: Into<String>>(status: u16, code: S, detail: D) -> ApiError {
            ApiError::api_code(status, code.into()).noted("detail", detail)
        }

        /// Attach one key of the Python `**extra` kwargs.
        ///
        /// `detail` is the one key `readmd.py` never sends, so it is routed to
        /// the internal diagnostics string instead of the response body.
        pub fn noted<D: Into<String>>(mut self, key: &str, value: D) -> ApiError {
            let value = value.into();
            if key == "detail" {
                self.detail = Some(match &self.detail {
                    Some(prev) if !prev.is_empty() => format!("{prev}; {value}"),
                    _ => value,
                });
                return self;
            }
            match &mut self.shape {
                ErrorShape::ApiCode { extras } => {
                    extras.retain(|(k, _)| k != key);
                    extras.push((key.to_string(), json!(value)));
                }
                _ => {
                    self.detail = Some(match &self.detail {
                        Some(prev) if !prev.is_empty() => format!("{prev}; {key}: {value}"),
                        _ => format!("{key}: {value}"),
                    });
                }
            }
            self
        }

        /// Same as [`ApiError::noted`] but keeps a JSON value (Python passes
        /// lists and numbers through `_send_api_error` as-is).
        pub fn noted_json(mut self, key: &str, value: Value) -> ApiError {
            if let ErrorShape::ApiCode { extras } = &mut self.shape {
                extras.retain(|(k, _)| k != key);
                extras.push((key.to_string(), value));
            }
            self
        }

        pub fn bad_request<S: Into<String>>(code: S) -> ApiError {
            ApiError::api_code(400, code.into())
        }
        pub fn forbidden<S: Into<String>>(code: S) -> ApiError {
            ApiError::api_code(403, code.into())
        }
        pub fn not_found<S: Into<String>>(code: S) -> ApiError {
            ApiError::api_code(404, code.into())
        }
        pub fn internal<S: Into<String>>(code: S) -> ApiError {
            ApiError::api_code(500, code.into())
        }
        /// Capability the Rust kernel does not provide yet. Never silent: the UI
        /// can localize the code and the parity report can count it.
        pub fn pending<S: Into<String>>(feature: S) -> ApiError {
            ApiError::api_code(501, "rust_kernel_pending".to_string()).noted("feature", feature.into())
        }
        pub fn with_status(mut self, status: u16) -> ApiError {
            self.status = status;
            self
        }

        /// `readmd.py: _send_json(status, {'error': <text>})`.
        pub fn legacy_error<S: Into<String>>(status: u16, text: S) -> ApiError {
            let text = text.into();
            ApiError {
                status,
                code: text.clone(),
                detail: None,
                shape: ErrorShape::LegacyError { text },
            }
        }

        /// `readmd.py: _send(status, 'text/plain; charset=utf-8', <body>)`.
        pub fn plain_text<S: Into<String>>(status: u16, body: S) -> ApiError {
            let body = body.into();
            ApiError {
                status,
                code: body.clone(),
                detail: None,
                shape: ErrorShape::PlainText { body },
            }
        }

        pub fn is_plain_text(&self) -> bool {
            matches!(self.shape, ErrorShape::PlainText { .. })
        }

        pub fn payload(&self) -> Value {
            match &self.shape {
                ErrorShape::ApiCode { extras } => {
                    let mut out = json!({ "ok": false, "error_code": self.code });
                    if let Some(map) = out.as_object_mut() {
                        for (k, v) in extras {
                            map.insert(k.clone(), v.clone());
                        }
                    }
                    out
                }
                ErrorShape::LegacyError { text } => json!({ "error": text }),
                ErrorShape::PlainText { body } => Value::String(body.clone()),
            }
        }
    }

    impl From<std::io::Error> for ApiError {
        fn from(e: std::io::Error) -> ApiError {
            ApiError::internal("io_error").noted("detail", e.to_string())
        }
    }
    impl fmt::Display for ApiError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match &self.detail {
                Some(d) => write!(f, "{} ({}: {})", self.status, self.code, d),
                None => write!(f, "{} ({})", self.status, self.code),
            }
        }
    }

    impl std::error::Error for ApiError {}

    impl From<Error> for ApiError {
        fn from(e: Error) -> ApiError {
            let text = e.to_string();
            if text.contains("denied") || text.contains("forbidden") {
                ApiError::with(403, "forbidden", text)
            } else if text.contains("not found") || text.contains("cannot resolve") {
                ApiError::with(404, "not_found", text)
            } else if text.contains("empty path") {
                ApiError::with(400, "missing_path", text)
            } else {
                ApiError::with(500, "internal_error", text)
            }
        }
    }

    pub type ApiResult<T> = std::result::Result<T, ApiError>;
}

mod package_download;
mod quoted_strong;
mod image_export;
mod export_profile_packs;

pub mod paths {
    use super::error::{Error, Result};
    use std::ffi::OsString;
    use std::path::{Component, Path, PathBuf};

    #[derive(Debug, Clone)]
    pub struct AppPaths {
        pub data_dir: PathBuf,
        pub db_path: PathBuf,
        pub assets_dir: PathBuf,
        pub workspace: PathBuf,
    }

    fn env_text(key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.trim().is_empty())
    }

    pub fn home_dir() -> PathBuf {
        match env_text("USERPROFILE").or_else(|| env_text("HOME")) {
            Some(h) => PathBuf::from(h),
            None => PathBuf::from("."),
        }
    }

    fn config_base() -> PathBuf {
        if cfg!(windows) {
            return match env_text("APPDATA") {
                Some(a) => PathBuf::from(a),
                None => home_dir().join("AppData").join("Roaming"),
            };
        }
        if cfg!(target_os = "macos") {
            return home_dir().join("Library").join("Application Support");
        }
        match env_text("XDG_DATA_HOME") {
            Some(x) => PathBuf::from(x),
            None => home_dir().join(".local").join("share"),
        }
    }

    /// Honours `READMD_DATA_DIR` so the Rust kernel and the legacy app can point
    /// at one library instead of needing a copy step.
    pub fn data_dir() -> PathBuf {
        match env_text("READMD_DATA_DIR") {
            Some(p) => PathBuf::from(p),
            None => config_base().join("readmd"),
        }
    }

    /// Ordered places the frontend may live: the env override, beside the exe,
    /// the Linux FHS layout (`bin/../share/readmd/assets`), the macOS bundle
    /// (`MacOS/../Resources/assets`), dev-tree ancestors, cwd, the source tree.
    pub fn assets_candidates(exe_dir: &Path, env_override: Option<&str>, cwd: &Path) -> Vec<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = env_override {
            candidates.push(PathBuf::from(p));
        }
        candidates.push(exe_dir.join("assets"));
        candidates.push(exe_dir.join("..").join("share").join("readmd").join("assets"));
        candidates.push(exe_dir.join("..").join("Resources").join("assets"));
        for up in 1..=5usize {
            let mut p = exe_dir.to_path_buf();
            for _ in 0..up {
                p = p.join("..");
            }
            candidates.push(p.join("assets"));
        }
        candidates.push(cwd.join("assets"));
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        candidates
    }

    pub fn assets_dir() -> PathBuf {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let env = env_text("READMD_ASSETS_DIR");
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match assets_candidates(&exe_dir, env.as_deref(), &cwd).into_iter().find(|p| p.is_dir()) {
            Some(p) => p,
            None => exe_dir.join("assets"),
        }
    }

    /// Windows canonicalize returns verbatim `\\?\` paths; the legacy API and the
    /// shipped UI compare and display plain drive paths.
    pub fn strip_verbatim(path: PathBuf) -> PathBuf {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!("\\\\{}", rest));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
        path
    }

    pub fn canonicalize_or_clean(path: &Path) -> PathBuf {
        match std::fs::canonicalize(path) {
            Ok(c) => strip_verbatim(c),
            Err(_) => {
                let mut out = PathBuf::new();
                for c in path.components() {
                    match c {
                        Component::ParentDir => {
                            out.pop();
                        }
                        Component::CurDir => {}
                        other => out.push(other.as_os_str()),
                    }
                }
                out
            }
        }
    }

    /// A packaged Windows caller may see a merged AppData directory while an
    /// opened file resolves into its MSIX LocalCache. Resolve the trusted entry
    /// file before using its directory as the static-assets containment root.
    /// An explicit index symlink must not grant access to its target directory.
    pub fn resolve_assets_directory(directory: &Path) -> PathBuf {
        let index = directory.join("index.html");
        if std::fs::symlink_metadata(&index)
            .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
        {
            if let Ok(resolved) = std::fs::canonicalize(&index) {
                if let Some(parent) = strip_verbatim(resolved).parent() {
                    return parent.to_path_buf();
                }
            }
        }
        canonicalize_or_clean(directory)
    }

    pub fn path_starts_with(path: &Path, prefix: &Path) -> bool {
        if path.starts_with(prefix) {
            return true;
        }
        #[cfg(windows)]
        {
            let p_str = path.to_string_lossy().to_ascii_lowercase();
            let pre_str = prefix.to_string_lossy().to_ascii_lowercase();
            let pre_clean = pre_str.trim_end_matches(['\\', '/']);
            if p_str == pre_clean {
                return true;
            }
            if p_str.starts_with(pre_clean) {
                let next_char = p_str[pre_clean.len()..].chars().next();
                if next_char == Some('\\') || next_char == Some('/') {
                    return true;
                }
            }
        }
        false
    }

    /// Canonicalize a path that may not exist yet by walking up to the nearest
    /// existing ancestor. Needed so create and rename targets can be authorized.
    pub fn canonical_existing(path: &Path) -> Result<PathBuf> {
        let mut stack: Vec<OsString> = Vec::new();
        let mut cur = path;
        loop {
            if let Ok(c) = std::fs::canonicalize(cur) {
                let mut out = strip_verbatim(c);
                for seg in stack.iter().rev() {
                    out.push(seg);
                }
                return Ok(out);
            }
            match cur.file_name() {
                Some(name) => {
                    stack.push(name.to_os_string());
                    match cur.parent() {
                        Some(p) if !p.as_os_str().is_empty() => cur = p,
                        _ => {
                            return Err(Error::Msg(format!(
                                "cannot resolve {}",
                                path.display()
                            )))
                        }
                    }
                }
                None => {
                    return Err(Error::Msg(format!(
                        "cannot resolve {}",
                        path.display()
                    )))
                }
            }
        }
    }

    impl AppPaths {
        pub fn resolve() -> Result<AppPaths> {
            let data = data_dir();
            std::fs::create_dir_all(&data)?;
            let workspace = match env_text("READMD_WORKSPACE") {
                Some(p) => PathBuf::from(p),
                None => data.join("workspace"),
            };
            std::fs::create_dir_all(&workspace)?;
            Ok(AppPaths {
                assets_dir: assets_dir(),
                db_path: data.join("readmd.db"),
                data_dir: data,
                workspace,
            })
        }

        pub fn with_dirs(data_dir: &Path, workspace: &Path, assets_dir: &Path) -> AppPaths {
            AppPaths {
                db_path: data_dir.join("readmd.db"),
                assets_dir: assets_dir.to_path_buf(),
                data_dir: data_dir.to_path_buf(),
                workspace: workspace.to_path_buf(),
            }
        }

        pub fn doc_roots(&self) -> Vec<PathBuf> {
            let mut v = vec![self.workspace.clone(), self.uploads_dir()];
            v.extend(Self::extra_roots());
            v
        }

        pub fn check_doc_allowed(&self, canonical: &Path) -> Result<()> {
            for root in self.doc_roots() {
                let clean_root = canonicalize_or_clean(&root);
                if path_starts_with(canonical, &clean_root) {
                    return Ok(());
                }
            }
            Err(Error::Msg(format!(
                "path denied: outside allowed roots: {}",
                canonical.display()
            )))
        }

        pub fn extra_roots() -> Vec<PathBuf> {
            match env_text("READMD_EXTRA_ROOTS") {
                Some(list) => list
                    .split(|c| c == ';' || c == ':')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect(),
                None => Vec::new(),
            }
        }

        pub fn roots(&self) -> Vec<PathBuf> {
            let mut v = vec![self.workspace.clone(), self.data_dir.clone()];
            v.extend(Self::extra_roots());
            v
        }

        pub fn check_allowed(&self, canonical: &Path) -> Result<()> {
            for root in self.roots() {
                let clean_root = canonicalize_or_clean(&root);
                if path_starts_with(canonical, &clean_root) {
                    return Ok(());
                }
            }
            Err(Error::Msg(format!("path denied: outside allowed roots: {}", canonical.display())))
        }

        /// Accepts absolute or root-relative paths, percent-encoded or plain.
        pub fn resolve_doc(&self, raw: &str) -> Result<PathBuf> {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(Error::Msg("empty path".into()));
            }
            let decoded = percent_encoding::percent_decode_str(trimmed)
                .decode_utf8_lossy()
                .into_owned();
            let mut s = decoded.strip_prefix("file://").unwrap_or(&decoded).trim();
            // Handle file:///C:/path (strip extra leading slash before Windows drive letter)
            if (s.starts_with('/') || s.starts_with('\\')) && s.len() >= 3 {
                let bytes = s.as_bytes();
                if bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
                    s = &s[1..];
                }
            }
            let candidate = PathBuf::from(s.replace('/', std::path::MAIN_SEPARATOR_STR));
            let is_abs = candidate.is_absolute();
            let joined = if is_abs {
                candidate
            } else {
                self.workspace.join(&candidate)
            };
            let canonical = canonical_existing(&joined)?;
            if !is_abs {
                self.check_doc_allowed(&canonical)?;
            }
            Ok(canonical)
        }

        /// Stable UI-facing path: relative to the nearest allowed root, `/` separated.
        pub fn display_path(&self, canonical: &Path) -> String {
            let resolved=canonicalize_or_clean(canonical);
            let canonical=resolved.as_path();
            for root in self.roots() {
                let rc = canonicalize_or_clean(&root);
                if let Ok(rel) = canonical.strip_prefix(&rc) {
                    let s = rel.to_string_lossy().replace('\\', "/");
                    if !s.is_empty() {
                        return s;
                    }
                    return ".".into();
                }
            }
            canonical.to_string_lossy().replace('\\', "/")
        }

        pub fn uploads_dir(&self) -> PathBuf {
            self.data_dir.join("uploads")
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn tempdir(tag: &str) -> PathBuf {
            let mut p = std::env::temp_dir().join(format!("readmd-k-{}-{}", tag, std::process::id()));
            p.push(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos().to_string())
                .unwrap_or_default());
            std::fs::create_dir_all(&p).unwrap();
            p
        }

        #[test]
        fn rejects_paths_outside_roots() {
            let dir = tempdir("roots");
            let paths = AppPaths::with_dirs(&dir, &dir.join("ws"), &dir.join("assets"));
            std::fs::create_dir_all(paths.workspace.join("sub")).unwrap();
            let inside = paths.resolve_doc("sub/a.md").unwrap();
            assert!(inside.ends_with("a.md"));
            assert!(paths.resolve_doc("../escape.md").is_err());
            assert!(paths.resolve_doc("").is_err());
        }

        #[test]
        fn display_path_is_relative() {
            let dir = tempdir("display");
            let paths = AppPaths::with_dirs(&dir, &dir.join("ws"), &dir.join("assets"));
            std::fs::create_dir_all(paths.workspace.join("notes")).unwrap();
            let f = paths.workspace.join("notes").join("x.md");
            std::fs::write(&f, b"# x").unwrap();
            assert_eq!(paths.display_path(&paths.canonicalize_or_clean_test(&f)), "notes/x.md");
        }
    }

    impl AppPaths {
        #[doc(hidden)]
        pub fn canonicalize_or_clean_test(&self, path: &Path) -> PathBuf {
            canonicalize_or_clean(path)
        }
    }
}

pub mod settings {
    use serde_json::{Map, Value};
    use std::path::PathBuf;

    #[derive(Debug, Clone)]
    pub struct Settings {
        path: PathBuf,
        value: Value,
    }

    pub fn defaults() -> Value {
        let mut m = Map::new();
        m.insert("theme".into(), Value::String("system".into()));
        m.insert("language".into(), Value::String("auto".into()));
        m.insert("recent".into(), Value::Array(Vec::new()));
        m.insert("autostart".into(), Value::Bool(false));
        m.insert("engine".into(), Value::String("rust".into()));
        Value::Object(m)
    }

    impl Settings {
        pub fn load(path: &PathBuf) -> Settings {
            let value = std::fs::read_to_string(path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .unwrap_or_else(defaults);
            Settings { path: path.clone(), value }
        }

        pub fn all(&self) -> Value {
            self.value.clone()
        }

        pub fn get(&self, key: &str) -> Value {
            self.value.get(key).cloned().unwrap_or(Value::Null)
        }

        /// Shallow merge; an explicit null removes the key, matching the legacy
        /// settings writer used by the UI.
        pub fn merge(&mut self, patch: &Value) -> Value {
            let _ = self.merge_checked(patch);
            self.value.clone()
        }

        /// A persistence acknowledgement for callers that must not proceed
        /// after a failed or uncertain write. Legacy merge keeps its Value API.
        pub fn merge_checked(&mut self, patch: &Value) -> std::io::Result<Value> {
            let committed = crate::settings_persistence::merge(&self.path, patch, &defaults())?;
            self.value = committed;
            Ok(self.value.clone())
        }

        /// Session versions always come from the locked disk object, never a
        /// possibly stale Settings instance. Failed/uncertain I/O keeps memory.
        pub(crate) fn read_session_checked(&mut self) -> Result<Value, crate::settings_persistence::SessionError> {
            let committed = crate::settings_persistence::read_session(&self.path, &defaults())?;
            self.value = committed.settings;
            Ok(committed.response)
        }

        pub(crate) fn write_session_checked(&mut self, request: &Value) -> Result<Value, crate::settings_persistence::SessionError> {
            let committed = crate::settings_persistence::write_session(&self.path, request, &defaults())?;
            self.value = committed.settings;
            Ok(committed.response)
        }

        pub fn set(&mut self, key: &str, value: Value) -> Value {
            let mut patch = Map::new();
            patch.insert(key.into(), value);
            self.merge(&Value::Object(patch))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn merge_roundtrips_and_removes() {
            let dir = std::env::temp_dir().join(format!("readmd-settings-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("settings.json");
            let mut s = Settings::load(&file);
            assert_eq!(s.get("engine"), Value::String("rust".into()));
            s.merge(&serde_json::json!({ "theme": "dark", "recent": null }));
            let again = Settings::load(&file);
            assert_eq!(again.get("theme"), Value::String("dark".into()));
            assert_eq!(again.get("recent"), Value::Null);
        }
    }
}

/// Shared mutable state behind the HTTP surface.
pub struct App {
    pub paths: paths::AppPaths,
    pub store: store::Store,
    pub settings: Mutex<settings::Settings>,
    pub control: Mutex<ControlQueue>,
    pub started_at: Instant,
    pub app_token: String,
    /// `Handler._api_file` adds every document it serves and `_do_save` refuses
    /// anything outside that set (`readmd.py:3015`, `readmd.py:3554`).
    pub authorized_save_paths: Mutex<std::collections::HashSet<String>>,
    /// Mirror of `src.readmd_modules`' `_status` / `_error` maps.
    pub modules: Mutex<modules::Registry>,
    /// Ephemeral completion cache, observed latency and pooled HTTP transport.
    pub completion: ai_completion::Runtime,
    pub collaboration: collaboration_host::Runtime,
    pub mobile_handoff: mobile_handoff::Runtime,
    office_views: office_preview::Views,
    pub(crate) math_context: math_context::Runtime,
    pub review: review::Service,
    pub ai_tasks: ai_harness::Service,
}

/// Mirrors `readmd.py`'s `_CONTROL` dictionary: every entry is a queue that a
/// polling reader pops one element from, never a single-slot mailbox.
#[derive(Debug, Default)]
pub struct ControlQueue {
    /// `_CONTROL['queue']` — `push_control()` / `pop_control()`.
    pub open_queue: std::collections::VecDeque<String>,
    /// `_CONTROL['pet_batches']` — `push_pet_batch()` / `pop_pet_batch()`.
    pub pet_batches: std::collections::VecDeque<Vec<String>>,
    /// `_CONTROL['pet_menus']` — `push_pet_menu()` / `pop_pet_menu()`.
    pub pet_menus: u32,
    pub pet_actions: std::collections::VecDeque<serde_json::Value>,
}

/// Workspace documents indexed before the first request is served.
const BOOT_INDEX_LIMIT: usize = 4000;

/// On-demand feature module registry.
///
/// The legacy server imports each optional module the first time an endpoint
/// needs it and reports the state through `/api/modules`.  The Rust kernel
/// compiles every engine in, so the registry exists to keep the *contract*
/// identical: `idle` until a real local engine operation passes, then `ready`,
/// `error` or `disabled`.
pub mod modules {
    use serde_json::Value;
    use std::collections::HashMap;

    /// `src.readmd_modules.MODULES`, in the legacy declaration order.
    pub const MODULES: &[&str] =
        &["convert", "ocr", "web", "ai", "transcribe", "pdf_editor"];
    /// File recognition may initialize large runtime/model state. Ordinary
    /// reader startup and status polling must leave it untouched.
    pub const DEFERRED_MODULES: &[&str] = &["ocr", "transcribe"];

    #[derive(Debug, Default, Clone)]
    pub struct Registry {
        status: HashMap<String, String>,
        error: HashMap<String, String>,
    }

    impl Registry {
        /// `_status = {name: 'idle' for name in MODULES}`
        pub fn fresh() -> Registry {
            let mut status = HashMap::new();
            for name in MODULES {
                status.insert((*name).to_string(), "idle".to_string());
            }
            Registry { status, error: HashMap::new() }
        }

        pub fn is_known(name: &str) -> bool {
            MODULES.contains(&name)
        }

        pub fn set(&mut self, name: &str, state: &str) {
            if !Self::is_known(name) {
                return;
            }
            self.status.insert(name.to_string(), state.to_string());
            self.error.remove(name);
        }

        pub fn set_error(&mut self, name: &str, message: &str) {
            if !Self::is_known(name) {
                return;
            }
            self.status.insert(name.to_string(), "error".to_string());
            self.error.insert(name.to_string(), message.to_string());
        }

        pub fn state(&self, name: &str) -> Option<String> {
            self.status.get(name).cloned()
        }

        pub fn is_ready(&self, name: &str) -> bool {
            self.status.get(name).map(|s| s == "ready").unwrap_or(false)
        }

        /// `RM.status()` -> `(statuses, errors)` snapshots.
        pub fn snapshot(&self) -> (Value, Value) {
            let mut st = serde_json::Map::new();
            for name in MODULES {
                if let Some(state) = self.status.get(*name) {
                    st.insert((*name).to_string(), Value::String(state.clone()));
                }
            }
            let mut err = serde_json::Map::new();
            for (k, v) in &self.error {
                err.insert(k.clone(), Value::String(v.clone()));
            }
            (
                Value::Object(st),
                Value::Object(err),
            )
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn registry_starts_idle_for_the_legacy_module_whitelist() {
            let reg = Registry::fresh();
            let (st, err) = reg.snapshot();
            assert_eq!(st.as_object().map(|m| m.len()), Some(MODULES.len()));
            assert_eq!(st["convert"], Value::String("idle".into()));
            assert_eq!(st["pdf_editor"], Value::String("idle".into()));
            assert_eq!(err, Value::Object(Default::default()));
            assert!(!reg.is_ready("ai"));
        }
    }
}

impl App {
    pub fn bootstrap(mut paths: paths::AppPaths) -> Result<App> {
        paths.assets_dir = paths::resolve_assets_directory(&paths.assets_dir);
        let store = store::Store::open(&paths.db_path)?;
        let settings = settings::Settings::load(&paths.data_dir.join("settings.json"));
        let app = App {
            control: Mutex::new(ControlQueue::default()),
            started_at: Instant::now(),
            store,
            settings: Mutex::new(settings),
            app_token: session_token(&paths.data_dir),
            authorized_save_paths: Mutex::new(std::collections::HashSet::new()),
            modules: Mutex::new(modules::Registry::fresh()),
            completion: ai_completion::Runtime::default(),
            collaboration: collaboration_host::Runtime::default(),
            mobile_handoff: mobile_handoff::Runtime::default(),
            office_views: office_preview::Views::default(),
            math_context: math_context::Runtime::default(),
            review: review::Service::new(&paths.data_dir),
            ai_tasks: ai_harness::Service::new(&paths.data_dir),
            paths,
        };
        capability_delivery::cleanup_uploads(&app.paths.data_dir);
        if app.paths.data_dir.join("ai-tasks.sqlite3").is_file() {
            // A damaged/full optional task journal must not prevent basic
            // reading. Task APIs retain their explicit recovery error.
            let _ = app.ai_tasks.recover_running();
        }
        task_workspace::recover_background(&app.paths.data_dir);
        let _ = content::index_workspace_at_startup(&app, BOOT_INDEX_LIMIT);
        Ok(app)
    }

    pub fn setting(&self, key: &str) -> serde_json::Value {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).get(key)
    }

    pub fn settings_all(&self) -> serde_json::Value {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).all()
    }

    pub fn update_settings(&self, patch: &serde_json::Value) -> serde_json::Value {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .merge(patch)
    }

    /// The settings mutex and independent settings file lock never acquire a
    /// document-operation gate, so callers already holding that gate may use it.
    pub fn update_settings_checked(&self, patch: &serde_json::Value) -> std::io::Result<serde_json::Value> {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .merge_checked(patch)
    }

    pub(crate) fn read_session_checked(&self) -> std::result::Result<serde_json::Value, settings_persistence::SessionError> {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).read_session_checked()
    }

    pub(crate) fn write_session_checked(&self, request: &serde_json::Value) -> std::result::Result<serde_json::Value, settings_persistence::SessionError> {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).write_session_checked(request)
    }
}

fn session_token(seed: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(seed.to_string_lossy().as_bytes());
    h.update(std::process::id().to_string().as_bytes());
    h.update(nanos.to_string().as_bytes());
    let digest = h.finalize();
    let mut out = String::new();
    for b in digest.iter().take(12) {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn assets_candidates_keep_env_and_portable_first_then_packaged_layouts() {
        let exe = std::path::Path::new("/opt/readmd/bin");
        let cwd = std::path::Path::new("/work");
        let c = paths::assets_candidates(exe, Some("/custom/assets"), cwd);
        assert_eq!(c[0], PathBuf::from("/custom/assets"));
        assert_eq!(c[1], exe.join("assets"));
        assert_eq!(c[2], exe.join("..").join("share").join("readmd").join("assets"));
        assert_eq!(c[3], exe.join("..").join("Resources").join("assets"));
        assert!(c.contains(&cwd.join("assets")));
        let no_env = paths::assets_candidates(exe, None, cwd);
        assert_eq!(no_env[0], exe.join("assets"));
    }

    #[test]
    fn session_token_is_stable_length_and_unique() {
        let a = session_token(std::path::Path::new("/tmp/x"));
        let b = session_token(std::path::Path::new("/tmp/y"));
        assert_eq!(a.len(), 24);
        assert_ne!(a, b);
    }

    #[test]
    fn api_error_maps_kernel_errors() {
        let e: ApiError = Error::Msg("path denied: nope".into()).into();
        assert_eq!(e.status, 403);
        assert_eq!(e.code, "forbidden");
        let pending: ApiError = ApiError::pending("convert.docx");
        assert_eq!(pending.status, 501);
        let body = pending.payload();
        assert_eq!(body["ok"], false);
        assert_eq!(body["error_code"], "rust_kernel_pending");
        assert_eq!(body["feature"], "convert.docx");
        // Diagnostics must never leak into the body.
        let leak = ApiError::with(400, "bad", "boom");
        assert_eq!(leak.payload().as_object().unwrap().len(), 2);
    }
}
