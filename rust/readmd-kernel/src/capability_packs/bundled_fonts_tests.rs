use super::*;

fn enabled_test<T>(work: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_ENABLED.with(|value| value.set(self.0));
        }
    }
    let _restore = Restore(TEST_ENABLED.with(|value| value.replace(true)));
    work()
}
struct Fixture {
    _temporary: tempfile::TempDir,
    root: PathBuf,
    assets: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let assets = root.join("assets");
        fs::create_dir_all(assets.join("capabilities")).unwrap();
        fs::write(
            assets.join("capabilities/fonts-2026.10.10-universal.lock.json"),
            include_bytes!("../../../../assets/capabilities/fonts-2026.10.10-universal.lock.json"),
        )
        .unwrap();
        fs::write(
            assets.join("capabilities/catalog.json"),
            include_bytes!("../../../../assets/capabilities/catalog.json"),
        )
        .unwrap();
        Self {
            _temporary: temporary,
            root,
            assets,
        }
    }
    fn directory(&self) -> PathBuf {
        self.assets
            .join("publication-fonts")
            .join(crate::publication_fonts::VERSION)
    }
    fn create_directory(&self) -> PathBuf {
        let directory = self.directory();
        fs::create_dir_all(&directory).unwrap();
        directory
    }
    fn lock(&self) -> Value {
        resource_lock(&self.assets, "fonts").unwrap()
    }
    fn app(&self) -> Arc<App> {
        let workspace = self.root.join("documents");
        fs::create_dir(&workspace).unwrap();
        Arc::new(
            App::bootstrap(crate::paths::AppPaths::with_dirs(
                &self.root.join("profile"),
                &workspace,
                &self.assets,
            ))
            .unwrap(),
        )
    }
}

#[test]
fn mobile_bundle_is_not_a_desktop_or_other_runtime_fallback() {
    let fixture = Fixture::new();
    fixture.create_directory();
    if !cfg!(any(target_os = "ios", target_os = "android")) {
        assert!(directory(&fixture.assets, "fonts").unwrap().is_none());
    }
    enabled_test(|| assert!(directory(&fixture.assets, "typst").unwrap().is_none()));
}
#[test]
fn missing_bundle_has_no_new_write_or_install_authority() {
    let fixture = Fixture::new();
    enabled_test(|| {
        assert!(directory(&fixture.assets, "fonts").unwrap().is_none());
        assert!(!fixture.assets.join("publication-fonts").exists());
        crate::capability_process::without_managed_mutations(|| {
            assert!(crate::capability_process::require_managed_mutation().is_err());
        });
    });
}
#[test]
fn half_built_or_receipt_only_bundle_cannot_claim_readiness() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.assets.join("publication-fonts")).unwrap();
    enabled_test(|| assert!(directory(&fixture.assets, "fonts").is_err()));
    let directory = fixture.create_directory();
    fs::write(
        fixture.assets.join("publication-fonts.receipt.json"),
        b"{\"ready\":true}",
    )
    .unwrap();
    assert!(validate(&directory, &fixture.lock(), &|| Ok(())).is_err());
}
#[test]
fn unknown_files_and_nested_trees_are_refused_and_retained() {
    let fixture = Fixture::new();
    let directory = fixture.create_directory();
    let sentinel = directory.join("user-note");
    fs::write(&sentinel, b"keep this synthetic unknown file").unwrap();
    assert!(validate(&directory, &fixture.lock(), &|| Ok(())).is_err());
    assert_eq!(
        fs::read(&sentinel).unwrap(),
        b"keep this synthetic unknown file"
    );
    fs::create_dir(directory.join("unexpected")).unwrap();
    assert!(validate(&directory, &fixture.lock(), &|| Ok(())).is_err());
    assert!(directory.join("unexpected").is_dir());
}
#[cfg(unix)]
#[test]
fn redirected_resource_parent_or_leaf_cannot_be_a_bundle() {
    let fixture = Fixture::new();
    let elsewhere = fixture.root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, fixture.assets.join("publication-fonts")).unwrap();
    enabled_test(|| assert!(directory(&fixture.assets, "fonts").is_err()));
    fs::remove_file(fixture.assets.join("publication-fonts")).unwrap();
    let directory = fixture.create_directory();
    std::os::unix::fs::symlink(&elsewhere, directory.join("fonts")).unwrap();
    assert!(validate(&directory, &fixture.lock(), &|| Ok(())).is_err());
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}
#[test]
fn cancellation_precedes_resource_walk_and_is_not_reported_as_missing_fonts() {
    let fixture = Fixture::new();
    let result = validate(&fixture.directory(), &fixture.lock(), &|| {
        Err(ApiError::new(422, "cancelled"))
    });
    assert_eq!(
        result.err().expect("cancelled before resource reads").code,
        "cancelled"
    );
    assert!(!fixture.directory().exists());
}
#[test]
fn a_manifest_cannot_expand_the_fixed_mobile_font_inventory_or_budget() {
    let fixture = Fixture::new();
    let directory = fixture.create_directory();
    for case in [
        "other_id",
        "other_version",
        "other_file",
        "executable",
        "too_large",
    ] {
        let mut lock = fixture.lock();
        match case {
            "other_id" => lock["id"] = json!("node"),
            "other_version" => lock["version"] = json!("other"),
            "other_file" => lock["files"][0]["path"] = json!("extra/runtime.ttf"),
            "executable" => lock["files"][0]["executable"] = json!(true),
            "too_large" => lock["files"][0]["size"] = json!(16 * 1024 * 1024 + 1),
            _ => unreachable!(),
        }
        assert!(validate(&directory, &lock, &|| Ok(())).is_err(), "{case}");
    }
}

/// Explicit real locked material, never an early-return success. The caller
/// first runs the Node staging tool into its own assets directory and passes
/// READMD_BUNDLED_FONT_TEST_ASSETS, then runs this ignored test by exact name.
#[test]
#[ignore = "requires the reviewed seven-file mobile font staging via READMD_BUNDLED_FONT_TEST_ASSETS"]
fn real_locked_bundle_status_scope_and_corruption_child() {
    let source = PathBuf::from(
        std::env::var_os("READMD_BUNDLED_FONT_TEST_ASSETS")
            .expect("explicit locked staging assets"),
    );
    let fixture = Fixture::new();
    let directory = fixture.create_directory();
    fs::copy(
        source.join("publication-fonts.receipt.json"),
        fixture.assets.join("publication-fonts.receipt.json"),
    )
    .unwrap();
    let source = source
        .join("publication-fonts")
        .join(crate::publication_fonts::VERSION);
    for name in FILES {
        let destination = directory.join(name);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(source.join(name), destination).unwrap();
    }
    let app = fixture.app();
    let pending = crate::capability_store::root(&app.paths.data_dir)
        .join("fonts")
        .join("stage-txn-23e4ad48-52ac-49f1-8dda-c2d3e9016574");
    fs::create_dir_all(&pending).unwrap();
    fs::write(
        pending.join("staging-v1.json"),
        b"untrusted retained recovery sentinel",
    )
    .unwrap();
    enabled_test(|| {
        crate::capability_process::without_managed_mutations(|| {
            TEST_PINS.with(|value| value.set(0));
            TEST_VALIDATIONS.with(|value| value.set(0));
            let started = std::time::Instant::now();
            let status_started = std::time::Instant::now();
            let response = operate(
                &app,
                &json!({"action":"status","id":"fonts"}),
                None,
                &InstallHooks::direct(),
            )
            .unwrap();
            let status: Value = serde_json::from_slice(&response.body).unwrap();
            let status_ms = status_started.elapsed().as_millis();
            assert_eq!(status["ready"], true);
            assert_eq!(status["installed"], false);
            assert_eq!(status["bundled"], true);
            assert_eq!(status["read_only"], true);
            let ready_started = std::time::Instant::now();
            assert!(ready(&app, "fonts"));
            let ready_ms = ready_started.elapsed().as_millis();
            let (fonts, lease) =
                leased_font_resources_checked(&app.paths.data_dir, &fixture.assets, &|| Ok(()))
                    .unwrap();
            assert_eq!(fonts.sans, directory.join(FILES[0]));
            assert_eq!(fonts.serif, directory.join(FILES[2]));
            assert_eq!(
                runtime_revision_checked(&app.paths.data_dir, &fixture.assets, "fonts", &|| Ok(()))
                    .unwrap(),
                fonts.fingerprint
            );
            drop(lease);
            let missing_profile = fixture.root.join("must-not-be-created");
            drop(
                leased_font_resources_checked(&missing_profile, &fixture.assets, &|| Ok(()))
                    .unwrap(),
            );
            assert!(
                !missing_profile.exists(),
                "bundled resource use creates no profile lock or directory"
            );
            let original = fonts.read_file(FILES[0]).unwrap();
            let original_sha = hash(original.as_slice());
            drop(fonts);
            let weak;
            let scope_started = std::time::Instant::now();
            {
                let _scope = crate::publication_fonts::scope_checked(
                    &app.paths.data_dir,
                    &fixture.assets,
                    &|| Ok(()),
                )
                .unwrap();
                let current = crate::publication_fonts::current().unwrap();
                let face = current.read_file(FILES[0]).unwrap();
                weak = Arc::downgrade(&face);
                // Replace the pathname only after the production scope has
                // frozen all seven real inputs. The renderer must use its Arc.
                let replacement = directory.join("fonts/replacement.tmp");
                fs::write(&replacement, b"not a font").unwrap();
                fs::rename(&replacement, directory.join(FILES[0])).unwrap();
                assert_eq!(
                    hash(current.read_file(FILES[0]).unwrap().as_slice()),
                    original_sha
                );
                let pixel = fixture.root.join("pixel.png");
                image::RgbaImage::from_pixel(2, 2, image::Rgba([12, 90, 200, 255]))
                    .save(&pixel)
                    .unwrap();
                let parsed = crate::md_ast::parse(
                    "# 研究论文\n\n中文书籍 **粗体**\n\n![像素](pixel.png)\n\n$x^2+1$\n",
                );
                let blocks = crate::md_ast::to_publication_render_json(&parsed.blocks);
                let style = crate::export_styles::sanitize(
                    &json!({"frontMatter":{"mode":"none"},"cover":{"enabled":false},"toc":{"enabled":false},"header":{"text":""},"footer":{"pageNumbers":false}}),
                );
                let mut warnings = Vec::new();
                let pdf = crate::pdf_render::render_bytes(
                    &blocks,
                    &style,
                    fixture.root.to_str().unwrap(),
                    &|name| {
                        if name == "pixel.png" {
                            Some(pixel.to_string_lossy().into())
                        } else {
                            None
                        }
                    },
                    &mut warnings,
                )
                .unwrap();
                assert!(pdf.starts_with(b"%PDF-"));
                let document = lopdf::Document::load_mem(&pdf).unwrap();
                let pages = document.get_pages();
                assert!(!pages.is_empty());
                let text = document
                    .extract_text(&pages.keys().copied().collect::<Vec<_>>())
                    .unwrap();
                assert!(
                    text.contains("研究论文") && text.contains("中文书籍"),
                    "{text}"
                );
                assert!(document
                    .objects
                    .values()
                    .filter_map(|value| value
                        .as_stream()
                        .map(|stream| &stream.dict)
                        .or_else(|_| value.as_dict())
                        .ok())
                    .any(|value| value
                        .get(b"Subtype")
                        .and_then(lopdf::Object::as_name)
                        .is_ok_and(|name| name == b"Image")));
                assert!(
                    !warnings
                        .iter()
                        .any(|warning| warning == "publication_font_substituted"),
                    "{warnings:?}"
                );
                if let Some(output) = std::env::var_os("READMD_BUNDLED_FONT_TEST_PDF") {
                    use std::io::Write;
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(output)
                        .unwrap();
                    file.write_all(&pdf).unwrap();
                    file.sync_all().unwrap();
                }
                eprintln!(
                    "real bundled-font native PDF: pages={}, bytes={}, sha256={}",
                    pages.len(),
                    pdf.len(),
                    hash(&pdf)
                );
            }
            drop(original);
            assert!(
                weak.upgrade().is_none(),
                "Scope leaves no bundled font Arc in PDF/math TLS caches"
            );
            let scope_ms = scope_started.elapsed().as_millis();
            for action in ["install", "uninstall", "repair"] {
                let failure = operate(
                    &app,
                    &json!({"action":action,"id":"fonts"}),
                    None,
                    &InstallHooks::direct(),
                )
                .err()
                .expect("managed writes remain blocked");
                assert_eq!(failure.payload()["reason"], "managed_mutation_unsupported");
            }
            assert_eq!(
                fs::read(pending.join("staging-v1.json")).unwrap(),
                b"untrusted retained recovery sentinel"
            );
            let file = directory.join(FILES[0]);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
            }
            let mut bytes = fs::read(&file).unwrap();
            let last = bytes.len() - 1;
            bytes[last] ^= 1;
            fs::write(&file, bytes).unwrap();
            assert!(!ready(&app, "fonts"));
            assert!(runtime_revision_checked(
                &app.paths.data_dir,
                &fixture.assets,
                "fonts",
                &|| Ok(())
            )
            .is_err());
            assert_eq!(
                fs::read(pending.join("staging-v1.json")).unwrap(),
                b"untrusted retained recovery sentinel"
            );
            #[cfg(unix)]
            let peak_rss_bytes = {
                let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
                if unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) } == 0 {
                    Some(
                        (unsafe { usage.assume_init() }.ru_maxrss as u64)
                            * if cfg!(any(target_os = "macos", target_os = "ios")) {
                                1
                            } else {
                                1024
                            },
                    )
                } else {
                    None
                }
            };
            #[cfg(not(unix))]
            let peak_rss_bytes: Option<u64> = None;
            let metrics = json!({"status_calls":1,"readiness_calls":2,"explicit_scope_calls":1,"resource_pin_calls":TEST_PINS.with(|value|value.get()),
                "validation_calls":TEST_VALIDATIONS.with(|value|value.get()),"status_elapsed_ms":status_ms,"first_readiness_elapsed_ms":ready_ms,
                "scope_including_pdf_elapsed_ms":scope_ms,"elapsed_ms":started.elapsed().as_millis(),"host_process_peak_rss_bytes":peak_rss_bytes,
                "performance_acceptance":false,"device_measurement":false});
            eprintln!("bundled font host observations: {metrics}");
            if let Some(output) = std::env::var_os("READMD_BUNDLED_FONT_TEST_PDF") {
                use std::io::Write;
                let path = PathBuf::from(output).with_extension("metrics.json");
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .unwrap();
                file.write_all(&serde_json::to_vec_pretty(&metrics).unwrap())
                    .unwrap();
                file.sync_all().unwrap();
            }
        })
    });
}

/// One necessary real API path for the mobile bundle; no device/TCP claim.
#[test]
#[ignore = "requires the reviewed mobile font staging via READMD_BUNDLED_FONT_TEST_ASSETS"]
fn real_snapshot_bundle_pdf_artifact_child() {
    let source = PathBuf::from(
        std::env::var_os("READMD_BUNDLED_FONT_TEST_ASSETS")
            .expect("explicit locked staging assets"),
    );
    let fixture = Fixture::new();
    let directory = fixture.create_directory();
    fs::copy(
        source.join("publication-fonts.receipt.json"),
        fixture.assets.join("publication-fonts.receipt.json"),
    )
    .unwrap();
    for name in FILES {
        let target = directory.join(name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(
            source
                .join("publication-fonts")
                .join(crate::publication_fonts::VERSION)
                .join(name),
            target,
        )
        .unwrap();
    }
    let app = fixture.app();
    let document = app.paths.workspace.join("Research.md");
    let pixel = app.paths.workspace.join("pixel.png");
    let body = "# 研究论文\n\n中文书籍 **粗体**\n\n![像素](pixel.png)\n\n$x^2+1$\n";
    fs::write(&document, body).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([12, 90, 200, 255]))
        .save(&pixel)
        .unwrap();
    let original = fs::read(&document).unwrap();
    let picture = fs::read(&pixel).unwrap();
    let request = |route: &str, body: &Value| -> Value {
        let (status, result) = crate::server::call_in_process(&app, "POST", route, Some(body));
        assert_eq!(status, 200, "{result}");
        result
    };
    enabled_test(|| {
        crate::capability_process::without_managed_mutations(|| {
            TEST_PINS.with(|value| value.set(0));
            TEST_VALIDATIONS.with(|value| value.set(0));
            let started = std::time::Instant::now();
            let route = format!(
                "/api/file?p={}",
                percent_encoding::utf8_percent_encode(
                    document.to_str().unwrap(),
                    percent_encoding::NON_ALPHANUMERIC
                )
            );
            assert_eq!(
                crate::server::call_in_process(&app, "GET", &route, None).0,
                200
            );
            let opened = request("/api/review", &json!({"action":"open","path":document}));
            let before = request(
                "/api/review",
                &json!({"action":"read","document_id":opened["document_id"]}),
            );
            let prepared = request(
                "/api/export/snapshot",
                &json!({"action":"prepare","document_id":opened["document_id"],"generation":opened["generation"],"review_revision":opened["review_revision"],"format":"pdf","options":{"pdf":{"engine":"rust"}},"suggested_name":"Research.pdf","call_id":uuid::Uuid::new_v4().to_string()}),
            );
            let id = prepared["snapshot_id"].as_str().unwrap();
            let frozen = crate::export_snapshot::Service::new(&app.paths.data_dir)
                .load(id)
                .unwrap();
            assert!(
                !frozen.assets_dir.join("publication-fonts").exists(),
                "font bytes are shared in the request, never copied into snapshots"
            );
            let result = request(
                "/api/export/snapshot",
                &json!({"action":"artifact","snapshot_id":id,"task_id":uuid::Uuid::new_v4().to_string()}),
            );
            assert_eq!(result["ok"], true);
            assert_eq!(result["exported_copy"], true);
            assert_eq!(result["artifact_only"], true);
            assert_eq!(result["mime"], "application/pdf");
            let bytes = STANDARD
                .decode(result["bytes_base64"].as_str().unwrap())
                .unwrap();
            assert_eq!(bytes.len() as u64, result["size"].as_u64().unwrap());
            assert_eq!(hash(&bytes), result["sha256"]);
            let pdf = lopdf::Document::load_mem(&bytes).unwrap();
            let pages = pdf.get_pages();
            let text = pdf
                .extract_text(&pages.keys().copied().collect::<Vec<_>>())
                .unwrap();
            assert!(
                text.contains("研究论文") && text.contains("中文书籍"),
                "{text}"
            );
            assert!(pdf
                .objects
                .values()
                .filter_map(|value| value
                    .as_stream()
                    .map(|stream| &stream.dict)
                    .or_else(|_| value.as_dict())
                    .ok())
                .any(|dictionary| dictionary
                    .get(b"Subtype")
                    .and_then(lopdf::Object::as_name)
                    .is_ok_and(|name| name == b"Image")));
            let after = request(
                "/api/review",
                &json!({"action":"read","document_id":opened["document_id"]}),
            );
            for name in ["content", "generation", "review_revision", "changes"] {
                assert_eq!(after[name], before[name], "{name}");
            }
            assert_eq!(fs::read(&document).unwrap(), original);
            assert_eq!(fs::read(&pixel).unwrap(), picture);
            assert!(crate::publication_fonts::current().is_none());
            let report = json!({"real_routed_api":true,"tcp_or_device":false,"snapshot_id":id,"size":bytes.len(),"sha256":hash(&bytes),"pages":pages.len(),"source_and_review_retained":true,"font_bytes_copied_into_snapshot":false,"resource_pins":TEST_PINS.with(|value|value.get()),"validations":TEST_VALIDATIONS.with(|value|value.get()),"elapsed_ms":started.elapsed().as_millis(),"performance_acceptance":false});
            if let Some(output) = std::env::var_os("READMD_BUNDLED_FONT_TEST_PDF") {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&output)
                    .unwrap();
                file.write_all(&bytes).unwrap();
                file.sync_all().unwrap();
                let mut metadata = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(PathBuf::from(output).with_extension("api.json"))
                    .unwrap();
                metadata
                    .write_all(&serde_json::to_vec_pretty(&report).unwrap())
                    .unwrap();
                metadata.sync_all().unwrap();
            }
            eprintln!("real bundled-font snapshot artifact: {report}");
        })
    });
}
