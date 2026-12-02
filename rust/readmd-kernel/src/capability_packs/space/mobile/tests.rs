use super::*;
use std::os::unix::fs::symlink;

struct Fixture {
    _temp: tempfile::TempDir,
    data: PathBuf,
    managed: PathBuf,
    staging: PathBuf,
    lock: Value,
    body: Vec<u8>,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().canonicalize().unwrap();
        let managed = data
            .join("capabilities")
            .join(crate::capability_store::PROTOCOL)
            .join("fonts");
        let staging = managed.join(format!("install-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(staging.join("fonts")).unwrap();
        let body = b"synthetic font payload with distinct bytes".to_vec();
        let lock = json!({"schema":1,"id":"fonts","version":crate::publication_fonts::VERSION,"platform":"universal","files":[
            {"path":"fonts/a.ttf","size":body.len(),"sha256":hash(&body)},
            {"path":"LICENSE","size":7,"sha256":hash(b"license")},
            {"path":"empty","size":0,"sha256":hash(b"")}
        ]});
        fs::create_dir_all(managed.join(crate::publication_fonts::VERSION)).unwrap();
        fs::write(
            managed
                .join(crate::publication_fonts::VERSION)
                .join("old.ttf"),
            b"installed original",
        )
        .unwrap();
        fs::write(data.join("document.md"), b"synthetic original document").unwrap();
        fs::write(data.join("pending-review.md"), b"synthetic pending review").unwrap();
        Self {
            _temp: temp,
            data,
            managed,
            staging,
            lock,
            body,
        }
    }
    fn admission(&self) -> Admission {
        Admission::read(&self.data, &self.lock).unwrap()
    }
    fn path(&self) -> PathBuf {
        self.staging.join("fonts/a.ttf")
    }
    fn originals(&self) {
        assert_eq!(
            fs::read(
                self.managed
                    .join(crate::publication_fonts::VERSION)
                    .join("old.ttf")
            )
            .unwrap(),
            b"installed original"
        );
        assert_eq!(
            fs::read(self.data.join("document.md")).unwrap(),
            b"synthetic original document"
        );
        assert_eq!(
            fs::read(self.data.join("pending-review.md")).unwrap(),
            b"synthetic pending review"
        );
    }
}

#[test]
fn actual_payload_inode_is_reserved_and_receipt_requires_exact_written_bytes() {
    let f = Fixture::new();
    let mut admission = f.admission();
    assert!(admission.plan().additional_bytes > SAFETY_BYTES);
    assert!(admission.plan().available_bytes.unwrap() >= admission.plan().additional_bytes);
    assert!(admission
        .plan()
        .volume_identity
        .as_deref()
        .unwrap()
        .starts_with("mobile:"));
    let mut output = admission.reserve_file(&f.staging, "fonts/a.ttf").unwrap();
    let metadata = fs::metadata(f.path()).unwrap();
    assert_eq!(
        metadata.len(),
        0,
        "allocation must not create a zero-filled logical tail"
    );
    assert!(metadata.blocks() * 512 >= f.body.len() as u64);
    assert_eq!(metadata.mode() & 0o077, 0);
    output.write_all(&f.body[..9]).unwrap();
    output.write_all(&f.body[9..]).unwrap();
    let receipt = output.finish().unwrap();
    assert_eq!(receipt.relative, "fonts/a.ttf");
    assert_eq!(receipt.bytes, f.body.len() as u64);
    assert_eq!(receipt.sha256, hash(&f.body));
    assert_eq!(
        receipt.manifest_sha256,
        hash(&serde_json::to_vec(&f.lock).unwrap())
    );
    assert_eq!(fs::read(f.path()).unwrap(), f.body);
    assert!(admission.reserve_file(&f.staging, "fonts/a.ttf").is_err());
    let empty = admission
        .reserve_file(&f.staging, "empty")
        .unwrap()
        .finish()
        .unwrap();
    assert_eq!(empty.bytes, 0);
    assert_eq!(fs::read(f.staging.join("empty")).unwrap(), b"");
    f.originals();
}

#[test]
fn quota_and_unsupported_errors_preserve_owned_files_and_all_originals() {
    for (errno, status, reason) in [
        (libc::ENOSPC, 507, "insufficient_space"),
        (libc::EDQUOT, 507, "insufficient_space"),
        (libc::ENOSYS, 422, "space_reservation_unsupported"),
        (libc::EOPNOTSUPP, 422, "space_reservation_unsupported"),
    ] {
        let f = Fixture::new();
        let mut admission = f.admission();
        let error = admission
            .reserve_with(&f.staging, "fonts/a.ttf", |_, _| {
                Err(io::Error::from_raw_os_error(errno))
            })
            .err()
            .unwrap();
        assert_eq!(error.status, status);
        assert_eq!(error.payload()["reason"], reason);
        assert_eq!(error.payload()["retained"], true);
        assert_eq!(fs::read(f.path()).unwrap(), b"");
        assert!(admission.reserve_file(&f.staging, "fonts/a.ttf").is_err());
        f.originals();
    }
}

#[test]
fn sparse_length_or_an_unallocated_success_is_never_a_reservation() {
    for sparse in [false, true] {
        let f = Fixture::new();
        let mut admission = f.admission();
        let error = admission
            .reserve_with(&f.staging, "fonts/a.ttf", |file, size| {
                if sparse {
                    file.set_len(size)?;
                }
                Ok(())
            })
            .err()
            .unwrap();
        assert_eq!(error.payload()["reason"], "space_reservation_unsupported");
        assert_eq!(error.payload()["retained"], true);
        assert_eq!(
            fs::metadata(f.path()).unwrap().len(),
            if sparse { f.body.len() as u64 } else { 0 }
        );
        f.originals();
    }
}

#[test]
fn existing_payload_files_links_and_directories_are_never_opened_for_write() {
    for kind in ["file", "link", "hardlink", "directory"] {
        let f = Fixture::new();
        match kind {
            "file" => fs::write(f.path(), b"unknown occupant").unwrap(),
            "link" => symlink(f.data.join("document.md"), f.path()).unwrap(),
            "hardlink" => fs::hard_link(f.data.join("document.md"), f.path()).unwrap(),
            "directory" => {
                fs::create_dir(f.path()).unwrap();
                fs::write(f.path().join("unknown"), b"unknown directory data").unwrap();
            }
            _ => unreachable!(),
        }
        assert!(f
            .admission()
            .reserve_file(&f.staging, "fonts/a.ttf")
            .is_err());
        match kind {
            "file" => assert_eq!(fs::read(f.path()).unwrap(), b"unknown occupant"),
            "link" | "hardlink" => {
                assert_eq!(fs::read(f.path()).unwrap(), b"synthetic original document")
            }
            "directory" => assert_eq!(
                fs::read(f.path().join("unknown")).unwrap(),
                b"unknown directory data"
            ),
            _ => unreachable!(),
        }
        f.originals();
    }
}

#[test]
fn managed_links_and_parent_replacement_cannot_redirect_allocation_or_cleanup() {
    let f = Fixture::new();
    let mut admission = f.admission();
    let held = f.managed.join("retained-stage");
    let replacement = admission.reserve_with(&f.staging, "fonts/a.ttf", |file, size| {
        native::allocate(file, size)?;
        fs::rename(&f.staging, &held)?;
        fs::create_dir_all(f.staging.join("fonts"))?;
        fs::write(f.path(), b"foreign replacement")?;
        Ok(())
    });
    assert!(replacement.is_err());
    assert_eq!(fs::metadata(held.join("fonts/a.ttf")).unwrap().len(), 0);
    assert!(fs::metadata(held.join("fonts/a.ttf")).unwrap().blocks() * 512 >= f.body.len() as u64);
    assert_eq!(fs::read(f.path()).unwrap(), b"foreign replacement");
    f.originals();

    let f = Fixture::new();
    let outside = f.data.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("sentinel"), b"outside original").unwrap();
    fs::remove_dir(f.staging.join("fonts")).unwrap();
    symlink(&outside, f.staging.join("fonts")).unwrap();
    assert!(f
        .admission()
        .reserve_file(&f.staging, "fonts/a.ttf")
        .is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(
        fs::read(outside.join("sentinel")).unwrap(),
        b"outside original"
    );
    f.originals();
}

#[test]
fn finishing_detects_same_inode_changes_and_does_not_delete_the_changed_bytes() {
    let f = Fixture::new();
    let mut output = f
        .admission()
        .reserve_file(&f.staging, "fonts/a.ttf")
        .unwrap();
    output.write_all(&f.body).unwrap();
    let inode = fs::metadata(f.path()).unwrap().ino();
    let changed = vec![b'X'; f.body.len()];
    fs::write(f.path(), &changed).unwrap();
    assert_eq!(fs::metadata(f.path()).unwrap().ino(), inode);
    let error = output.finish().unwrap_err();
    assert_eq!(error.payload()["reason"], "space_payload_changed");
    assert_eq!(fs::read(f.path()).unwrap(), changed);
    f.originals();
}

#[test]
fn short_overlong_or_cancelled_writes_never_become_a_completion_receipt() {
    let f = Fixture::new();
    let mut output = f
        .admission()
        .reserve_file(&f.staging, "fonts/a.ttf")
        .unwrap();
    assert!(output.write_all(&vec![b'X'; f.body.len() + 1]).is_err());
    assert_eq!(fs::metadata(f.path()).unwrap().len(), 0);
    output.write_all(&f.body[..5]).unwrap();
    let error = output.finish().unwrap_err();
    assert_eq!(error.payload()["reason"], "space_payload_incomplete");
    assert_eq!(fs::read(f.path()).unwrap(), &f.body[..5]);
    f.originals();

    let f = Fixture::new();
    let mut admission = f.admission();
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert!(admission.reserve_file(&f.staging, "fonts/a.ttf").is_err())
    });
    assert!(!f.path().exists());
    let mut output = admission.reserve_file(&f.staging, "fonts/a.ttf").unwrap();
    output.write_all(&f.body[..3]).unwrap();
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert!(
            output.write_all(&f.body[3..]).is_err(),
            "write_all must terminate on cancellation, not retry Interrupted forever"
        );
        assert_eq!(output.finish().unwrap_err().code, "cancelled");
    });
    assert_eq!(fs::read(f.path()).unwrap(), &f.body[..3]);
    f.originals();
}

#[test]
fn dropped_reservations_survive_reopen_and_are_not_adopted_or_deleted() {
    let f = Fixture::new();
    let mut output = f
        .admission()
        .reserve_file(&f.staging, "fonts/a.ttf")
        .unwrap();
    output.write_all(&f.body[..4]).unwrap();
    drop(output);
    let mut reopened = f.admission();
    assert!(reopened.reserve_file(&f.staging, "fonts/a.ttf").is_err());
    assert_eq!(fs::read(f.path()).unwrap(), &f.body[..4]);
    f.originals();
}

#[test]
fn host_aliases_are_normalized_once_but_untrusted_manifests_and_paths_are_rejected() {
    let f = Fixture::new();
    let alias = f.data.join("host-selection");
    symlink(&f.data, &alias).unwrap();
    let mut admission = Admission::read(&alias, &f.lock).unwrap();
    let output = admission.reserve_file(&f.staging, "fonts/a.ttf").unwrap();
    drop(output);
    for field in ["id", "platform", "version"] {
        let mut lock = f.lock.clone();
        lock[field] = json!("untrusted");
        assert!(Admission::read(&f.data, &lock).is_err());
    }
    let mut lock = f.lock.clone();
    lock["files"][0]["executable"] = json!(true);
    assert!(Admission::read(&f.data, &lock).is_err());
    assert!(admission
        .reserve_file(&f.staging, "../document.md")
        .is_err());
    assert!(admission.reserve_file(&f.data, "LICENSE").is_err());
    assert!(native::length(u64::MAX).is_err());
    f.originals();
}

#[test]
fn production_space_entry_points_keep_the_mobile_mutation_gate_closed() {
    let f = Fixture::new();
    crate::capability_process::without_managed_mutations(|| {
        assert_eq!(
            super::super::check(&f.managed, &f.lock)
                .unwrap_err()
                .payload()["reason"],
            "managed_mutation_unsupported"
        );
        assert_eq!(
            super::super::verify(&None).unwrap_err().payload()["reason"],
            "managed_mutation_unsupported"
        );
    });
    assert!(!f.path().exists());
    f.originals();
}
