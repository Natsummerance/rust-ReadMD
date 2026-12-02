use super::*;
use std::{
    fs,
    os::unix::fs::{symlink, FileTypeExt},
};

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    from: Directory,
    to: Directory,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        fs::create_dir(root.join("from")).unwrap();
        fs::create_dir(root.join("to")).unwrap();
        fs::write(root.join("unrelated"), b"unrelated bytes must survive").unwrap();
        let from = Directory::open(&root.join("from")).unwrap();
        let to = Directory::open(&root.join("to")).unwrap();
        Self {
            _temp: temp,
            root,
            from,
            to,
        }
    }
    fn check_unrelated(&self) {
        assert_eq!(
            fs::read(self.root.join("unrelated")).unwrap(),
            b"unrelated bytes must survive"
        );
    }
}

#[test]
fn an_occupant_created_in_the_final_syscall_window_is_never_overwritten() {
    for kind in ["file", "directory", "link", "dangling-link"] {
        let f = Fixture::new();
        let source = f.from.path().join("source");
        let target = f.to.path().join("target");
        fs::write(&source, b"source bytes").unwrap();
        let result = f.from.move_noreplace_with(
            OsStr::new("source"),
            &f.to,
            OsStr::new("target"),
            || match kind {
                "file" => fs::write(&target, b"concurrent occupant").unwrap(),
                "directory" => {
                    fs::create_dir(&target).unwrap();
                    fs::write(target.join("owned-by-another"), b"directory occupant").unwrap();
                }
                "link" => symlink(f.root.join("unrelated"), &target).unwrap(),
                "dangling-link" => symlink(f.root.join("absent"), &target).unwrap(),
                _ => unreachable!(),
            },
            rename_noreplace,
        );
        assert!(result.is_err(), "replaced {kind}");
        assert_eq!(fs::read(&source).unwrap(), b"source bytes");
        match kind {
            "file" => assert_eq!(fs::read(&target).unwrap(), b"concurrent occupant"),
            "directory" => assert_eq!(
                fs::read(target.join("owned-by-another")).unwrap(),
                b"directory occupant"
            ),
            "link" => assert_eq!(fs::read_link(&target).unwrap(), f.root.join("unrelated")),
            "dangling-link" => assert_eq!(fs::read_link(&target).unwrap(), f.root.join("absent")),
            _ => unreachable!(),
        }
        f.check_unrelated();
    }
}

#[test]
fn a_concurrent_empty_directory_is_not_replaced_by_a_source_directory() {
    let f = Fixture::new();
    let source = f.from.path().join("source");
    let target = f.to.path().join("target");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("known"), b"source bytes").unwrap();
    fs::write(source.join("unknown"), b"unknown source bytes").unwrap();
    let occupant = std::cell::RefCell::new(None);
    let result = f.from.move_noreplace_with(
        OsStr::new("source"),
        &f.to,
        OsStr::new("target"),
        || {
            fs::create_dir(&target).unwrap();
            *occupant.borrow_mut() = Some(File::open(&target).unwrap());
        },
        rename_noreplace,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(source.join("known")).unwrap(), b"source bytes");
    assert_eq!(
        fs::read(source.join("unknown")).unwrap(),
        b"unknown source bytes"
    );
    assert_eq!(
        identity(occupant.borrow().as_ref().unwrap()).unwrap(),
        identity(&File::open(&target).unwrap()).unwrap()
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    f.check_unrelated();
}

#[test]
fn concurrent_moves_have_one_winner_and_keep_every_losing_source() {
    use std::sync::{Arc, Barrier};
    let f = Fixture::new();
    let barrier = Arc::new(Barrier::new(12));
    let workers = (0..12)
        .map(|index| {
            let name = format!("source-{index}");
            let bytes = format!("distinct source bytes {index}");
            fs::write(f.from.path().join(&name), bytes.as_bytes()).unwrap();
            let (from, to, barrier) = (f.from.clone(), f.to.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                let moved = from
                    .move_noreplace(OsStr::new(&name), &to, OsStr::new("winner"))
                    .is_ok();
                (name, bytes, moved)
            })
        })
        .collect::<Vec<_>>();
    let results = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|row| row.2).count(), 1);
    for (name, bytes, moved) in results {
        if moved {
            assert!(!f.from.path().join(name).exists());
            assert_eq!(
                fs::read(f.to.path().join("winner")).unwrap(),
                bytes.as_bytes()
            );
        } else {
            assert_eq!(
                fs::read(f.from.path().join(name)).unwrap(),
                bytes.as_bytes()
            );
        }
    }
    f.check_unrelated();
}

#[test]
fn replacing_either_parent_after_validation_cannot_redirect_the_move() {
    for replace_source in [false, true] {
        let f = Fixture::new();
        fs::write(f.from.path().join("source"), b"held source bytes").unwrap();
        let outside = f.root.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("source"), b"foreign source").unwrap();
        fs::write(outside.join("target"), b"foreign target").unwrap();
        let replaced = if replace_source {
            f.from.path()
        } else {
            f.to.path()
        };
        let retained = f.root.join("retained-parent");
        let result = f.from.move_noreplace_with(
            OsStr::new("source"),
            &f.to,
            OsStr::new("target"),
            || {
                fs::rename(replaced, &retained).unwrap();
                symlink(&outside, replaced).unwrap();
            },
            rename_noreplace,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(outside.join("source")).unwrap(), b"foreign source");
        assert_eq!(fs::read(outside.join("target")).unwrap(), b"foreign target");
        let actual_target = if replace_source {
            f.to.path().join("target")
        } else {
            retained.join("target")
        };
        assert_eq!(fs::read(actual_target).unwrap(), b"held source bytes");
        assert_eq!(fs::read_link(replaced).unwrap(), outside);
        f.check_unrelated();
    }
}

#[test]
fn a_replaced_source_is_retained_without_following_or_deleting_the_link() {
    let f = Fixture::new();
    let source = f.from.path().join("source");
    let retained = f.from.path().join("original-retained");
    fs::write(&source, b"original source").unwrap();
    let result = f.from.move_noreplace_with(
        OsStr::new("source"),
        &f.to,
        OsStr::new("target"),
        || {
            fs::rename(&source, &retained).unwrap();
            symlink(f.root.join("unrelated"), &source).unwrap();
        },
        rename_noreplace,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(&retained).unwrap(), b"original source");
    assert_eq!(
        fs::read_link(f.to.path().join("target")).unwrap(),
        f.root.join("unrelated")
    );
    f.check_unrelated();
}

#[test]
fn an_unavailable_native_move_never_falls_back_to_rename_copy_or_delete() {
    for errno in [libc::ENOSYS, libc::EOPNOTSUPP, libc::EXDEV] {
        let f = Fixture::new();
        fs::write(f.from.path().join("source"), b"source bytes").unwrap();
        let result = f.from.move_noreplace_with(
            OsStr::new("source"),
            &f.to,
            OsStr::new("target"),
            || {},
            |_, _, _, _| Err(io::Error::from_raw_os_error(errno)),
        );
        assert_eq!(result.unwrap_err().raw_os_error(), Some(errno));
        assert_eq!(
            fs::read(f.from.path().join("source")).unwrap(),
            b"source bytes"
        );
        assert_eq!(fs::read_dir(f.to.path()).unwrap().count(), 0);
        f.check_unrelated();
    }
}

#[test]
fn source_links_and_special_files_are_rejected_without_touching_their_targets() {
    let f = Fixture::new();
    symlink(f.root.join("unrelated"), f.from.path().join("link")).unwrap();
    assert!(f
        .from
        .move_noreplace(OsStr::new("link"), &f.to, OsStr::new("target"))
        .is_err());
    assert_eq!(
        fs::read_link(f.from.path().join("link")).unwrap(),
        f.root.join("unrelated")
    );
    let pipe = CString::new(f.from.path().join("pipe").as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    assert!(f
        .from
        .move_noreplace(OsStr::new("pipe"), &f.to, OsStr::new("target"))
        .is_err());
    assert!(fs::symlink_metadata(f.from.path().join("pipe"))
        .unwrap()
        .file_type()
        .is_fifo());
    assert_eq!(fs::read_dir(f.to.path()).unwrap().count(), 0);
    f.check_unrelated();
}

#[test]
fn unicode_leaf_names_move_between_distinct_verified_parents() {
    let f = Fixture::new();
    let name = OsStr::new("字体包 来源");
    let target = OsStr::new("字体包 目标");
    fs::write(f.from.path().join(name), b"unicode source").unwrap();
    f.from.move_noreplace(name, &f.to, target).unwrap();
    assert!(!f.from.path().join(name).exists());
    assert_eq!(
        fs::read(f.to.path().join(target)).unwrap(),
        b"unicode source"
    );
    f.check_unrelated();
}

// APFS rejects malformed UTF-8 names before the move primitive can run.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn non_utf8_leaf_names_move_between_distinct_verified_parents() {
    let f = Fixture::new();
    let name = OsStr::from_bytes(b"source-\xff");
    let target = OsStr::from_bytes(b"target-\xfe");
    fs::write(f.from.path().join(name), b"raw byte source").unwrap();
    f.from.move_noreplace(name, &f.to, target).unwrap();
    assert!(!f.from.path().join(name).exists());
    assert_eq!(
        fs::read(f.to.path().join(target)).unwrap(),
        b"raw byte source"
    );
    f.check_unrelated();
}
