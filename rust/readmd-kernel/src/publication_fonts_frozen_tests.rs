//! Consumer and lifetime tests use existing reviewed core faces as controlled
//! data. Runtime bundle authorization/hash/glyph checks belong to its validator.
use super::*;
use std::sync::Weak;

fn resources(root: &Path, fingerprint: &str, font: Arc<Vec<u8>>) -> Resources {
    let files = FROZEN_FILES
        .into_iter()
        .map(|name| {
            let bytes = if name.starts_with("fonts/") {
                font.clone()
            } else {
                Arc::new(CORE_TEXT_FALLBACK_LICENSE.to_vec())
            };
            (name.to_string(), bytes)
        })
        .collect();
    Resources {
        sans: root.join(FROZEN_FILES[0]),
        serif: root.join(FROZEN_FILES[2]),
        fingerprint: fingerprint.into(),
        frozen: Some(Arc::new(FrozenFiles::new(files).unwrap())),
    }
}

fn enter_test(resources: Resources) -> Scope {
    enter_resources(Some(Arc::new(resources)), None)
}

fn prime_math() {
    let root = crate::omml::parse(
        r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><m:r><m:rPr><m:nor/></m:rPr><w:rPr><w:rFonts w:ascii="ReadMD Serif SC" w:hAnsi="ReadMD Serif SC"/><w:b/></w:rPr><m:t>Face</m:t></m:r></m:oMath>"#,
    )
    .unwrap();
    let _ = crate::math_layout::font_warnings(&root);
}

fn observed_width(font: &[u8], character: char, size: f64) -> f64 {
    let face = ttf_parser::Face::parse(font, 0).unwrap();
    let glyph = face.glyph_index(character).unwrap();
    face.glyph_hor_advance(glyph).unwrap() as f64 * size / face.units_per_em() as f64
}

fn assert_released(bytes: Weak<Vec<u8>>) {
    assert!(
        bytes.upgrade().is_none(),
        "scope left publication bytes in TLS"
    );
    assert!(
        crate::math_layout::layout("x+1", false, 12.0).is_some(),
        "CORE remains available"
    );
}

#[test]
fn frozen_file_reads_share_validated_bytes_after_atomic_replacement_and_removal() {
    let directory = tempfile::tempdir().unwrap();
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let files = resources(directory.path(), "frozen", font.clone());
    std::fs::create_dir(directory.path().join("fonts")).unwrap();
    std::fs::write(&files.sans, font.as_slice()).unwrap();
    let replacement = directory.path().join("replacement.ttf");
    std::fs::write(&replacement, MATH).unwrap();
    std::fs::rename(&replacement, &files.sans).unwrap();
    assert_eq!(std::fs::read(&files.sans).unwrap(), MATH);
    assert!(Arc::ptr_eq(
        &files.read_face("ReadMD Sans SC", false).unwrap(),
        &font
    ));
    assert!(Arc::ptr_eq(
        &files.read_file(FROZEN_FILES[0]).unwrap(),
        &font
    ));
    assert!(files
        .read_file("../fonts/ReadMDSansSC-Regular.ttf")
        .is_err());
    std::fs::remove_dir_all(directory.path().join("fonts")).unwrap();
    assert!(Arc::ptr_eq(
        &files.read_face("ReadMD Serif SC", true).unwrap(),
        &font
    ));
    assert!(!files.read_file(FROZEN_FILES[4]).unwrap().is_empty());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn desktop_resource_reads_keep_existing_live_path_behavior() {
    let directory = tempfile::tempdir().unwrap();
    let mut files = resources(
        directory.path(),
        "desktop",
        Arc::new(CORE_TEXT_FALLBACK.to_vec()),
    );
    files.frozen = None;
    std::fs::create_dir(directory.path().join("fonts")).unwrap();
    std::fs::write(&files.sans, b"before").unwrap();
    assert_eq!(
        files.read_face("ReadMD Sans SC", false).unwrap().as_slice(),
        b"before"
    );
    let replacement = directory.path().join("replacement.ttf");
    std::fs::write(&replacement, b"after").unwrap();
    std::fs::rename(&replacement, &files.sans).unwrap();
    assert_eq!(
        files.read_file(FROZEN_FILES[0]).unwrap().as_slice(),
        b"after"
    );
    assert!(files.read_file("../unrelated").is_err());
}

#[test]
fn frozen_inventory_and_byte_budgets_are_checked_without_path_fallback() {
    let mut files = BTreeMap::new();
    for name in FROZEN_FILES {
        files.insert(name.to_string(), Arc::new(Vec::new()));
    }
    let removed = files.remove(FROZEN_FILES[0]).unwrap();
    assert!(FrozenFiles::new(files.clone()).is_err());
    files.insert(FROZEN_FILES[0].into(), removed);
    files.insert("unreviewed.ttf".into(), Arc::new(Vec::new()));
    assert!(FrozenFiles::new(files.clone()).is_err());
    files.remove("unreviewed.ttf");
    files.insert(
        FROZEN_FILES[0].into(),
        Arc::new(vec![0; 16 * 1024 * 1024 + 1]),
    );
    assert!(FrozenFiles::new(files.clone()).is_err());
    let maximum = Arc::new(vec![0; 16 * 1024 * 1024]);
    for name in &FROZEN_FILES[..4] {
        files.insert((*name).into(), maximum.clone());
    }
    files.insert(FROZEN_FILES[4].into(), Arc::new(vec![1]));
    assert!(
        FrozenFiles::new(files).is_err(),
        "64 MiB counts every logical file"
    );
}

#[test]
fn pdf_font_sources_keep_exact_frozen_data_after_scope_and_path_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let weak = Arc::downgrade(&font);
    let files = resources(directory.path(), "pdf", font.clone());
    let scope = enter_test(files);
    let (regular, bold) = crate::pdf_fonts::cjk_candidates("ReadMD Sans SC");
    drop(scope);
    std::fs::create_dir(directory.path().join("fonts")).unwrap();
    for name in &FROZEN_FILES[..2] {
        std::fs::write(directory.path().join(name), MATH).unwrap();
    }
    let expected = observed_width(&font, 'A', 12.0);
    drop(font);
    assert!(weak.upgrade().is_some(), "FontSource owns its frozen bytes");
    crate::pdf_fonts::begin_with(regular, bold, crate::pdf_fonts::symbol_candidates());
    struct EndFonts;
    impl Drop for EndFonts {
        fn drop(&mut self) {
            let _ = crate::pdf_fonts::finish();
        }
    }
    let _end = EndFonts;
    for bold in [false, true] {
        let actual = crate::pdf_fonts::advance('A', bold, 12.0).unwrap();
        assert!(
            (actual - expected).abs() < 1e-9,
            "font was reopened after validation"
        );
        // Measuring does not register a glyph for a PDF subset; actually
        // encode it before requiring finish() to produce embedded programs.
        let pieces = crate::pdf_fonts::encode("A", bold, 12.0);
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].face.is_some());
        assert!((pieces[0].advance - expected).abs() < 1e-9);
    }
    let (embedded, warnings) = crate::pdf_fonts::finish().unwrap();
    assert_eq!(
        embedded.fonts.iter().filter(|face| face.is_some()).count(),
        2
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_released(weak);
}

#[test]
fn math_caches_share_frozen_faces_and_release_them_at_scope_exit() {
    let directory = tempfile::tempdir().unwrap();
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let weak = Arc::downgrade(&font);
    let scope = enter_test(resources(directory.path(), "math", font.clone()));
    let before = Arc::strong_count(&font);
    prime_math();
    assert!(
        Arc::strong_count(&font) >= before + 2,
        "TEXT and FACES must share the validated data"
    );
    assert!(
        !directory.path().join("fonts").exists(),
        "math did not need a readable resource path"
    );
    drop(font);
    drop(scope);
    assert_released(weak);
}

#[test]
fn cancelled_math_scope_releases_publication_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let weak = Arc::downgrade(&font);
    let files = resources(directory.path(), "cancelled", font);
    let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let checker = cancelled.clone();
    let result =
        crate::speech::with_cancel(Arc::new(move || checker.load(Ordering::Acquire)), || {
            let _scope = enter_test(files);
            prime_math();
            cancelled.store(true, Ordering::Release);
            crate::publication_budget::capture().check()
        });
    assert_eq!(result.unwrap_err(), "cancelled");
    assert_released(weak);
}

#[test]
fn panic_unwinds_math_scope_and_restores_previous_resources() {
    let directory = tempfile::tempdir().unwrap();
    let previous = current().map(|fonts| fonts.fingerprint.clone());
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let weak = Arc::downgrade(&font);
    let files = resources(directory.path(), "panic", font);
    let result = std::panic::catch_unwind(move || {
        let _scope = enter_test(files);
        prime_math();
        panic!("controlled publication consumer unwind");
    });
    assert!(result.is_err());
    assert_eq!(current().map(|fonts| fonts.fingerprint.clone()), previous);
    assert_released(weak);
}

#[test]
fn nested_math_scopes_release_inner_bytes_and_restore_outer_scope() {
    let directory = tempfile::tempdir().unwrap();
    let outer_font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let outer_weak = Arc::downgrade(&outer_font);
    let outer = enter_test(resources(directory.path(), "outer", outer_font));
    prime_math();
    let inner_font = Arc::new(MATH.to_vec());
    let inner_weak = Arc::downgrade(&inner_font);
    {
        let _inner = enter_test(resources(directory.path(), "inner", inner_font));
        prime_math();
        assert_eq!(current().unwrap().fingerprint, "inner");
    }
    assert_eq!(current().unwrap().fingerprint, "outer");
    assert_released(inner_weak);
    prime_math();
    drop(outer);
    assert_released(outer_weak);
}

#[test]
fn async_worker_enters_its_own_scope_and_releases_frozen_bytes_on_exit() {
    let directory = tempfile::tempdir().unwrap();
    let previous = current().map(|fonts| fonts.fingerprint.clone());
    let font = Arc::new(CORE_TEXT_FALLBACK.to_vec());
    let weak = Arc::downgrade(&font);
    let files = resources(directory.path(), "worker", font);
    std::thread::spawn(move || {
        let _scope = enter_test(files);
        prime_math();
        assert_eq!(current().unwrap().fingerprint, "worker");
    })
    .join()
    .unwrap();
    assert_eq!(current().map(|fonts| fonts.fingerprint.clone()), previous);
    assert_released(weak);
}
