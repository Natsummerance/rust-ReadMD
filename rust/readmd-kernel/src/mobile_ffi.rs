//! Stable C ABI for ArkTS/N-API. No new runtime, renderer or AI implementation.
//! The caller supplies app-private absolute directories; credentials remain in
//! the Rust store. CString ownership is explicit across the ABI boundary.
use std::ffi::{c_char, CStr, CString};
use std::path::Path;
use std::sync::{Arc, Mutex};
use serde_json::json;
#[path = "mobile_import_resources.rs"]
mod mobile_import_resources;

/// The same byte-only policy used by native directory import, without crossing
/// the C ABI or starting a runtime. Publication callers retain frozen bytes and
/// validate them before any rasterization/decoder allocation.
pub(crate) fn check_publication_image(name: &str, source: &[u8]) -> Result<(), &'static str> {
    use mobile_import_resources::Error;
    mobile_import_resources::check_image(name.as_bytes(), source).map(|_| ()).map_err(|error| match error {
        Error::Cancelled => "cancelled",
        Error::Budget => "export_snapshot_budget",
        _ => error.code(),
    })
}

struct MobileRuntime {
    app: Arc<crate::App>,
    _server: crate::server::EmbeddedServer,
}
static SERVER: Mutex<Option<MobileRuntime>> = Mutex::new(None);

/// # Safety
/// Both arguments must point to valid NUL-terminated UTF-8 strings for this
/// call's lifetime. Release the return value only via readmd_kernel_free.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_start(data: *const c_char, assets: *const c_char) -> *mut c_char {
    unsafe { start(data, assets, false) }
}

/// Starts an isolated native WebView session. The returned password stays in
/// the host process and is supplied only for the kernel's HTTP challenge.
/// # Safety
/// The pointer and ownership requirements are identical to readmd_kernel_start.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_start_private(data: *const c_char, assets: *const c_char) -> *mut c_char {
    unsafe { start(data, assets, true) }
}

unsafe fn start(data: *const c_char, assets: *const c_char, private: bool) -> *mut c_char {
    let result = std::panic::catch_unwind(|| -> Result<serde_json::Value, &'static str> {
        if data.is_null() || assets.is_null() { return Err("invalid_directory"); }
        let data = unsafe { CStr::from_ptr(data) }.to_str().map_err(|_| "invalid_directory")?;
        let assets = unsafe { CStr::from_ptr(assets) }.to_str().map_err(|_| "invalid_directory")?;
        let data = Path::new(data); let assets = Path::new(assets);
        if !data.is_absolute() || !assets.is_absolute() || !assets.join("index.html").is_file() { return Err("invalid_directory"); }
        let mut server = SERVER.lock().map_err(|_| "kernel_unavailable")?;
        if server.is_some() { return Err("kernel_already_started"); }
        std::fs::create_dir_all(data).map_err(|_| "data_directory_unavailable")?;
        let workspace = data.join("documents");
        std::fs::create_dir_all(&workspace).map_err(|_| "data_directory_unavailable")?;
        let paths = crate::paths::AppPaths::with_dirs(data, &workspace, assets);
        let app = Arc::new(crate::App::bootstrap(paths).map_err(|_| "kernel_bootstrap_failed")?);
        use base64::Engine as _;
        let password = private.then(|| uuid::Uuid::new_v4().simple().to_string());
        let auth = password.as_ref().map(|p| format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("readmd:{p}"))));
        let running = crate::server::start_embedded_with_auth(app.clone(), auth).map_err(|_| "kernel_start_failed")?;
        let mut value = json!({"ok":true,"url":format!("http://127.0.0.1:{}/",running.port)});
        if let Some(password) = password { value["password"] = password.into(); }
        *server = Some(MobileRuntime { app, _server: running }); Ok(value)
    });
    let value = match result { Ok(Ok(v)) => v, Ok(Err(code)) => json!({"ok":false,"error_code":code}), Err(_) => json!({"ok":false,"error_code":"kernel_panicked"}) };
    CString::new(value.to_string()).unwrap().into_raw()
}
#[no_mangle]
pub extern "C" fn readmd_kernel_stop() {
    if let Ok(mut guard) = SERVER.lock() { guard.take(); }
}

/// Returns 1 only for the current kernel's completed provider operation whose
/// exact path, current file identity and raw revision still match its private
/// receipt. All failures return 0 without exposing journal data or granting
/// access. The host keeps its existing native security scope alive for the call.
/// # Safety
/// Arguments must point to valid NUL-terminated UTF-8 strings for this call.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_verify_provider_save(
    document_id: *const c_char, operation_id: *const c_char, path: *const c_char,
) -> i32 {
    std::panic::catch_unwind(|| {
        if document_id.is_null() || operation_id.is_null() || path.is_null() { return 0; }
        let (Ok(document_id), Ok(operation_id), Ok(path)) = (
            unsafe { CStr::from_ptr(document_id) }.to_str(),
            unsafe { CStr::from_ptr(operation_id) }.to_str(),
            unsafe { CStr::from_ptr(path) }.to_str(),
        ) else { return 0; };
        // Pin the current app across coordination. stop/start cannot replace
        // its journal while native code is deciding whether to renew a bookmark.
        let Ok(server) = SERVER.lock() else { return 0; };
        let Some(runtime) = server.as_ref() else { return 0; };
        i32::from(crate::server::verify_provider_save_for_native(&runtime.app, document_id, operation_id, Path::new(path)))
    }).unwrap_or(0)
}

pub type ImportCancel = Option<unsafe extern "C" fn(*mut std::ffi::c_void) -> i32>;

unsafe fn import_bytes<'a>(data: *const u8, length: usize, limit: usize) -> Result<&'a [u8], mobile_import_resources::Error> {
    if length > limit || length > isize::MAX as usize { return Err(mobile_import_resources::Error::Budget); }
    if length == 0 { return Ok(&[]); }
    if data.is_null() { return Err(mobile_import_resources::Error::AnalysisFailed); }
    Ok(unsafe { std::slice::from_raw_parts(data, length) })
}
fn import_reply(cancel: ImportCancel, context: *mut std::ffi::c_void,
    run: impl FnOnce() -> Result<serde_json::Value, mobile_import_resources::Error>) -> *mut c_char {
    let context = context as usize;
    let previous_cancel = crate::speech::cancellation_check();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Synchronous only. The native callback also checks its owner thread
        // before touching JNIEnv; no callback or borrowed bytes survive return.
        crate::speech::with_cancel(Arc::new(move || previous_cancel() || cancel.is_some_and(|callback| unsafe { callback(context as *mut std::ffi::c_void) != 0 })), run)
    }));
    let value = match result {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => json!({"ok":false,"error_code":error.code()}),
        Err(_) => json!({"ok":false,"error_code":"directory_import_analysis_failed"}),
    };
    CString::new(value.to_string()).expect("JSON escapes NUL").into_raw()
}

/// Pure byte analysis. Never starts a kernel or grants filesystem access.
/// # Safety
/// Nonempty buffers must be readable for their lengths during this call. A
/// callback/context must be valid for synchronous calls on this same thread.
/// Release the returned UTF-8 JSON with readmd_kernel_free.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_import_references(source: *const u8, length: usize,
    cancel: ImportCancel, context: *mut std::ffi::c_void) -> *mut c_char {
    import_reply(cancel, context, || mobile_import_resources::references(unsafe { import_bytes(source, length, mobile_import_resources::MAX_SOURCE)? }))
}

/// Pure validation of the supplied image bytes and UTF-8 display filename.
/// # Safety
/// Buffer, cancellation and ownership requirements match import_references.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_check_import_image(name: *const u8, name_length: usize,
    source: *const u8, length: usize, cancel: ImportCancel, context: *mut std::ffi::c_void) -> *mut c_char {
    import_reply(cancel, context, || mobile_import_resources::check_image(
        unsafe { import_bytes(name, name_length, mobile_import_resources::MAX_NAME)? },
        unsafe { import_bytes(source, length, mobile_import_resources::MAX_IMAGE)? }))
}
/// # Safety
/// pointer is null, or an unfreed JSON value returned by this module's C ABI.
#[no_mangle]
pub unsafe extern "C" fn readmd_kernel_free(pointer: *mut c_char) {
    if !pointer.is_null() { drop(unsafe { CString::from_raw(pointer) }); }
}

#[cfg(test)] mod tests {
    use super::*;
    static LIFECYCLE_TEST: Mutex<()> = Mutex::new(());
    #[test] fn embedded_rust_round_trip_and_lifecycle() {
        let _test = LIFECYCLE_TEST.lock().unwrap();
        let root = tempfile::tempdir().unwrap();
        let assets = root.path().join("assets"); std::fs::create_dir(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "<html><head></head><body>ReadMD</body></html>").unwrap();
        let data = CString::new(root.path().join("data").to_str().unwrap()).unwrap();
        let assets = CString::new(assets.to_str().unwrap()).unwrap();
        let ptr = unsafe { readmd_kernel_start(data.as_ptr(),assets.as_ptr()) };
        let result: serde_json::Value = serde_json::from_str(unsafe {CStr::from_ptr(ptr)}.to_str().unwrap()).unwrap();
        unsafe {readmd_kernel_free(ptr)};
        assert_eq!(result["ok"],true);
        let url=result["url"].as_str().unwrap();
        let response=ureq::get(url).call().unwrap(); assert_eq!(response.status(),200);
        let second=unsafe {readmd_kernel_start(data.as_ptr(),assets.as_ptr())};
        assert!(unsafe {CStr::from_ptr(second)}.to_str().unwrap().contains("kernel_already_started"));
        unsafe {readmd_kernel_free(second)};
        readmd_kernel_stop();
        assert!(ureq::get(url).call().is_err());
        let invalid=unsafe {readmd_kernel_start(std::ptr::null(),assets.as_ptr())};
        assert!(unsafe {CStr::from_ptr(invalid)}.to_str().unwrap().contains("invalid_directory"));
        unsafe {readmd_kernel_free(invalid)};
    }

    #[test]
    fn native_provider_verification_is_bound_to_the_current_embedded_app() {
        let _test = LIFECYCLE_TEST.lock().unwrap();
        let root = tempfile::tempdir().unwrap();
        let assets = root.path().join("assets"); std::fs::create_dir(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "<html><head></head><body>ReadMD</body></html>").unwrap();
        let assets = CString::new(assets.to_str().unwrap()).unwrap();
        let data = CString::new(root.path().join("first-app").to_str().unwrap()).unwrap();
        let started = unsafe { readmd_kernel_start_private(data.as_ptr(), assets.as_ptr()) };
        let session: serde_json::Value = serde_json::from_str(unsafe { CStr::from_ptr(started) }.to_str().unwrap()).unwrap();
        unsafe { readmd_kernel_free(started) };
        assert_eq!(session["ok"], true);
        let app = SERVER.lock().unwrap().as_ref().unwrap().app.clone();
        let file = root.path().join("native-original.md");
        let source = b"old\n"; let target = b"new\n";
        std::fs::write(&file, source).unwrap();
        let file = std::fs::canonicalize(file).unwrap();
        let locator = file.to_str().unwrap();
        let before = match crate::document_operations::observe(&file, 1024).unwrap() {
            crate::document_operations::Observation::Regular(file) => file,
            _ => panic!("regular fixture"),
        };
        let head = app.review.handle(&json!({"action":"open","path":locator,"content":"new\n","disk_content":"old\n",
            "disk_revision":before.fingerprint().revision,"encoding":"utf-8","line_ending":"lf"})).unwrap();
        use sha2::Digest;
        let target_revision = format!("{:x}", sha2::Sha256::digest(target));
        let operation = "provider-native-ffi";
        let request = json!({"action":"prepare_save","document_id":head["document_id"],"generation":head["generation"],
            "review_revision":head["review_revision"],"call_id":"native-ffi","operation_id":operation,
            "target_path":locator,"disk_revision":before.fingerprint().revision,"target_disk_revision":before.fingerprint().revision,
            "expected_disk_revision":target_revision,"content":"new\n","saved_content":"new\n","encoding":"utf-8","line_ending":"lf",
            "edit_steps":[],"restore_projections":[],"history_projections":[],"resource_receipts":[]});
        let gate = crate::document_operations::acquire(&app.paths.data_dir, std::time::Duration::from_secs(3)).unwrap();
        app.review.prepare_provider_save(&request, crate::review::ProviderSavePlan {
            provider_kind:"ios_file_provider".into(), provider_locator:locator.into(),
            source_identity:before.fingerprint().identity.as_str().into(), source_bytes:source.to_vec(), target_bytes:target.to_vec(),
        }).unwrap();
        let id = head["document_id"].as_str().unwrap();
        let permit = app.review.begin_provider_publication(id, operation, locator,
            before.fingerprint().identity.as_str(), &before.fingerprint().revision).unwrap();
        let stage = root.path().join("native-owned-stage");
        std::fs::write(&stage, target).unwrap(); std::fs::rename(stage, &file).unwrap();
        let after = match crate::document_operations::observe(&file, 1024).unwrap() {
            crate::document_operations::Observation::Regular(file) => file,
            _ => panic!("regular published fixture"),
        };
        let receipt = permit.verify_after_coordinator(locator, after.fingerprint().identity.as_str(), after.bytes()).unwrap();
        app.review.finish_provider_save(receipt).unwrap();
        crate::server::remember_authorized_save_verified(&file, after.fingerprint().identity.clone(), target_revision);
        drop(gate);
        let id = CString::new(id).unwrap(); let operation = CString::new(operation).unwrap();
        let path = CString::new(locator).unwrap();
        assert_eq!(unsafe { readmd_kernel_verify_provider_save(id.as_ptr(), operation.as_ptr(), path.as_ptr()) }, 1);
        assert_eq!(unsafe { readmd_kernel_verify_provider_save(std::ptr::null(), operation.as_ptr(), path.as_ptr()) }, 0);
        let invalid_utf8 = [0xff_u8, 0];
        assert_eq!(unsafe { readmd_kernel_verify_provider_save(invalid_utf8.as_ptr().cast(), operation.as_ptr(), path.as_ptr()) }, 0);
        readmd_kernel_stop();
        assert_eq!(unsafe { readmd_kernel_verify_provider_save(id.as_ptr(), operation.as_ptr(), path.as_ptr()) }, 0);
        let second = CString::new(root.path().join("second-app").to_str().unwrap()).unwrap();
        let started = unsafe { readmd_kernel_start_private(second.as_ptr(), assets.as_ptr()) };
        let session: serde_json::Value = serde_json::from_str(unsafe { CStr::from_ptr(started) }.to_str().unwrap()).unwrap();
        unsafe { readmd_kernel_free(started) }; assert_eq!(session["ok"], true);
        assert_eq!(unsafe { readmd_kernel_verify_provider_save(id.as_ptr(), operation.as_ptr(), path.as_ptr()) }, 0);
        assert!(!Path::new(second.to_str().unwrap()).join("review.sqlite3").exists());
        assert_eq!(std::fs::read(&file).unwrap(), target);
        readmd_kernel_stop();
    }
}
