use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

struct RestorePermissions(PathBuf, fs::Permissions);
impl RestorePermissions {
    fn set(path: &Path, mode: u32) -> Self {
        let original = fs::metadata(path).unwrap().permissions();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        Self(path.to_path_buf(), original)
    }
}
impl Drop for RestorePermissions {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, self.1.clone()).unwrap();
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn search_only_ancestors_allow_verified_moves_without_read_permission() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let ancestor = root.join("search-only");
    let from_path = ancestor.join("from");
    let to_path = ancestor.join("to");
    fs::create_dir_all(&from_path).unwrap();
    fs::create_dir(&to_path).unwrap();
    fs::write(from_path.join("source"), b"preserved source").unwrap();
    fs::write(from_path.join("blocked"), b"losing source").unwrap();
    fs::write(to_path.join("occupied"), b"existing destination").unwrap();
    let _permissions = RestorePermissions::set(&ancestor, 0o111);
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(fs::read_dir(&ancestor).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }

    let from = Directory::open(&from_path).unwrap();
    let to = Directory::open(&to_path).unwrap();
    assert!(from.still_named() && to.still_named());
    assert!(from.witness().unwrap().metadata().unwrap().is_dir());
    let witness = from.witness().unwrap();
    assert_ne!(unsafe { libc::fcntl(witness.as_raw_fd(), libc::F_GETFD) } & libc::FD_CLOEXEC, 0);
    from.move_noreplace(OsStr::new("source"), &to, OsStr::new("moved")).unwrap();
    assert!(!from_path.join("source").exists());
    assert_eq!(fs::read(to_path.join("moved")).unwrap(), b"preserved source");
    assert!(from.move_noreplace(OsStr::new("blocked"), &to, OsStr::new("occupied")).is_err());
    assert_eq!(fs::read(from_path.join("blocked")).unwrap(), b"losing source");
    assert_eq!(fs::read(to_path.join("occupied")).unwrap(), b"existing destination");
    assert_eq!(fs::metadata(&ancestor).unwrap().permissions().mode() & 0o777, 0o111);
}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn search_only_ancestor_does_not_allow_a_replaced_parent_to_redirect_the_move() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let ancestor = root.join("search-only");
    let workspace = ancestor.join("workspace");
    let from_path = workspace.join("from");
    let to_path = workspace.join("to");
    let retained = workspace.join("retained");
    let outside = root.join("outside");
    fs::create_dir_all(&from_path).unwrap();
    fs::create_dir(&to_path).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(from_path.join("source"), b"held source").unwrap();
    fs::write(outside.join("target"), b"foreign destination").unwrap();
    let _permissions = RestorePermissions::set(&ancestor, 0o111);
    let from = Directory::open(&from_path).unwrap();
    let to = Directory::open(&to_path).unwrap();

    let result = from.move_noreplace_with(
        OsStr::new("source"), &to, OsStr::new("target"),
        || {
            fs::rename(&to_path, &retained).unwrap();
            symlink(&outside, &to_path).unwrap();
        },
        rename_noreplace,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(retained.join("target")).unwrap(), b"held source");
    assert_eq!(fs::read(outside.join("target")).unwrap(), b"foreign destination");
    assert_eq!(fs::read_link(&to_path).unwrap(), outside);
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[test]
fn an_unreadable_source_fails_closed_without_changing_bytes_or_permissions() {
    // A privileged runner bypasses the permission boundary under examination.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("unreadable-source permission check requires a non-root runner");
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = root.join("source");
    fs::write(&path, b"unreadable original").unwrap();
    let original = fs::symlink_metadata(&path).unwrap();
    let permissions = RestorePermissions::set(&path, 0);
    assert_eq!(fs::read(&path).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    let directory = Directory::open(&root).unwrap();
    assert!(directory.move_noreplace(OsStr::new("source"), &directory, OsStr::new("target")).is_err());
    let retained = fs::symlink_metadata(&path).unwrap();
    assert_eq!((retained.dev(), retained.ino()), (original.dev(), original.ino()));
    assert_eq!(retained.permissions().mode() & 0o777, 0);
    assert!(!root.join("target").exists());
    drop(permissions);
    assert_eq!(fs::read(path).unwrap(), b"unreadable original");
}
