use super::*;
use std::os::unix::fs::PermissionsExt;

struct RestorePermissions(PathBuf, fs::Permissions);
impl Drop for RestorePermissions {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, self.1.clone()).unwrap();
    }
}

#[test]
fn resource_leases_and_worker_limits_work_below_a_search_only_ancestor() {
    let temp = tempfile::tempdir().unwrap();
    let ancestor = temp.path().join("search-only");
    let profile = ancestor.join("profile");
    fs::create_dir_all(&profile).unwrap();
    let _permissions = RestorePermissions(ancestor.clone(), fs::metadata(&ancestor).unwrap().permissions());
    fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o111)).unwrap();
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(fs::read_dir(&ancestor).unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    }

    let first = try_key(&profile, "fonts", Key::Resource, Mode::Shared).unwrap().unwrap();
    let second = try_key(&profile, "fonts", Key::Resource, Mode::Shared).unwrap().unwrap();
    assert!(try_key(&profile, "fonts", Key::Resource, Mode::Exclusive).unwrap().is_none());
    drop((first, second));
    let exclusive = try_key(&profile, "fonts", Key::Resource, Mode::Exclusive).unwrap().unwrap();
    assert!(try_key(&profile, "fonts", Key::Resource, Mode::Shared).unwrap().is_none());
    drop(exclusive);

    check_worker_capacity(&profile, "typst").unwrap();
    let first = super::super::try_worker_slot(&profile, "typst").unwrap().unwrap();
    let second = super::super::try_worker_slot(&profile, "typst").unwrap().unwrap();
    assert!(super::super::try_worker_slot(&profile, "typst").unwrap().is_none());
    assert!(check_worker_capacity(&profile, "typst").is_err());
    drop(first);
    check_worker_capacity(&profile, "typst").unwrap();
    drop(second);
    assert_eq!(fs::metadata(&ancestor).unwrap().permissions().mode() & 0o777, 0o111);
}
