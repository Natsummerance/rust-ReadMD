use super::*;
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

// Synthetic 2x2 PNG already decoded by the real Rust/JNI native fixture suite.
const PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\x00\x02\x08\x06\x00\x00\x00\x72\xb6\x0d\x24\x00\x00\x00\x10\x49\x44\x41\x54\x78\x5e\x63\x50\x4a\x5b\xf5\x9f\x01\x19\x00\x00\x20\x9c\x02\x32\xce\x2c\xac\x18\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
struct Fixture {
    _temporary: tempfile::TempDir,
    paths: AppPaths,
    source: PathBuf,
    fingerprint: operations::FileFingerprint,
    sentinel: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        // Production path readers intentionally reject alias/symlink ancestors.
        let root = dunce::canonicalize(temporary.path()).unwrap();
        let workspace = root.join("workspace");
        let data = root.join("profile");
        let assets = root.join("application-assets");
        fs::create_dir_all(workspace.join("bundle/docs")).unwrap();
        fs::create_dir(&data).unwrap();
        fs::create_dir(&assets).unwrap();
        let source = workspace.join("bundle/docs/Note.md");
        fs::write(&source, b"# prior disk body\r\n").unwrap();
        let fingerprint = match operations::observe(&source, operations::MAX_CAPTURE_BYTES).unwrap()
        {
            operations::Observation::Regular(file) => file.fingerprint().clone(),
            _ => panic!("regular source"),
        };
        let sentinel = data.join("existing-draft-and-pending-review.bin");
        fs::write(&sentinel, b"retained pending draft\r\n").unwrap();
        Self {
            _temporary: temporary,
            paths: AppPaths::with_dirs(&data, &workspace, &assets),
            source,
            fingerprint,
            sentinel,
        }
    }
    fn image(&self, name: &str) -> PathBuf {
        let path = self.paths.workspace.join("bundle/images").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, PNG).unwrap();
        path
    }
    fn document_image(&self, name: &str) -> PathBuf {
        let path = self.source.parent().unwrap().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, PNG).unwrap();
        path
    }
    fn input<'a>(
        &'a self,
        text: &'a str,
        revision: &'a str,
        encoding: &'a str,
        ending: &'a str,
    ) -> FrozenDocument<'a> {
        FrozenDocument {
            source_path: &self.source,
            source_fingerprint: &self.fingerprint,
            visible_text: text,
            text_revision: revision,
            encoding,
            line_ending: ending,
        }
    }
    fn gate(&self) -> operations::Guard {
        operations::acquire(&self.paths.data_dir, Duration::from_secs(1)).unwrap()
    }
    fn unchanged(&self) {
        assert_eq!(fs::read(&self.source).unwrap(), b"# prior disk body\r\n");
        assert_eq!(
            fs::read(&self.sentinel).unwrap(),
            b"retained pending draft\r\n"
        );
        assert!(
            !self.paths.data_dir.join("review.sqlite3").exists(),
            "core must not read, initialize or accept review state"
        );
        assert!(
            !self.paths.data_dir.join("export-snapshots").exists(),
            "snapshot persistence belongs to caller"
        );
    }
}
fn archive(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    // Validate both directory/local records and CRC/length, without extraction.
    let (members, central) =
        crate::office_package::directory(bytes, MAX_BUNDLE_BYTES, MAX_IMAGES + 2, &|| Ok(()))
            .unwrap();
    members
        .iter()
        .map(|member| {
            (
                member.name.clone(),
                crate::office_package::part(bytes, member, central, MAX_BUNDLE_BYTES, &|| Ok(()))
                    .unwrap(),
            )
        })
        .collect()
}
fn freeze_text(fixture: &Fixture, text: &str, encoding: &str) -> FrozenBundle {
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    freeze(
        &fixture.paths,
        &gate,
        fixture.input(
            text,
            &revision,
            encoding,
            crate::document_copy::line_ending(text),
        ),
    )
    .unwrap()
}
fn failure(fixture: &Fixture, text: &str) -> Error {
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    match freeze(
        &fixture.paths,
        &gate,
        fixture.input(
            text,
            &revision,
            "utf-8",
            crate::document_copy::line_ending(text),
        ),
    ) {
        Ok(_) => panic!("unexpected complete bundle"),
        Err(error) => error,
    }
}

#[test]
fn exact_visible_bytes_paths_and_manifest_are_ready_for_native_save_as() {
    let fixture = Fixture::new();
    fixture.image("红 图.PNG");
    fixture.image("a+b#c?d.png");
    fixture.image("literal%2f.png");
    let text = "# 当前可见待审正文\r\n\r\n![引用][photo]\r\n\r\n[photo]: ../images/红%20图.PNG?rev=1#view\r\n\r\n<img SRC='../images/a%2Bb%23c%3Fd.png'>\r\n\r\n![once](../images/literal%252f.png) ![same](../images/./红%20图.PNG)\r\n";
    let artifact = freeze_text(&fixture, text, "utf-8-sig").artifact().unwrap();
    assert_eq!(MIME, "application/zip");
    assert_eq!(artifact.size, artifact.bytes.len());
    assert_eq!(artifact.sha256, digest(&artifact.bytes));
    assert_eq!(artifact.document_path, "docs/Note.md");
    assert_eq!(artifact.encoding, "utf-8-sig");
    assert_eq!(artifact.line_ending, "crlf");
    assert_eq!(artifact.image_count, 3);
    let entries = archive(&artifact.bytes);
    assert_eq!(entries.len(), 5);
    assert_eq!(
        entries["docs/Note.md"],
        crate::text_encoding::encode(text, "utf-8-sig").unwrap()
    );
    for name in [
        "images/红 图.PNG",
        "images/a+b#c?d.png",
        "images/literal%2f.png",
    ] {
        assert_eq!(entries[name], PNG);
    }
    let manifest: serde_json::Value = serde_json::from_slice(&entries[MANIFEST]).unwrap();
    assert_eq!(manifest["document"], "docs/Note.md");
    assert_eq!(artifact.manifest_sha256, digest(&entries[MANIFEST]));
    for entry in &artifact.entries {
        assert_eq!(entries[&entry.path].len(), entry.size);
        assert_eq!(digest(&entries[&entry.path]), entry.sha256);
    }
    assert!(!String::from_utf8_lossy(&entries[MANIFEST])
        .contains(&fixture.paths.workspace.to_string_lossy().to_string()));
    fixture.unchanged();
}

#[test]
fn upward_reference_returning_to_docs_keeps_its_required_zip_ancestor() {
    let fixture = Fixture::new();
    fixture.document_image("a.png");
    let text = "# 中文\r\n![x](../docs/a.png)\r\n";
    let artifact = freeze_text(&fixture, text, "utf-16-le").artifact().unwrap();
    let entries = archive(&artifact.bytes);
    assert_eq!(
        artifact.document_path, "docs/Note.md",
        "putting Note.md at ZIP root would make ../docs/a.png escape"
    );
    assert_eq!(artifact.image_count, 1);
    assert_eq!(entries["docs/a.png"], PNG);
    assert_eq!(
        entries["docs/Note.md"],
        crate::text_encoding::encode(text, "utf-16-le").unwrap()
    );
    assert!(!entries.contains_key("Note.md") && !entries.contains_key("a.png"));
    fixture.unchanged();
}

#[test]
fn duplicate_targets_retain_every_original_reference_layout_constraint() {
    let fixture = Fixture::new();
    fixture.document_image("a.png");
    for text in [
        "![direct](a.png) ![same](../docs/a.png)\r\n",
        "![up](../docs/a.png) ![same](a.png)\r\n",
        "![direct](a.png) <img src='../docs/a.png?rev=2#view'>\r\n",
    ] {
        let artifact = freeze_text(&fixture, text, "utf-8-sig").artifact().unwrap();
        let entries = archive(&artifact.bytes);
        assert_eq!(
            artifact.document_path, "docs/Note.md",
            "deduplication must not discard the second URL's upward traversal"
        );
        assert_eq!(artifact.image_count, 1);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries["docs/a.png"], PNG);
        assert_eq!(
            entries["docs/Note.md"],
            crate::text_encoding::encode(text, "utf-8-sig").unwrap()
        );
    }
    fixture.unchanged();
}

#[test]
fn multiple_percent_encoded_query_references_preserve_layout_and_exact_body() {
    let fixture = Fixture::new();
    for name in ["a b.PNG", "a+b#c?d.png", "literal%2f.png"] {
        fixture.document_image(name);
    }
    fixture.image("other.png");
    let text = "# 中文\r\n![direct](a%20b.PNG?rev=1#view)\r\n<img src='../%2e%2e/bundle/docs/a%20b.PNG?rev=2#view'>\r\n![slash](%2e%2e%2fdocs/a%20b.PNG?rev=3#view)\r\n![symbols](../docs/a%2Bb%23c%3Fd.png?rev=4#view)\r\n![once](literal%252f.png?rev=5#view)\r\n![sibling](../images/other.png)\r\n";
    let artifact = freeze_text(&fixture, text, "utf-8-sig").artifact().unwrap();
    let entries = archive(&artifact.bytes);
    assert_eq!(
        artifact.document_path, "bundle/docs/Note.md",
        "the encoded two-parent route requires the already-authorized workspace ancestor"
    );
    assert_eq!(artifact.image_count, 4);
    for name in [
        "bundle/docs/a b.PNG",
        "bundle/docs/a+b#c?d.png",
        "bundle/docs/literal%2f.png",
        "bundle/images/other.png",
    ] {
        assert_eq!(entries[name], PNG);
    }
    assert_eq!(
        entries["bundle/docs/Note.md"],
        crate::text_encoding::encode(text, "utf-8-sig").unwrap()
    );
    assert_eq!(
        artifact.text_revision,
        crate::document_transaction::revision(text)
    );
    assert_eq!(artifact.line_ending, "crlf");
    fixture.unchanged();
}

#[test]
fn frozen_encoding_bom_and_lf_crlf_cr_mixed_are_not_normalized() {
    let fixture = Fixture::new();
    for encoding in [
        "utf-8",
        "utf-8-sig",
        "utf-16-le",
        "utf-16-be",
        "gb18030",
        "gbk",
        "big5",
    ] {
        for text in [
            "# 中文",
            "# 中文\n",
            "# 中文\r\n",
            "# 中文\r",
            "# 中文\r\nmore\nlast\r",
        ] {
            let artifact = freeze_text(&fixture, text, encoding).artifact().unwrap();
            let entries = archive(&artifact.bytes);
            assert_eq!(
                entries["Note.md"],
                crate::text_encoding::encode(text, encoding).unwrap(),
                "{encoding}"
            );
            assert_eq!(
                artifact.line_ending,
                crate::document_copy::line_ending(text)
            );
            assert_eq!(
                artifact.text_revision,
                crate::document_transaction::revision(text)
            );
        }
    }
    for encoding in ["cp1252", "latin-1", "ascii"] {
        let text = "# ASCII\r\n";
        let artifact = freeze_text(&fixture, text, encoding).artifact().unwrap();
        assert_eq!(
            archive(&artifact.bytes)["Note.md"],
            crate::text_encoding::encode(text, encoding).unwrap()
        );
    }
    fixture.unchanged();
}

#[test]
fn identity_revision_encoding_and_newline_must_be_bound_not_guessed() {
    let fixture = Fixture::new();
    let gate = fixture.gate();
    let text = "中文\r\n";
    let revision = crate::document_transaction::revision(text);
    for input in [
        fixture.input(text, "wrong", "utf-8", "crlf"),
        fixture.input(text, &revision, "utf-8", "lf"),
    ] {
        assert!(matches!(
            freeze(&fixture.paths, &gate, input),
            Err(Error::Invalid)
        ));
    }
    assert!(matches!(
        freeze(
            &fixture.paths,
            &gate,
            fixture.input(text, &revision, "ascii", "crlf")
        ),
        Err(Error::Encoding)
    ));
    assert!(matches!(
        freeze(
            &fixture.paths,
            &gate,
            fixture.input(text, &revision, "unknown", "crlf")
        ),
        Err(Error::Encoding)
    ));
    fs::write(&fixture.source, b"externally changed").unwrap();
    assert!(matches!(
        freeze(
            &fixture.paths,
            &gate,
            fixture.input(text, &revision, "utf-8", "crlf")
        ),
        Err(Error::SourceChanged)
    ));
    assert_eq!(fs::read(&fixture.source).unwrap(), b"externally changed");
    assert_eq!(
        fs::read(&fixture.sentinel).unwrap(),
        b"retained pending draft\r\n"
    );
}

#[test]
fn marked_container_images_footnotes_and_html_are_real_but_literals_are_not() {
    let fixture = Fixture::new();
    for name in [
        "span.png",
        "pre.png",
        "code.png",
        "code-md.png",
        "pre-md.png",
        "foot.png",
    ] {
        fixture.image(name);
    }
    let text = "<span>![x](../images/span.png)</span>\n\n<pre><img src='../images/pre.png'></pre>\n\n<code><img src='../images/code.png'></code>\n\n<code>![x](../images/code-md.png)</code>\n\nbefore <pre>![x](../images/pre-md.png)</pre> after\n\nBody[^a].\n\n[^a]: ![foot](../images/foot.png)\n";
    let artifact = freeze_text(&fixture, text, "utf-8").artifact().unwrap();
    assert_eq!(artifact.image_count, 6);
    let literal = "<pre>\n![x](missing-pre.png)\n</pre>\n\n`<img src='missing-inline.png'>`\n\n```html\n<img src='missing-fence.png'>\n```\n\n&lt;img src='missing-escaped.png'&gt;\n<!-- <img src='missing-comment.png'> -->\n";
    let artifact = freeze_text(&fixture, literal, "utf-8").artifact().unwrap();
    assert_eq!(artifact.image_count, 0);
    assert_eq!(archive(&artifact.bytes)["Note.md"], literal.as_bytes());
    fixture.unchanged();
}

#[test]
fn inline_data_is_integral_and_opaque_images_are_not_decoded_or_transcoded() {
    let fixture = Fixture::new();
    let text = format!(
        "![inline](data:image/png;base64,{})\r\n",
        STANDARD.encode(PNG)
    );
    let artifact = freeze_text(&fixture, &text, "utf-8").artifact().unwrap();
    assert_eq!(artifact.image_count, 0);
    assert_eq!(archive(&artifact.bytes)["Note.md"], text.as_bytes());
    fixture.unchanged();
}

#[test]
fn foreign_roots_external_links_traversal_and_missing_files_fail_closed() {
    let fixture = Fixture::new();
    fixture.image("a.png");
    for text in [
        "![x](https://example.invalid/a.png)",
        "![x](//example.invalid/a.png)",
        "![x](file:///private/a.png)",
        "![x](content://provider/a.png)",
        "![x](/raw?p=private)",
        "![x](bad%ZZ.png)",
        "![x](a%5Cb.png)",
        "![x](a%00b.png)",
    ] {
        assert_eq!(
            failure(&fixture, text),
            Error::UnsupportedReference,
            "{text}"
        );
    }
    assert_eq!(
        failure(&fixture, "![x](../../../outside.png)"),
        Error::NotAuthorized
    );
    assert_eq!(
        failure(&fixture, "![x](../images/missing.png)"),
        Error::ResourceMissing
    );
    for text in [
        "<img srcset='a.png 1x'>",
        "<video src='../images/a.png'></video>",
        "<div style='background:url(../images/a.png)'>x</div>",
        "<svg><image href='../images/a.png'/></svg>",
    ] {
        assert_eq!(
            failure(&fixture, text),
            Error::UnsupportedReference,
            "unsupported resource must not be omitted: {text}"
        );
    }
    let other = fixture
        .paths
        .data_dir
        .join("not-an-authorized-workspace.md");
    fs::write(&other, b"not allowed").unwrap();
    let fp = match operations::observe(&other, 1024).unwrap() {
        operations::Observation::Regular(file) => file.fingerprint().clone(),
        _ => unreachable!(),
    };
    let text = "body";
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    let input = FrozenDocument {
        source_path: &other,
        source_fingerprint: &fp,
        visible_text: text,
        text_revision: &revision,
        encoding: "utf-8",
        line_ending: "none",
    };
    assert!(
        matches!(
            freeze(&fixture.paths, &gate, input),
            Err(Error::NotAuthorized)
        ),
        "opening a file does not authorize its parent"
    );
    fixture.unchanged();
}

#[test]
fn resource_mutation_between_capture_and_recheck_is_rejected_without_writes() {
    let fixture = Fixture::new();
    let path = fixture.image("a.png");
    let text = "![x](../images/a.png)";
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    let result = freeze_inner(
        &fixture.paths,
        &gate,
        fixture.input(text, &revision, "utf-8", "none"),
        &mut || {
            fs::write(&path, b"external new bytes").unwrap();
        },
    );
    assert!(matches!(result, Err(Error::ResourceChanged)));
    assert_eq!(
        fs::read(path).unwrap(),
        b"external new bytes",
        "do not restore or overwrite an external edit"
    );
    fixture.unchanged();
}

#[cfg(unix)]
#[test]
fn symlinks_hardlinks_and_same_bytes_parent_replacement_cannot_rebind_assets() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let original = fixture.image("a.png");
    let alias = original.with_file_name("alias.png");
    symlink(&original, &alias).unwrap();
    assert_eq!(
        failure(&fixture, "![x](../images/alias.png)"),
        Error::NotAuthorized
    );
    let hard = original.with_file_name("hard.png");
    fs::hard_link(&original, &hard).unwrap();
    assert_eq!(
        failure(&fixture, "![x](../images/hard.png)"),
        Error::NotAuthorized
    );
    fs::remove_file(hard).unwrap();
    let text = "![x](../images/a.png)";
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    let folder = original.parent().unwrap().to_path_buf();
    let previous = folder.with_file_name("external-kept-images");
    let result = freeze_inner(
        &fixture.paths,
        &gate,
        fixture.input(text, &revision, "utf-8", "none"),
        &mut || {
            fs::rename(&folder, &previous).unwrap();
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("a.png"), PNG).unwrap();
        },
    );
    assert!(matches!(result, Err(Error::ResourceChanged)));
    assert_eq!(fs::read(previous.join("a.png")).unwrap(), PNG);
    fixture.unchanged();
}

#[test]
fn frozen_artifact_has_no_live_resource_reads_and_remains_available_after_cancel() {
    let fixture = Fixture::new();
    let image = fixture.image("a.png");
    let text = "![x](../images/a.png)\r\n";
    let frozen = freeze_text(&fixture, text, "utf-8-sig");
    let cancelled = crate::speech::with_cancel(Arc::new(|| true), || frozen.artifact());
    assert!(
        matches!(cancelled, Err(Error::Cancelled)),
        "cancel does not consume the caller's frozen input"
    );
    fs::write(&image, b"later external body").unwrap();
    let first = frozen.artifact().unwrap();
    let second = frozen.artifact().unwrap();
    assert_eq!(first.sha256, second.sha256);
    assert_eq!(
        first.bytes, second.bytes,
        "ZIP timestamps do not leak wall-clock time or change receipts"
    );
    assert_eq!(archive(&first.bytes)["images/a.png"], PNG);
    assert_eq!(fs::read(image).unwrap(), b"later external body");
    fixture.unchanged();
}

#[test]
fn cancellation_before_or_after_capture_preserves_existing_draft_and_sources() {
    let fixture = Fixture::new();
    fixture.image("a.png");
    let text = "![x](../images/a.png)";
    let revision = crate::document_transaction::revision(text);
    let gate = fixture.gate();
    let flag = Arc::new(AtomicBool::new(true));
    let checker = flag.clone();
    let result =
        crate::speech::with_cancel(Arc::new(move || checker.load(Ordering::SeqCst)), || {
            freeze(
                &fixture.paths,
                &gate,
                fixture.input(text, &revision, "utf-8", "none"),
            )
        });
    assert!(matches!(result, Err(Error::Cancelled)));
    flag.store(false, Ordering::SeqCst);
    let checker = flag.clone();
    let result =
        crate::speech::with_cancel(Arc::new(move || checker.load(Ordering::SeqCst)), || {
            freeze_inner(
                &fixture.paths,
                &gate,
                fixture.input(text, &revision, "utf-8", "none"),
                &mut || flag.store(true, Ordering::SeqCst),
            )
        });
    assert!(matches!(result, Err(Error::Cancelled)));
    fixture.unchanged();
}

#[test]
fn resource_count_file_size_document_size_and_zip_overhead_are_bounded() {
    let fixture = Fixture::new();
    let mut text = String::new();
    for index in 0..=MAX_IMAGES {
        fixture.image(&format!("{index}.png"));
        text.push_str(&format!("![x](../images/{index}.png)\n"));
    }
    assert_eq!(failure(&fixture, &text), Error::Budget);
    let big = fixture.image("large.png");
    let file = fs::OpenOptions::new().write(true).open(big).unwrap();
    file.set_len(MAX_IMAGE_BYTES as u64 + 1).unwrap();
    assert_eq!(
        failure(&fixture, "![x](../images/large.png)"),
        Error::Budget
    );
    {
        let visible = "a".repeat(MAX_BUNDLE_BYTES + 1);
        assert_eq!(failure(&fixture, &visible), Error::Budget);
    }
    {
        let huge_utf16 = "a".repeat(MAX_BUNDLE_BYTES / 2);
        let revision = crate::document_transaction::revision(&huge_utf16);
        let gate = fixture.gate();
        assert!(matches!(
            freeze(
                &fixture.paths,
                &gate,
                fixture.input(&huge_utf16, &revision, "utf-16-le", "none")
            ),
            Err(Error::Budget)
        ));
    }
    // The document alone fits; ZIP headers and its manifest still count.
    {
        let exact_body = "a".repeat(MAX_BUNDLE_BYTES);
        assert_eq!(failure(&fixture, &exact_body), Error::Budget);
    }
    fixture.unchanged();
}

#[test]
fn path_conflicts_are_refused_not_silently_merged_or_renamed() {
    let fixture = Fixture::new();
    fixture.image("a.png");
    let text = "![x](../images/a.png) ![same](../images/./a.png)";
    assert_eq!(
        freeze_text(&fixture, text, "utf-8")
            .artifact()
            .unwrap()
            .image_count,
        1
    );
    let reserved = fixture
        .paths
        .workspace
        .join("bundle/readmd-bundle.json/a.png");
    fs::create_dir_all(reserved.parent().unwrap()).unwrap();
    fs::write(reserved, PNG).unwrap();
    assert_eq!(
        failure(&fixture, "![x](../readmd-bundle.json/a.png)"),
        Error::PathConflict
    );
    fixture.unchanged();
}
