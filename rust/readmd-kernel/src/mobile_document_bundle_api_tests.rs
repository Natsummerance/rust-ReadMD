use super::*;
use crate::server::{call_in_process, dispatch_at_port, remember_authorized_save_verified};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    sync::{
        atomic::{AtomicBool, Ordering},
        MutexGuard,
    },
};

static TESTS: Mutex<()> = Mutex::new(());
// A real synthetic 2x2 PNG, also used by the native import fixture suite.
const PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\x00\x02\x08\x06\x00\x00\x00\x72\xb6\x0d\x24\x00\x00\x00\x10\x49\x44\x41\x54\x78\x5e\x63\x50\x4a\x5b\xf5\x9f\x01\x19\x00\x00\x20\x9c\x02\x32\xce\x2c\xac\x18\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
const SNAPSHOT: &str = "a17466e4-2ba7-4a4a-9bc3-0256d9e13872";
struct Fixture {
    _serial: MutexGuard<'static, ()>,
    _root: tempfile::TempDir,
    app: Arc<App>,
    source: PathBuf,
    image: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let serial = TESTS.lock().unwrap_or_else(|failure| failure.into_inner());
        let temporary = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(temporary.path()).unwrap();
        let workspace = root.join("workspace");
        fs::create_dir_all(workspace.join("bundle/docs")).unwrap();
        fs::create_dir_all(workspace.join("bundle/images")).unwrap();
        let assets = root.join("assets");
        fs::create_dir(&assets).unwrap();
        let app = Arc::new(
            App::bootstrap(crate::paths::AppPaths::with_dirs(
                &root.join("profile"),
                &workspace,
                &assets,
            ))
            .unwrap(),
        );
        let source = workspace.join("bundle/docs/Note.md");
        let image = workspace.join("bundle/images/a.png");
        fs::write(
            &source,
            crate::text_encoding::encode("prior disk\r\n", "utf-8-sig").unwrap(),
        )
        .unwrap();
        fs::write(&image, PNG).unwrap();
        Self {
            _serial: serial,
            _root: temporary,
            app,
            source,
            image,
        }
    }
    fn open(&self) -> Value {
        let path = percent_encoding::utf8_percent_encode(
            self.source.to_str().unwrap(),
            percent_encoding::NON_ALPHANUMERIC,
        );
        let (status, result) =
            call_in_process(&self.app, "GET", &format!("/api/file?p={path}"), None);
        assert_eq!(status, 200, "{result}");
        let authorization = save_authorization(&real_key(&self.source)).unwrap();
        assert_eq!(
            authorization.raw_fingerprint.as_ref().unwrap().revision,
            result["disk_revision"]
        );
        result
    }
    fn request(&self, text: &str, encoding: &str) -> Request {
        Request {
            method: "POST".into(),
            path: "/api/document/bundle-copy".into(),
            query: Default::default(),
            headers: std::collections::HashMap::from([
                ("host".into(), "127.0.0.1".into()),
                ("origin".into(), "http://127.0.0.1".into()),
                ("x-readmd-app-token".into(), self.app.app_token.clone()),
                ("x-readmd-token".into(), self.app.app_token.clone()),
                ("content-type".into(), "application/octet-stream".into()),
                ("x-readmd-copy-encoding".into(), encoding.into()),
                (
                    "x-readmd-copy-revision".into(),
                    crate::document_transaction::revision(text),
                ),
                (
                    "x-readmd-copy-line-ending".into(),
                    crate::document_copy::line_ending(text).into(),
                ),
                ("x-readmd-bundle-snapshot-id".into(), SNAPSHOT.into()),
                (
                    "x-readmd-bundle-source-path-b64".into(),
                    URL_SAFE_NO_PAD.encode(self.source.to_str().unwrap().as_bytes()),
                ),
            ]),
            body: text.as_bytes().to_vec(),
        }
    }
    fn call(&self, request: &Request) -> (u16, Value) {
        let response = self.response(request);
        (
            response.status,
            serde_json::from_slice(&response.body).unwrap_or(Value::Null),
        )
    }
    fn response(&self, request: &Request) -> Response {
        // Other host tests may briefly hold the shared save gate. Read-only busy
        // requests own no mutation or journal receipt and can be retried safely.
        let mut result = dispatch_at_port(&self.app, request, 0);
        for _ in 0..300 {
            if serde_json::from_slice::<Value>(&result.body).unwrap_or(Value::Null)["error_code"]
                != "document_bundle_busy"
            {
                return result;
            }
            std::thread::sleep(Duration::from_millis(10));
            result = dispatch_at_port(&self.app, request, 0);
        }
        result
    }
    fn unchanged(&self) {
        assert_eq!(
            fs::read(&self.source).unwrap(),
            crate::text_encoding::encode("prior disk\r\n", "utf-8-sig").unwrap()
        );
        assert_eq!(fs::read(&self.image).unwrap(), PNG);
    }
}
fn once(app: &Arc<App>, request: &Request) -> (u16, Value) {
    let response = dispatch_at_port(app, request, 0);
    (
        response.status,
        serde_json::from_slice(&response.body).unwrap_or(Value::Null),
    )
}
fn archive(result: &Value) -> std::collections::BTreeMap<String, Vec<u8>> {
    let bytes = STANDARD
        .decode(result["bytes_base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(bytes.len(), result["size"].as_u64().unwrap() as usize);
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), result["sha256"]);
    let (members, central) = crate::office_package::directory(
        &bytes,
        bundle::MAX_BUNDLE_BYTES,
        bundle::MAX_IMAGES + 2,
        &|| Ok(()),
    )
    .unwrap();
    members
        .into_iter()
        .map(|member| {
            let bytes = crate::office_package::part(
                &bytes,
                &member,
                central,
                bundle::MAX_BUNDLE_BYTES,
                &|| Ok(()),
            )
            .unwrap();
            (member.name, bytes)
        })
        .collect()
}

// Opt-in, fresh evidence for production JavaScript/native-copy consumers. This
// never changes a response or creates an artifact unless the runner explicitly
// provides an existing dedicated directory inside this worktree's QA area.
fn export_qa_fixture(
    fixture: &Fixture,
    request: &Request,
    response: &Response,
    before: &Value,
    after: &Value,
) {
    let Some(directory) = std::env::var_os("READMD_BUNDLE_COPY_QA_DIR") else {
        return;
    };
    let directory = PathBuf::from(directory);
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let qa_root = dunce::canonicalize(workspace.join(".readmd-local")).unwrap();
    let actual = dunce::canonicalize(&directory).unwrap();
    assert!(
        directory.is_absolute()
            && actual == directory
            && actual.starts_with(&qa_root)
            && actual != qa_root,
        "QA output must be an existing dedicated canonical worktree directory"
    );
    let write = |name: &str, bytes: &[u8]| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(directory.join(name)).unwrap();
        file.write_all(bytes).unwrap();
        file.sync_all().unwrap();
    };
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let body: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(before, after);
    let zip = STANDARD
        .decode(body["bytes_base64"].as_str().unwrap())
        .unwrap();
    let entries = archive(&body);
    let headers = request
        .headers
        .iter()
        .filter(|(name, _)| {
            name.as_str() == "content-type"
                || name.starts_with("x-readmd-copy-")
                || name.starts_with("x-readmd-bundle-")
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let response_headers = response
        .headers
        .iter()
        .filter(|(name, _)| {
            ![
                "set-cookie",
                "authorization",
                "x-readmd-app-token",
                "x-readmd-token",
            ]
            .contains(&name.to_ascii_lowercase().as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    let source = fs::read(&fixture.source).unwrap();
    let image = fs::read(&fixture.image).unwrap();
    assert_eq!(
        entries["docs/Note.md"],
        crate::text_encoding::encode(std::str::from_utf8(&request.body).unwrap(), "utf-8-sig")
            .unwrap()
    );
    assert_eq!(entries["images/a.png"], image);
    let source_files: [(&str, &[u8]); 6] = [
        ("server.rs", include_bytes!("server.rs")),
        (
            "mobile_document_bundle_api.rs",
            include_bytes!("mobile_document_bundle_api.rs"),
        ),
        (
            "mobile_document_bundle_api_tests.rs",
            include_bytes!("mobile_document_bundle_api_tests.rs"),
        ),
        (
            "mobile_document_bundle.rs",
            include_bytes!("mobile_document_bundle.rs"),
        ),
        ("document_copy.rs", include_bytes!("document_copy.rs")),
        ("lib.rs", include_bytes!("lib.rs")),
    ];
    let source_sha256 = source_files
        .into_iter()
        .map(|(path, bytes)| (path, hash(bytes)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let expected_files = entries.iter().map(|(path,bytes)|json!({"path":path,"bytes_base64":STANDARD.encode(bytes),"size":bytes.len(),"sha256":hash(bytes)})).collect::<Vec<_>>();
    let proof = json!({"schema":1,"transport":"in-process-routed-request-response","network_http":false,
        "generated_at_unix_ms":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis(),
        "snapshot_id":SNAPSHOT,"request":{"method":request.method,"path":request.path,"headers":headers,"body_base64":STANDARD.encode(&request.body)},
        "response":{"status":response.status,"headers":response_headers,"body":body,"body_base64":STANDARD.encode(&response.body)},
        "source":{"path":fixture.source,"bytes_base64":STANDARD.encode(&source),"sha256":hash(&source)},
        "images":[{"path":"images/a.png","bytes_base64":STANDARD.encode(&image),"sha256":hash(&image)}],
        "expected_files":expected_files,"review":{"before":before,"after":after,
            "before_sha256":hash(&serde_json::to_vec(before).unwrap()),"after_sha256":hash(&serde_json::to_vec(after).unwrap())},
        "draft":{"name":"Note.md","encoding":"utf-8-sig","is_dirty":true,"visible_text":std::str::from_utf8(&request.body).unwrap(),
            "original":crate::text_encoding::detect_and_decode(&source).0,"review_prepared":false,
            "description":"Synthetic caller-owned visible text includes an unsynced edit and pending AI review; copying accepts neither."},
        "history":[],"boundaries":["TCP transport not exercised","history persistence not exercised","no native picker or device"],
        "source_sha256":source_sha256});
    write("request-body.utf8", &request.body);
    write("response-body.json", &response.body);
    write("source-disk.bin", &source);
    write("image.png", &image);
    write("bundle.zip", &zip);
    write(
        "review-before.json",
        &serde_json::to_vec_pretty(before).unwrap(),
    );
    write(
        "review-after.json",
        &serde_json::to_vec_pretty(after).unwrap(),
    );
    write("fixture.json", &serde_json::to_vec_pretty(&proof).unwrap());
}

#[test]
fn opened_raw_source_and_unsynced_frozen_text_produce_an_exact_native_copy_artifact() {
    let fixture = Fixture::new();
    fixture.open();
    let text = "可见草稿\r\n![x](../images/a.png)\r\n";
    for encoding in ["utf-8-sig", "utf-16-le", "utf-16-be", "gb18030"] {
        let (status, result) = fixture.call(&fixture.request(text, encoding));
        assert_eq!(status, 200, "{result}");
        assert_eq!(result["snapshot_id"], SNAPSHOT);
        assert_eq!(result["format"], "markdown-bundle");
        assert_eq!(result["mime"], "application/zip");
        assert_eq!(result["mode"], "artifact");
        assert_eq!(result["transfer_encoding"], "base64");
        assert_eq!(result["encoding"], encoding);
        assert_eq!(result["line_ending"], "crlf");
        assert_eq!(
            result["text_revision"],
            crate::document_transaction::revision(text)
        );
        assert_eq!(result["image_count"], 1);
        assert_eq!(result["artifact_only"], true);
        assert_eq!(result["exported_copy"], true);
        assert!(result.get("saved").is_none() && result.get("review").is_none());
        let entries = archive(&result);
        assert_eq!(
            entries["docs/Note.md"],
            crate::text_encoding::encode(text, encoding).unwrap()
        );
        assert_eq!(entries["images/a.png"], PNG);
        assert_eq!(result["entries"].as_array().unwrap().len(), 2);
        assert_eq!(
            result["manifest_sha256"],
            format!("{:x}", Sha256::digest(&entries["readmd-bundle.json"]))
        );
        assert!(!result
            .to_string()
            .contains(fixture.source.to_str().unwrap()));
    }
    assert!(!fixture.app.paths.data_dir.join("review.sqlite3").exists());
    assert!(!fixture.app.paths.data_dir.join("export-snapshots").exists());
    fixture.unchanged();
}

#[test]
fn app_token_same_origin_and_exact_open_authorization_are_all_required() {
    let fixture = Fixture::new();
    let mut request = fixture.request("![x](../images/a.png)", "utf-8");
    let (status, result) = fixture.call(&request);
    assert_eq!(status, 403);
    assert_eq!(result["error_code"], "document_bundle_not_authorized");
    fixture.open();
    request.headers.remove("x-readmd-app-token");
    assert_eq!(once(&fixture.app, &request).0, 403);
    request
        .headers
        .insert("x-readmd-app-token".into(), fixture.app.app_token.clone());
    request
        .headers
        .insert("origin".into(), "https://untrusted.invalid".into());
    assert_eq!(once(&fixture.app, &request).0, 403);
    request
        .headers
        .insert("origin".into(), "http://127.0.0.1".into());
    request.path.push('/');
    request.headers.remove("x-readmd-app-token");
    assert_eq!(
        once(&fixture.app, &request).0,
        403,
        "trailing-slash alias remains app-token protected"
    );
    fixture.unchanged();
}

#[test]
fn a_file_open_does_not_authorize_its_parent_or_sibling_images() {
    let mut fixture = Fixture::new();
    let outside = fixture.app.paths.data_dir.join("outside");
    fs::create_dir(&outside).unwrap();
    fixture.source = outside.join("Note.md");
    fixture.image = outside.join("a.png");
    fs::write(&fixture.source, b"body").unwrap();
    fs::write(&fixture.image, PNG).unwrap();
    fixture.open();
    let (status, result) = fixture.call(&fixture.request("![x](a.png)", "utf-8"));
    assert_eq!(status, 403);
    assert_eq!(result["error_code"], "document_bundle_not_authorized");
    assert_eq!(fs::read(&fixture.image).unwrap(), PNG);
    assert_eq!(fs::read(&fixture.source).unwrap(), b"body");
}

#[test]
fn unchanged_decoded_text_does_not_hide_a_bom_or_encoding_only_disk_change() {
    let fixture = Fixture::new();
    for changed_encoding in ["utf-8", "utf-16-le", "utf-16-be"] {
        fs::write(
            &fixture.source,
            crate::text_encoding::encode("prior disk\r\n", "utf-8-sig").unwrap(),
        )
        .unwrap();
        fixture.open();
        let before = save_authorization(&real_key(&fixture.source)).unwrap();
        fs::write(
            &fixture.source,
            crate::text_encoding::encode("prior disk\r\n", changed_encoding).unwrap(),
        )
        .unwrap();
        let (status, result) = fixture.call(&fixture.request("visible draft", "utf-8-sig"));
        assert_eq!(status, 409);
        assert_eq!(result["error_code"], "document_bundle_source_changed");
        assert!(
            save_authorization(&real_key(&fixture.source)).as_ref() == Some(&before),
            "copy must not refresh a stale disk grant"
        );
        assert_eq!(
            fs::read(&fixture.source).unwrap(),
            crate::text_encoding::encode("prior disk\r\n", changed_encoding).unwrap()
        );
    }
}

#[test]
fn atomic_same_content_replacement_does_not_rebind_the_opened_identity() {
    let fixture = Fixture::new();
    fixture.open();
    let replacement = fixture.source.with_file_name("external-stage");
    fs::write(&replacement, fs::read(&fixture.source).unwrap()).unwrap();
    fs::rename(&replacement, &fixture.source).unwrap();
    let (status, result) = fixture.call(&fixture.request("visible draft", "utf-8"));
    assert_eq!(status, 409);
    assert_eq!(result["error_code"], "document_bundle_source_changed");
    fixture.unchanged();
}

#[test]
fn legacy_remember_updates_or_clears_the_raw_proof_without_breaking_existing_grants() {
    let fixture = Fixture::new();
    fixture.open();
    let initial = save_authorization(&real_key(&fixture.source)).unwrap();
    remember_authorized_save_verified(
        &fixture.source,
        initial.identity.clone(),
        initial.revision.clone(),
    );
    assert!(save_authorization(&real_key(&fixture.source))
        .unwrap()
        .raw_fingerprint
        .is_some());
    remember_authorized_save_verified(
        &fixture.source,
        initial.identity.clone(),
        "stale revision".into(),
    );
    let stale = save_authorization(&real_key(&fixture.source)).unwrap();
    assert!(stale.identity == initial.identity);
    assert_eq!(stale.revision, "stale revision");
    assert!(
        stale.raw_fingerprint.is_none(),
        "a later legacy registration never inherits an old raw proof"
    );
    assert_eq!(
        fixture.call(&fixture.request("draft", "utf-8")).1["error_code"],
        "document_bundle_source_changed"
    );
    remember_authorized_save_verified(
        &fixture.source,
        initial.identity.clone(),
        initial.revision.clone(),
    );
    #[cfg(unix)]
    {
        let alias = fixture.source.with_file_name("alias.md");
        fs::hard_link(&fixture.source, &alias).unwrap();
        remember_authorized_save_verified(
            &fixture.source,
            initial.identity.clone(),
            initial.revision.clone(),
        );
        let linked = save_authorization(&real_key(&fixture.source)).unwrap();
        assert!(linked.identity == initial.identity);
        assert_eq!(linked.revision, initial.revision);
        assert!(
            linked.raw_fingerprint.is_none(),
            "legacy multi-link authority survives but cannot enable strict ZIP reads"
        );
        fs::remove_file(alias).unwrap();
    }
    fixture.unchanged();
}

#[cfg(unix)]
#[test]
fn an_authorized_target_does_not_allow_a_leaf_alias_to_change_the_visible_image_base() {
    let fixture = Fixture::new();
    fixture.open();
    let target_image = fixture.source.parent().unwrap().join("a.png");
    let target_bytes = [PNG, b"target image"].concat();
    fs::write(&target_image, &target_bytes).unwrap();
    let alias_dir = fixture.app.paths.workspace.join("alias");
    fs::create_dir(&alias_dir).unwrap();
    let alias = alias_dir.join("Note.md");
    std::os::unix::fs::symlink(&fixture.source, &alias).unwrap();
    let alias_image = alias_dir.join("a.png");
    let alias_bytes = [PNG, b"different visible image"].concat();
    fs::write(&alias_image, &alias_bytes).unwrap();
    let mut request = fixture.request("![x](a.png)", "utf-8");
    request.headers.insert(
        "x-readmd-bundle-source-path-b64".into(),
        URL_SAFE_NO_PAD.encode(alias.to_str().unwrap()),
    );
    let (status, result) = fixture.call(&request);
    assert_eq!(status, 403);
    assert_eq!(result["error_code"], "document_bundle_not_authorized");
    assert!(result.get("bytes_base64").is_none());
    assert_eq!(fs::read(&target_image).unwrap(), target_bytes);
    assert_eq!(fs::read(&alias_image).unwrap(), alias_bytes);
    assert_eq!(fs::read_link(alias).unwrap(), fixture.source);
    let (status, result) = fixture.call(&fixture.request("![x](a.png)", "utf-8"));
    assert_eq!(status, 200, "{result}");
    assert_eq!(archive(&result)["a.png"], target_bytes);
    fixture.unchanged();
}

#[cfg(unix)]
#[test]
fn a_root_prefix_alias_keeps_layout_but_an_internal_parent_alias_is_rejected() {
    let fixture = Fixture::new();
    fixture.open();
    // Model /var -> /private/var with an alias of the whole existing root;
    // no actual system directory or grant is created by this synthetic test.
    let root_alias = fixture.app.paths.assets_dir.join("system-prefix");
    std::os::unix::fs::symlink(&fixture.app.paths.workspace, &root_alias).unwrap();
    let mut request = fixture.request("![x](../images/a.png)", "utf-8");
    request.headers.insert(
        "x-readmd-bundle-source-path-b64".into(),
        URL_SAFE_NO_PAD.encode(root_alias.join("bundle/docs/Note.md").to_str().unwrap()),
    );
    let (status, result) = fixture.call(&request);
    assert_eq!(status, 200, "{result}");
    assert_eq!(archive(&result)["images/a.png"], PNG);
    let internal = fixture.app.paths.workspace.join("inside-alias");
    std::os::unix::fs::symlink(fixture.source.parent().unwrap(), &internal).unwrap();
    request.headers.insert(
        "x-readmd-bundle-source-path-b64".into(),
        URL_SAFE_NO_PAD.encode(internal.join("Note.md").to_str().unwrap()),
    );
    let (status, result) = fixture.call(&request);
    assert_eq!(status, 403);
    assert_eq!(result["error_code"], "document_bundle_not_authorized");
    fixture.unchanged();
}

#[test]
fn ordinary_save_can_be_followed_by_zip_without_reopening_the_document() {
    let fixture = Fixture::new();
    let opened = fixture.open();
    let text = "saved now\r\n![x](../images/a.png)\r\n";
    let (status, saved) = call_in_process(
        &fixture.app,
        "POST",
        "/api/save",
        Some(&json!({"path":fixture.source,
        "content":text,"encoding":"utf-16-le","expected_revision":opened["revision"]})),
    );
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["ok"], true);
    let (status, copy) = fixture.call(&fixture.request(text, "utf-16-le"));
    assert_eq!(status, 200, "{copy}");
    assert_eq!(
        archive(&copy)["docs/Note.md"],
        fs::read(&fixture.source).unwrap()
    );
    assert_eq!(fs::read(&fixture.image).unwrap(), PNG);
}

#[test]
fn pending_review_and_newer_unsynced_editor_text_are_retained_without_implicit_consent() {
    let fixture = Fixture::new();
    fixture.open();
    let (_, opened) = call_in_process(
        &fixture.app,
        "POST",
        "/api/review",
        Some(&json!({"action":"open","path":fixture.source})),
    );
    let (_, proposed) = call_in_process(
        &fixture.app,
        "POST",
        "/api/review",
        Some(&json!({"action":"propose",
        "document_id":opened["document_id"],"generation":opened["generation"],"review_revision":opened["review_revision"],
        "call_id":"bundle-pending-copy","origin":"ai","edits":[{"from":0,"to":5,"insert":"AI"}]})),
    );
    assert_eq!(proposed["changes"][0]["decision"], "pending", "{proposed}");
    let read = json!({"action":"read","document_id":opened["document_id"]});
    let (_, before) = call_in_process(&fixture.app, "POST", "/api/review", Some(&read));
    let text = "AI plus latest visible unsynced typing\r\n![x](../images/a.png)\r\n";
    let request = fixture.request(text, "utf-8-sig");
    let response = fixture.response(&request);
    let copy: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(response.status, 200, "{copy}");
    assert_eq!(
        archive(&copy)["docs/Note.md"],
        crate::text_encoding::encode(text, "utf-8-sig").unwrap()
    );
    let (_, after) = call_in_process(&fixture.app, "POST", "/api/review", Some(&read));
    assert_eq!(before, after);
    fixture.unchanged();
    export_qa_fixture(&fixture, &request, &response, &before, &after);
}

#[test]
fn raw_headers_cannot_forge_grants_metadata_or_review_actions() {
    let fixture = Fixture::new();
    fixture.open();
    for case in [
        "utf8",
        "json",
        "revision",
        "ending",
        "uuid",
        "path64",
        "path-length",
        "relative",
        "identity",
        "root",
        "review",
        "format",
    ] {
        let mut request = fixture.request("draft\r\n", "utf-8");
        match case {
            "utf8" => request.body = vec![0xff],
            "json" => {
                request
                    .headers
                    .insert("content-type".into(), "application/json".into());
            }
            "revision" => {
                request
                    .headers
                    .insert("x-readmd-copy-revision".into(), "0".repeat(64));
            }
            "ending" => {
                request
                    .headers
                    .insert("x-readmd-copy-line-ending".into(), "lf".into());
            }
            "uuid" => {
                request
                    .headers
                    .insert("x-readmd-bundle-snapshot-id".into(), "not-a-uuid".into());
            }
            "path64" => {
                request
                    .headers
                    .insert("x-readmd-bundle-source-path-b64".into(), "!".into());
            }
            "path-length" => {
                request.headers.insert(
                    "x-readmd-bundle-source-path-b64".into(),
                    URL_SAFE_NO_PAD.encode(vec![b'a'; 4097]),
                );
            }
            "relative" => {
                request.headers.insert(
                    "x-readmd-bundle-source-path-b64".into(),
                    URL_SAFE_NO_PAD.encode(b"Note.md"),
                );
            }
            "format" => {
                request
                    .headers
                    .insert("x-readmd-copy-format".into(), "markdown".into());
            }
            field => {
                request
                    .headers
                    .insert(format!("x-readmd-bundle-{field}"), "forged".into());
            }
        }
        let (status, result) = fixture.call(&request);
        assert_eq!(status, 422, "{case}: {result}");
        assert_eq!(
            result["error_code"], "document_bundle_invalid",
            "{case}: {result}"
        );
    }
    fixture.unchanged();
    assert!(!fixture.app.paths.data_dir.join("review.sqlite3").exists());
}

#[test]
fn resource_loss_budget_and_unrepresentable_encoding_never_return_a_partial_zip() {
    let fixture = Fixture::new();
    fixture.open();
    for (text, encoding, code, status) in [
        (
            "![x](../images/missing.png)",
            "utf-8",
            "document_bundle_resource_missing",
            409,
        ),
        (
            "![x](https://remote.invalid/a.png)",
            "utf-8",
            "document_bundle_unsupported_reference",
            422,
        ),
        ("😀", "gbk", "document_bundle_encoding", 422),
    ] {
        let (actual, result) = fixture.call(&fixture.request(text, encoding));
        assert_eq!(actual, status, "{result}");
        assert_eq!(result["error_code"], code);
        assert!(result.get("bytes_base64").is_none());
    }
    let mut request = fixture.request("body", "utf-8");
    request.body = vec![b'a'; bundle::MAX_BUNDLE_BYTES + 1];
    let (status, result) = fixture.call(&request);
    assert_eq!(status, 413);
    assert_eq!(result["error_code"], "document_bundle_budget");
    fixture.unchanged();
}

#[cfg(unix)]
#[test]
fn a_symlink_resource_cannot_read_outside_the_authorized_workspace() {
    let fixture = Fixture::new();
    fixture.open();
    let external = fixture.app.paths.data_dir.join("external.png");
    fs::write(&external, PNG).unwrap();
    fs::remove_file(&fixture.image).unwrap();
    std::os::unix::fs::symlink(&external, &fixture.image).unwrap();
    let (status, result) = fixture.call(&fixture.request("![x](../images/a.png)", "utf-8"));
    assert_eq!(status, 403);
    assert_eq!(result["error_code"], "document_bundle_not_authorized");
    assert_eq!(fs::read(external).unwrap(), PNG);
}

#[test]
fn cancellation_releases_frozen_bytes_and_gates_without_touching_sources() {
    let fixture = Fixture::new();
    fixture.open();
    let request = fixture.request("![x](../images/a.png)", "utf-8");
    let (status, result) = crate::speech::with_cancel(Arc::new(|| true), || fixture.call(&request));
    assert_eq!(status, 422);
    assert_eq!(result["error_code"], "cancelled");
    let frozen = freeze_authorized(&fixture.app, &input(&fixture.app, &request).unwrap()).unwrap();
    let stopped = Arc::new(AtomicBool::new(true));
    let cancelled = stopped.clone();
    let failure =
        crate::speech::with_cancel(Arc::new(move || cancelled.load(Ordering::SeqCst)), || {
            artifact_response(&frozen, SNAPSHOT)
        })
        .err()
        .unwrap();
    assert_eq!(failure.code, "cancelled");
    stopped.store(false, Ordering::SeqCst);
    assert_eq!(
        fixture.call(&request).0,
        200,
        "a cancelled read does not reserve the document or packaging gate"
    );
    fixture.unchanged();
}

#[test]
fn packaging_and_save_gate_contention_fail_without_queuing_or_writing() {
    let fixture = Fixture::new();
    fixture.open();
    let request = fixture.request("![x](../images/a.png)", "utf-8");
    let packaging = PACKAGING.lock().unwrap();
    assert_eq!(
        once(&fixture.app, &request).1["error_code"],
        "document_bundle_busy"
    );
    drop(packaging);
    let save = crate::document_history::SAVE_LOCK
        .lock()
        .unwrap_or_else(|failure| failure.into_inner());
    assert_eq!(
        once(&fixture.app, &request).1["error_code"],
        "document_bundle_busy"
    );
    drop(save);
    assert_eq!(fixture.call(&request).0, 200);
    fixture.unchanged();
}
