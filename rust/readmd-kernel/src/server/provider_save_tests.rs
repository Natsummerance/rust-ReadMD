//! Real file/review adapter tests. The coordinator is a synchronous test seam;
//! these do not claim native iOS provider or security-scope acceptance.
use super::*;

fn runtime(root: &Path) -> Arc<App> {
    let assets = root.join("app-assets");
    std::fs::create_dir_all(&assets).unwrap();
    Arc::new(App::bootstrap(paths::AppPaths::with_dirs(&root.join("profile"), root, &assets)).unwrap())
}

fn input(app: &Arc<App>, root: &Path, original: &str, encoding: &str) -> (PathBuf, Value) {
    let file = root.join("原件😀.md");
    std::fs::write(&file, crate::text_encoding::encode(original, encoding).unwrap()).unwrap();
    let file = std::fs::canonicalize(file).unwrap();
    let encoded = percent_encoding::utf8_percent_encode(&file.to_string_lossy(), percent_encoding::NON_ALPHANUMERIC).to_string();
    let (status, _) = call_in_process(app, "GET", &format!("/api/file?p={encoded}"), None);
    assert_eq!(status, 200);
    let (status, review) = call_in_process(app, "POST", "/api/review", Some(&json!({"action":"open","path":file})));
    assert_eq!(status, 200, "{review}");
    (file, review)
}

fn proposed(app: &Arc<App>, state: &Value, replacement: &str) -> Value {
    let (status, review) = call_in_process(app, "POST", "/api/review", Some(&json!({
        "action":"propose","document_id":state["document_id"],"generation":state["generation"],
        "review_revision":state["review_revision"],"call_id":uuid::Uuid::new_v4().to_string(),"origin":"ai",
        "edits":[{"from":0,"to":state["content"].as_str().unwrap().encode_utf16().count(),"insert":crate::review_api::normalize(replacement)}]
    })));
    assert_eq!(status, 200, "{review}");
    review
}

fn request(file: &Path, state: &Value, text: &str) -> Value {
    json!({"path":file,"content":text,"encoding":state["encoding"],"provider_operation_id":uuid::Uuid::new_v4().to_string(),
        "review_session":{"document_id":state["document_id"],"generation":state["generation"],
        "review_revision":state["review_revision"],"call_id":uuid::Uuid::new_v4().to_string()}})
}

fn save(app: &Arc<App>, file: &Path, body: &Value) -> ApiResult<Response> {
    save_provider_document(app, file, body, body["content"].as_str().unwrap(), body["encoding"].as_str().unwrap(), None, |operation| operation())
}

fn response(response: Response) -> (u16, Value) {
    (response.status, serde_json::from_slice(&response.body).unwrap())
}

fn prepare_without_publication(app: &Arc<App>, file: &Path, body: &Value) {
    let source = match crate::document_operations::observe(file, provider_write_plan::MAX_BYTES as u64).unwrap() {
        crate::document_operations::Observation::Regular(file) => file,
        _ => panic!("regular fixture original"),
    };
    let plan = provider_write_plan::PreparedWrite::new(source.bytes(), body["content"].as_str().unwrap(),
        body["encoding"].as_str().unwrap(), true).unwrap();
    let gate = crate::document_operations::acquire(&app.paths.data_dir, Duration::from_secs(3)).unwrap();
    crate::review_api::prepare_provider_save(app, body, file, &source, &plan, &gate).unwrap();
}

#[test]
fn prepared_abort_api_keeps_the_draft_and_never_replays_the_old_id_as_a_write() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n");
    let body = request(&file, &state, "draft\n");
    prepare_without_publication(&app, &file, &body);
    let abort = json!({"action":"provider_save_abort_prepared","document_id":state["document_id"],
        "operation_id":body["provider_operation_id"]});
    let (status, aborted) = call_in_process(&app, "POST", "/api/review", Some(&abort));
    assert_eq!(status, 200, "{aborted}");
    assert_eq!(aborted["provider_save"]["phase"], "aborted");
    assert_eq!(aborted["saved"], false);
    assert_eq!(aborted["review"]["content"], state["content"]);
    assert_eq!(aborted["review"]["changes"], state["changes"]);
    assert_eq!(aborted["review"]["disk_revision"], state["disk_revision"]);
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
    let (status, repeated) = response(save_provider_document(&app, &file, &body, "draft\n", "utf-8", None,
        |_| panic!("an aborted operation cannot enter its coordinator again")).unwrap());
    assert_eq!(status, 409); assert_eq!(repeated, aborted);
    // A later explicit user save gets a fresh ID and leaves the old receipt intact.
    let next = request(&file, &aborted["review"], "draft\n");
    assert_eq!(response(save(&app, &file, &next).unwrap()).1["saved"], true);
    assert_eq!(std::fs::read(&file).unwrap(), b"draft\n");
    let (_, repeated) = response(save_provider_document(&app, &file, &body, "draft\n", "utf-8", None,
        |_| panic!("a late old request must not overwrite the newer save")).unwrap());
    assert_eq!(repeated, aborted);
    for action in ["provider_save_status", "provider_save_reconcile", "provider_save_abort_prepared"] {
        let (status, terminal) = call_in_process(&app, "POST", "/api/review", Some(&json!({"action":action,
            "document_id":state["document_id"],"operation_id":body["provider_operation_id"]})));
        assert_eq!(status, 200); assert_eq!(terminal, aborted);
    }
}

#[test]
fn prepared_abort_after_external_atomic_replacement_does_not_grant_the_new_identity() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let authorized = save_authorization(&real_key(&file)).unwrap();
    let state = proposed(&app, &opened, "draft\n");
    let body = request(&file, &state, "draft\n");
    prepare_without_publication(&app, &file, &body);
    let replacement = root.path().join("other-app-private-stage.md");
    std::fs::write(&replacement, b"external replacement\n").unwrap();
    std::fs::rename(&replacement, &file).unwrap();
    assert!(review_authorized_path(file.to_str().unwrap()).is_none());
    let (status, aborted) = call_in_process(&app, "POST", "/api/review", Some(&json!({
        "action":"provider_save_abort_prepared","document_id":state["document_id"],"operation_id":body["provider_operation_id"]})));
    assert_eq!(status, 200, "{aborted}");
    assert_eq!(aborted["provider_save"]["phase"], "aborted");
    assert_eq!(std::fs::read(&file).unwrap(), b"external replacement\n");
    assert_eq!(save_authorization(&real_key(&file)).unwrap().identity, authorized.identity);
    assert!(review_authorized_path(file.to_str().unwrap()).is_none());
    assert!(!aborted.to_string().contains(file.to_str().unwrap()));
    assert_eq!(aborted["review"]["content"], state["content"]);
}

#[test]
fn abort_api_requires_an_existing_prepared_id_and_a_previously_opened_name() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n");
    let body = request(&file, &state, "draft\n");
    let abort = json!({"action":"provider_save_abort_prepared","document_id":state["document_id"],
        "operation_id":body["provider_operation_id"]});
    let (status, missing) = call_in_process(&app, "POST", "/api/review", Some(&abort));
    assert_eq!(status, 404); assert_eq!(missing["error_code"], "provider_save_not_found");
    prepare_without_publication(&app, &file, &body);
    let authorization = save_authorization(&real_key(&file)).unwrap();
    forget_authorized_save(&file);
    let (status, denied) = call_in_process(&app, "POST", "/api/review", Some(&abort));
    assert_eq!(status, 403); assert_eq!(denied["error_code"], "review_not_authorized");
    let id = state["document_id"].as_str().unwrap();
    let operation = body["provider_operation_id"].as_str().unwrap();
    assert_eq!(app.review.provider_save_status(id, operation).unwrap()["provider_save"]["phase"], "prepared");
    remember_authorized_save_verified(&file, authorization.identity, authorization.revision);
    let binding = app.review.provider_save_binding(id, operation).unwrap();
    let permit = app.review.begin_provider_publication(id, operation, &binding.provider_locator,
        &binding.source_identity, &binding.source_revision).unwrap();
    let (status, unknown) = call_in_process(&app, "POST", "/api/review", Some(&abort));
    assert_eq!(status, 200); assert_eq!(unknown["provider_save"]["phase"], "publication_unknown");
    assert_eq!(unknown["saved"], false);
    drop(permit);
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
}

#[test]
fn native_provider_verification_requires_current_identity_raw_bytes_and_prior_access() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8-sig");
    let state = proposed(&app, &opened, "draft\n");
    let body = request(&file, &state, "draft\n");
    let id = state["document_id"].as_str().unwrap();
    let operation = body["provider_operation_id"].as_str().unwrap();
    assert!(!verify_provider_save_for_native(&app, id, operation, &file));
    let (_, saved) = response(save(&app, &file, &body).unwrap());
    assert_eq!(saved["saved"], true);
    let journal = app.review.provider_save_status(id, operation).unwrap();
    assert!(verify_provider_save_for_native(&app, id, operation, &file));
    for (document, attempt) in [("another-document", operation), (id, "another-operation")] {
        assert!(!verify_provider_save_for_native(&app, document, attempt, &file));
    }
    let alias = file.parent().unwrap().join(".").join(file.file_name().unwrap());
    assert!(!verify_provider_save_for_native(&app, id, operation, &alias));
    let authorization = save_authorization(&real_key(&file)).unwrap();
    forget_authorized_save(&file);
    assert!(!verify_provider_save_for_native(&app, id, operation, &file));
    assert!(save_authorization(&real_key(&file)).is_none());
    remember_authorized_save_verified(&file, authorization.identity.clone(), authorization.revision.clone());
    let bytes = std::fs::read(&file).unwrap();
    // Same inode, changed raw bytes (even visually identical text without BOM).
    std::fs::write(&file, b"draft\n").unwrap();
    assert!(!verify_provider_save_for_native(&app, id, operation, &file));
    std::fs::write(&file, &bytes).unwrap();
    assert!(verify_provider_save_for_native(&app, id, operation, &file));
    // Identical bytes in a newly replaced object still are not the saved object.
    let replacement = root.path().join("outside-replacement.md");
    std::fs::write(&replacement, &bytes).unwrap(); std::fs::rename(replacement, &file).unwrap();
    assert!(!verify_provider_save_for_native(&app, id, operation, &file));
    assert_eq!(save_authorization(&real_key(&file)).unwrap().identity, authorization.identity);
    assert_eq!(app.review.provider_save_status(id, operation).unwrap(), journal);
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    std::fs::remove_file(&file).unwrap();
    assert!(!verify_provider_save_for_native(&app, id, operation, &file));
    assert!(!file.exists());
}

#[test]
fn native_provider_verification_does_not_recreate_a_missing_profile_lock() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n");
    let body = request(&file, &state, "draft\n");
    save(&app, &file, &body).unwrap();
    let lock = app.paths.data_dir.join(crate::document_operations::LOCK_FILE_NAME);
    std::fs::remove_file(&lock).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    assert!(!verify_provider_save_for_native(&app, state["document_id"].as_str().unwrap(),
        body["provider_operation_id"].as_str().unwrap(), &file));
    assert!(!lock.exists());
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
}

#[test]
fn final_receipt_preserves_bom_eol_pending_review_and_actual_after_identity() {
    for encoding in ["utf-8-sig", "utf-16-le", "utf-16-be"] {
        let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
        let (file, opened) = input(&app, root.path(), "原句\r\n第二句\r\n", encoding);
        let previous = save_authorization(&real_key(&file)).unwrap();
        let text = "改句😀\r\n第二句\r\n";
        let state = proposed(&app, &opened, text);
        let body = request(&file, &state, text);
        let (status, result) = response(save(&app, &file, &body).unwrap());
        assert_eq!(status, 200, "{result}");
        assert_eq!(result["ok"], true); assert_eq!(result["saved"], true);
        assert_eq!(result["provider_save"]["phase"], "complete");
        assert_eq!(result["provider_save"]["verified"], true);
        assert_eq!(result["provider_save"]["operation_id"], body["provider_operation_id"]);
        assert_eq!(result["saved_content"], text);
        assert_eq!(result["revision"], document_revision(text));
        assert_eq!(result["document_id"], state["document_id"]);
        assert_eq!(result["review"]["content"], crate::review_api::normalize(text));
        assert_eq!(result["review"]["changes"], state["changes"]);
        assert_eq!(result["review"]["changes"][0]["decision"], "pending");
        assert_eq!(std::fs::read(&file).unwrap(), crate::text_encoding::encode(text, encoding).unwrap());
        assert!(private_stages(&app.paths.data_dir).is_empty());
        let actual = save_authorization(&real_key(&file)).unwrap();
        assert_ne!(actual.identity, previous.identity);
        assert!(matches!(crate::document_operations::observe_identity(&file).unwrap(), crate::document_operations::IdentityObservation::Regular(identity) if identity == actual.identity));
        // A status lookup returns the same durable receipt without reading or
        // publishing the document, including its exact original line endings.
        std::fs::remove_file(&file).unwrap();
        let (status, receipt) = call_in_process(&app, "POST", "/api/review", Some(&json!({
            "action":"provider_save_status","document_id":state["document_id"],"operation_id":body["provider_operation_id"]})));
        assert_eq!(status, 200, "{receipt}"); assert_eq!(receipt["saved_content"], text);
        assert!(!receipt.to_string().contains(file.to_str().unwrap()));
    }
}

#[test]
fn rejection_after_successful_accessor_retains_unknown_without_authorization_or_retry() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let previous = save_authorization(&real_key(&file)).unwrap();
    let state = proposed(&app, &opened, "pending draft\n");
    let body = request(&file, &state, "pending draft\n");
    let result = save_provider_document(&app, &file, &body, "pending draft\n", "utf-8", None, |operation| {
        let written = operation()?;
        drop(written);
        Err(ApiError::new(409, "document_operation_unavailable"))
    }).unwrap();
    let (status, result) = response(result);
    assert_eq!(status, 409); assert_eq!(result["ok"], false);
    assert_eq!(result["provider_save"]["phase"], "publication_unknown");
    assert_eq!(result["provider_save"]["retained"], true);
    assert_eq!(result["provider_save"]["can_retry_write"], false);
    assert_eq!(std::fs::read(&file).unwrap(), b"pending draft\n");
    assert_eq!(save_authorization(&real_key(&file)).unwrap().identity, previous.identity);
    let (status, _) = response(save_provider_document(&app, &file, &body, "pending draft\n", "utf-8", None,
        |_| panic!("a repeated unknown operation must only query its durable status")).unwrap());
    assert_eq!(status, 409);
    // A fresh coordinated observation of intended bytes is evidence only.
    let (status, observed) = call_in_process(&app, "POST", "/api/review", Some(&json!({
        "action":"provider_save_reconcile","document_id":state["document_id"],"operation_id":body["provider_operation_id"]})));
    assert_eq!(status, 200, "{observed}"); assert_eq!(observed["saved"], false);
    assert_eq!(observed["provider_save"]["phase"], "publication_unknown");
    assert_eq!(save_authorization(&real_key(&file)).unwrap().identity, previous.identity);
}

#[test]
fn native_refusal_before_accessor_never_prepares_or_changes_the_original() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n"); let body = request(&file, &state, "draft\n");
    let error = save_provider_document(&app, &file, &body, "draft\n", "utf-8", None,
        |_| Err(ApiError::new(409, "document_operation_unavailable"))).err().unwrap();
    assert_eq!(error.code, "document_operation_unavailable");
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
    assert_eq!(app.review.provider_save_status(state["document_id"].as_str().unwrap(), body["provider_operation_id"].as_str().unwrap()).unwrap_err(), "provider_save_not_found");
}

#[test]
fn mixed_encoding_change_and_unproved_resources_are_rejected_before_publication() {
    for (original, text, encoding, expected) in [
        ("a\r\nb\n", "draft\n", "utf-8", "provider_save_mixed_line_endings_unsupported"),
        ("a\n", "draft\n", "utf-8-sig", "provider_save_encoding_change_unsupported"),
        ("![original](local.png)\n", "draft\n", "utf-8", "provider_save_resources_unsupported"),
        ("<img src='local.png'>\n", "draft\n", "utf-8", "provider_save_resources_unsupported"),
    ] {
        let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
        let (file, opened) = input(&app, root.path(), original, "utf-8");
        let state = proposed(&app, &opened, text); let mut body = request(&file, &state, text); body["encoding"] = json!(encoding);
        let before = std::fs::read(&file).unwrap();
        let error = save(&app, &file, &body).err().unwrap();
        assert_eq!(error.code, expected);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(app.review.provider_save_status(state["document_id"].as_str().unwrap(), body["provider_operation_id"].as_str().unwrap()).unwrap_err(), "provider_save_not_found");
        assert!(!std::fs::read_dir(file.parent().unwrap()).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().starts_with(".readmd-")));
    }
}

#[test]
fn same_text_in_a_different_review_cannot_authorize_the_original() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let (status, draft) = call_in_process(&app, "POST", "/api/review", Some(&json!({"action":"open","path":"draft:unrelated-provider","content":"draft\n"})));
    assert_eq!(status, 200);
    let mut body = request(&file, &draft, "draft\n"); body["encoding"] = opened["encoding"].clone();
    let error = save(&app, &file, &body).err().unwrap();
    assert_eq!(error.code, "provider_save_same_path_required");
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
}

fn private_stages(data: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(data).unwrap().flatten().filter(|entry|
        entry.file_name().to_string_lossy().starts_with(".readmd-provider-stage-")).map(|entry| entry.path()).collect()
}

#[test]
fn private_stage_cleans_normally_without_touching_external_placeholders() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, _) = input(&app, root.path(), "original\n", "utf-8");
    let foreign = file.parent().unwrap().join(".readmd-provider-foreign");
    std::fs::write(&foreign, b"foreign occupant").unwrap();
    let report = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let staged = ProviderReplacement::stage(&app.paths.data_dir, &file, b"draft", "private-cleanup", report.clone()).unwrap();
    let private = staged.directory.as_ref().unwrap().path().to_path_buf();
    assert!(private.starts_with(paths::canonicalize_or_clean(&app.paths.data_dir)));
    assert_ne!(staged.payload.parent(), file.parent());
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(&private).unwrap().permissions().mode() & 0o777, 0o700); }
    let ownership: Value = serde_json::from_slice(&std::fs::read(private.join("ownership.json")).unwrap()).unwrap();
    assert_eq!(ownership["operation_id"], "private-cleanup");
    assert!(ownership["payload_identity"].as_str().unwrap().starts_with("readmd-file-v1:"));
    drop(staged);
    assert!(!private.exists()); assert!(!report.load(Ordering::Acquire));
    assert_eq!(std::fs::read(&foreign).unwrap(), b"foreign occupant");
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
}

#[test]
fn simulated_cross_volume_and_private_stage_failure_never_prepare_or_touch_original() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, state) = input(&app, root.path(), "original\n", "utf-8");
    let report = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let error = ProviderReplacement::stage_with_volume_check(&app.paths.data_dir, &file, b"draft", "cross-volume", report.clone(),
        |_, _, _| false).err().unwrap();
    assert_eq!(error.code, "provider_save_cross_volume_unsupported");
    assert!(private_stages(&app.paths.data_dir).is_empty());
    let unavailable = root.path().join("not-a-directory"); std::fs::write(&unavailable, b"foreign").unwrap();
    let error = ProviderReplacement::stage(&unavailable, &file, b"draft", "private-stage-failure", report.clone()).err().unwrap();
    assert_eq!(error.code, "provider_save_atomic_replace_unavailable");
    assert_eq!(std::fs::read(&unavailable).unwrap(), b"foreign");
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
    assert_eq!(app.review.provider_save_status(state["document_id"].as_str().unwrap(), "cross-volume").unwrap_err(), "provider_save_not_found");
    assert_eq!(app.review.provider_save_status(state["document_id"].as_str().unwrap(), "private-stage-failure").unwrap_err(), "provider_save_not_found");
    assert!(!report.load(Ordering::Acquire));
}

#[test]
fn writer_failure_after_barrier_retains_unknown_and_cleans_only_private_stage() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n"); let body = request(&file, &state, "draft\n");
    let (status, result) = response(save_provider_document_using(&app, &file, &body, "draft\n", "utf-8", None,
        |operation| operation(), |replacement, target, permit| {
            assert_eq!(target, file);
            assert_eq!(permit.bytes(), b"draft\n");
            assert!(replacement.payload.starts_with(paths::canonicalize_or_clean(&app.paths.data_dir)));
            drop(replacement);
            Err(ApiError::new(409, "provider_save_recovery_pending"))
        }).unwrap());
    assert_eq!(status, 409); assert_eq!(result["saved"], false);
    assert_eq!(result["provider_save"]["phase"], "publication_unknown");
    assert_eq!(result["provider_save"]["retained"], true);
    assert_eq!(result["provider_save"]["can_retry_write"], false);
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
    assert!(private_stages(&app.paths.data_dir).is_empty());
    let (status, _) = response(save_provider_document(&app, &file, &body, "draft\n", "utf-8", None,
        |_| panic!("writer failure after the barrier may not automatically publish again")).unwrap());
    assert_eq!(status, 409);
}

#[test]
fn actual_rename_failure_preserves_a_foreign_target_directory_and_unknown_journal() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n"); let body = request(&file, &state, "draft\n");
    let moved = file.parent().unwrap().join("external-controlled-original.md");
    let (status, result) = response(save_provider_document_using(&app, &file, &body, "draft\n", "utf-8", None,
        |operation| operation(), |replacement, target, permit| {
            // A controlled outside actor changes the target after the durable
            // barrier. The real rename syscall must fail without replacing it.
            std::fs::rename(target, &moved).unwrap();
            std::fs::create_dir(target).unwrap();
            std::fs::write(target.join("foreign-entry"), b"foreign directory contents").unwrap();
            replacement.publish(target, permit)
        }).unwrap());
    assert_eq!(status, 409); assert_eq!(result["saved"], false);
    assert_eq!(result["provider_save"]["phase"], "publication_unknown");
    assert_eq!(std::fs::read(&moved).unwrap(), b"original\n");
    assert_eq!(std::fs::read(file.join("foreign-entry")).unwrap(), b"foreign directory contents");
    assert!(private_stages(&app.paths.data_dir).is_empty());
}

#[test]
fn unexpected_private_entry_is_retained_with_ownership_and_cleanup_warning() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, opened) = input(&app, root.path(), "original\n", "utf-8");
    let state = proposed(&app, &opened, "draft\n"); let body = request(&file, &state, "draft\n");
    let (status, result) = response(save_provider_document_using(&app, &file, &body, "draft\n", "utf-8", None,
        |operation| operation(), |replacement, target, permit| {
            std::fs::write(replacement.directory.as_ref().unwrap().path().join("unexpected-entry"), b"retain this object").unwrap();
            replacement.publish(target, permit)
        }).unwrap());
    assert_eq!(status, 200); assert_eq!(result["saved"], true);
    assert_eq!(result["provider_staging"]["cleanup_pending"], true);
    let stages = private_stages(&app.paths.data_dir); assert_eq!(stages.len(), 1);
    assert_eq!(std::fs::read(stages[0].join("unexpected-entry")).unwrap(), b"retain this object");
    let record: Value = serde_json::from_slice(&std::fs::read(stages[0].join("ownership.json")).unwrap()).unwrap();
    assert_eq!(record["operation_id"], body["provider_operation_id"]); assert_eq!(record["cleanup_pending"], true);
    assert_eq!(std::fs::read(&file).unwrap(), b"draft\n");
}

#[test]
fn interrupted_private_stage_retains_ownership_without_restart_adoption_or_cleanup() {
    let root = tempfile::tempdir().unwrap(); let app = runtime(root.path());
    let (file, _) = input(&app, root.path(), "original\n", "utf-8");
    let report = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut staged = ProviderReplacement::stage(&app.paths.data_dir, &file, b"draft", "interrupted-private-stage", report).unwrap();
    let directory = staged.directory.take().unwrap(); let private = directory.path().to_path_buf();
    let payload = staged.payload.clone(); let file_handle = staged.file.take();
    // Model process exit without running the owner destructor. The directory
    // and manifest are in app-private storage; restart does not adopt them.
    drop(staged); drop(file_handle); drop(directory); drop(app);
    assert_eq!(std::fs::read(&payload).unwrap(), b"draft");
    let app = runtime(root.path()); drop(app);
    assert_eq!(std::fs::read(&payload).unwrap(), b"draft");
    let record: Value = serde_json::from_slice(&std::fs::read(private.join("ownership.json")).unwrap()).unwrap();
    assert_eq!(record["operation_id"], "interrupted-private-stage");
    assert_eq!(std::fs::read(&file).unwrap(), b"original\n");
}
