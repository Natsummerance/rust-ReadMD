use super::*;
use std::os::unix::fs::symlink;

#[test]
fn transaction_moves_files_and_nonempty_directories_across_verified_parents() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (from, to) = (root.join("from"), root.join("to"));
    fs::create_dir(&from).unwrap();
    fs::create_dir(&to).unwrap();
    fs::write(root.join("unrelated"), b"unrelated").unwrap();
    fs::write(from.join("file"), b"file source").unwrap();
    super::super::move_checked(&from.join("file"), &to.join("moved-file")).unwrap();
    assert!(!from.join("file").exists());
    assert_eq!(fs::read(to.join("moved-file")).unwrap(), b"file source");
    fs::create_dir(from.join("directory")).unwrap();
    fs::write(from.join("directory/planned"), b"planned bytes").unwrap();
    fs::write(
        from.join("directory/unknown"),
        b"unknown bytes must survive",
    )
    .unwrap();
    super::super::move_checked(&from.join("directory"), &to.join("moved-directory")).unwrap();
    assert!(!from.join("directory").exists());
    assert_eq!(
        fs::read(to.join("moved-directory/planned")).unwrap(),
        b"planned bytes"
    );
    assert_eq!(
        fs::read(to.join("moved-directory/unknown")).unwrap(),
        b"unknown bytes must survive"
    );
    assert_eq!(fs::read(root.join("unrelated")).unwrap(), b"unrelated");
}

#[test]
fn every_existing_destination_type_preserves_source_and_occupant_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::write(&source, b"source").unwrap();
    fs::write(root.join("file"), b"occupant").unwrap();
    fs::create_dir(root.join("directory")).unwrap();
    fs::write(root.join("directory/unknown"), b"unknown occupant").unwrap();
    symlink(root.join("file"), root.join("link")).unwrap();
    symlink(root.join("missing"), root.join("dangling")).unwrap();
    for target in ["file", "directory", "link", "dangling"] {
        assert!(super::super::move_checked(&source, &root.join(target)).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"source");
        assert_eq!(fs::read(root.join("file")).unwrap(), b"occupant");
        assert_eq!(
            fs::read(root.join("directory/unknown")).unwrap(),
            b"unknown occupant"
        );
        assert_eq!(fs::read_link(root.join("link")).unwrap(), root.join("file"));
        assert_eq!(
            fs::read_link(root.join("dangling")).unwrap(),
            root.join("missing")
        );
    }
}

#[test]
fn only_the_host_root_is_normalized_and_managed_parent_links_remain_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let data = root.join("profile");
    fs::create_dir(&data).unwrap();
    let host_alias = root.join("trusted-host-selection");
    symlink(&data, &host_alias).unwrap();
    let managed = managed_parent(&host_alias, spec("fonts").unwrap(), true).unwrap();
    fs::create_dir(managed.join("from")).unwrap();
    fs::create_dir(managed.join("to")).unwrap();
    fs::write(managed.join("from/source"), b"source").unwrap();
    super::super::move_checked(&managed.join("from/source"), &managed.join("to/target")).unwrap();
    assert_eq!(fs::read(managed.join("to/target")).unwrap(), b"source");
    symlink(managed.join("to"), managed.join("redirected")).unwrap();
    fs::write(managed.join("from/second"), b"second source").unwrap();
    assert!(super::super::move_checked(
        &managed.join("from/second"),
        &managed.join("redirected/foreign")
    )
    .is_err());
    assert!(super::super::move_checked(
        &managed.join("redirected/target"),
        &managed.join("from/foreign")
    )
    .is_err());
    assert_eq!(
        fs::read(managed.join("from/second")).unwrap(),
        b"second source"
    );
    assert_eq!(fs::read(managed.join("to/target")).unwrap(), b"source");
    assert!(!managed.join("to/foreign").exists());
    assert!(!managed.join("from/foreign").exists());
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[test]
fn apple_system_alias_is_verified_and_unexpected_alias_witnesses_are_rejected() {
    let temp = tempfile::Builder::new()
        .prefix("readmd-move-")
        .tempdir_in("/tmp")
        .unwrap();
    fs::write(temp.path().join("source"), b"system alias source").unwrap();
    super::super::move_checked(&temp.path().join("source"), &temp.path().join("target")).unwrap();
    assert_eq!(
        fs::read(temp.path().join("target")).unwrap(),
        b"system alias source"
    );
    assert_eq!(
        lookup(temp.path()).unwrap(),
        temp.path().canonicalize().unwrap()
    );
    let expected = Path::new("/private/tmp");
    assert!(trusted_alias(true, 0, expected, expected));
    assert!(!trusted_alias(true, 501, expected, expected));
    assert!(!trusted_alias(false, 0, expected, expected));
    assert!(!trusted_alias(
        true,
        0,
        Path::new("/private/foreign"),
        expected
    ));
    assert!(!trusted_alias(
        true,
        0,
        Path::new("/private/other/../tmp"),
        expected
    ));
}
