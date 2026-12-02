use super::*;
use std::os::unix::{fs::symlink,io::AsRawFd};

fn root()->tempfile::TempDir{
    tempfile::Builder::new().prefix("mobile-admission-").tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
#[test]
fn configuration_is_read_only_and_missing_invalid_or_symlinked_roots_have_no_fallback(){
    let root=root();let outside=root.path().join("outside");fs::create_dir(&outside).unwrap();
    let namespace=Namespace::new();
    assert_eq!(namespace.acquire().err().unwrap().payload()["reason"],"space_admission_root_unconfigured");
    assert!(namespace.configure(Path::new("relative")).is_err());
    assert!(namespace.configure(&root.path().join("missing")).is_err());
    let file=root.path().join("file");fs::write(&file,b"keep").unwrap();assert!(namespace.configure(&file).is_err());
    let alias=root.path().join("alias");symlink(&outside,&alias).unwrap();
    assert!(namespace.configure(&alias).is_err());
    let child=outside.join("child");fs::create_dir(&child).unwrap();
    assert!(namespace.configure(&alias.join("child")).is_err());
    assert_eq!(namespace.acquire().err().unwrap().payload()["reason"],"space_admission_root_unconfigured");
    namespace.configure(&outside).unwrap();assert_eq!(fs::read_dir(&outside).unwrap().count(),1);
    assert_eq!(fs::read(&file).unwrap(),b"keep");assert!(!root.path().join(COMPONENTS[0]).exists());
}
#[test]
fn native_root_is_immutable_and_all_profiles_share_one_real_exclusive_gate(){
    let root=root();let namespace=Namespace::new();namespace.configure(root.path()).unwrap();
    namespace.configure(root.path()).unwrap();assert_eq!(fs::read_dir(root.path()).unwrap().count(),0);
    let other=root.path().join("other");fs::create_dir(&other).unwrap();assert!(namespace.configure(&other).is_err());
    assert_eq!(fs::read_dir(&other).unwrap().count(),0);
    let a=root.path().join("profile-a");let b=root.path().join("profile-b");fs::create_dir(&a).unwrap();fs::create_dir(&b).unwrap();
    let admission=namespace.acquire().unwrap();let second_process_namespace=Namespace::new();second_process_namespace.configure(root.path()).unwrap();
    assert_eq!(second_process_namespace.acquire().err().unwrap().code,"capability_install_busy");
    let reader=try_acquire(&b,"fonts",Mode::Shared).unwrap().unwrap();admission.verify().unwrap();
    let flags=unsafe{libc::fcntl(admission.guard._file.as_raw_fd(),libc::F_GETFD)};assert!(flags>=0);assert_ne!(flags&libc::FD_CLOEXEC,0);
    assert_eq!(fs::read_dir(&a).unwrap().count(),0);assert!(!b.join(COMPONENTS[0]).exists());
    let identity=admission.guard._file.metadata().unwrap();let identity=(identity.dev(),identity.ino());
    drop((admission,reader));let again=second_process_namespace.acquire().unwrap();
    let metadata=again.guard._file.metadata().unwrap();assert_eq!((metadata.dev(),metadata.ino()),identity);
}
#[test]
fn concurrent_native_configuration_cannot_split_one_process_into_two_namespaces(){
    use std::sync::{Arc,Barrier};
    let root=root();let namespace=Arc::new(Namespace::new());let start=Arc::new(Barrier::new(3));
    let paths=[root.path().join("first"),root.path().join("second")];for path in &paths{fs::create_dir(path).unwrap();}
    let threads=paths.iter().map(|path|{
        let path=path.clone();let namespace=namespace.clone();let start=start.clone();
        std::thread::spawn(move||{start.wait();namespace.configure(&path).is_ok()})
    }).collect::<Vec<_>>();
    start.wait();let configured=threads.into_iter().map(|thread|thread.join().unwrap()).collect::<Vec<_>>();
    assert_eq!(configured.iter().filter(|configured|**configured).count(),1);
    for path in &paths{assert_eq!(fs::read_dir(path).unwrap().count(),0);}
    let admission=namespace.acquire().unwrap();let winner=configured.iter().position(|configured|*configured).unwrap();
    assert!(admission.file_path.starts_with(&paths[winner]));
}
#[test]
fn root_replacement_after_snapshot_cannot_create_a_lock_in_an_external_or_replacement_tree(){
    for parent in [false,true]{for redirect in [false,true]{
        let root=root();let base=root.path().join("parent");let app=base.join("app");fs::create_dir_all(&app).unwrap();
        let outside=root.path().join("outside");let outside_app=if parent{outside.join("app")}else{outside.clone()};fs::create_dir_all(&outside_app).unwrap();
        let sentinel=outside_app.join("sentinel");fs::write(&sentinel,b"keep").unwrap();
        let namespace=Namespace::new();namespace.configure(&app).unwrap();
        let replaced=if parent{base}else{app.clone()};let retained=replaced.with_extension("retained");
        let result=namespace.acquire_with(||{
            fs::rename(&replaced,&retained).unwrap();
            if redirect{symlink(&outside,&replaced).unwrap();}
            else{fs::create_dir_all(if parent{replaced.join("app")}else{replaced.clone()}).unwrap();}
        });
        assert!(result.is_err());assert!(!app.join(COMPONENTS[0]).exists());
        assert!(!outside_app.join(COMPONENTS[0]).exists());assert_eq!(fs::read(&sentinel).unwrap(),b"keep");
        let retained_app=if parent{retained.join("app")}else{retained};assert_eq!(fs::read_dir(retained_app).unwrap().count(),0);
    }}
}
#[test]
fn held_admission_rejects_an_ancestor_alias_even_if_the_named_leaf_inode_is_unchanged(){
    let root=root();let parent=root.path().join("parent");let app=parent.join("app");fs::create_dir_all(&app).unwrap();
    let namespace=Namespace::new();namespace.configure(&app).unwrap();let admission=namespace.acquire().unwrap();
    let retained=root.path().join("retained");fs::rename(&parent,&retained).unwrap();symlink(&retained,&parent).unwrap();
    assert!(admission.verify().is_err());assert!(namespace.acquire().is_err());assert!(namespace.configure(&app).is_err());
    assert_eq!(fs::read(retained.join("app").join(COMPONENTS[0]).join("writers.lock")).unwrap(),b"");
}
#[test]
fn shared_lock_hardlinks_symlinks_unknown_contents_and_redirected_directories_are_retained(){
    for case in ["hardlink","symlink","nonempty","directory_symlink"]{
        let root=root();let namespace=Namespace::new();namespace.configure(root.path()).unwrap();let admission=namespace.acquire().unwrap();
        let path=admission.file_path.clone();drop(admission);
        let outside=root.path().join("outside");fs::create_dir(&outside).unwrap();let sentinel=outside.join("sentinel");fs::write(&sentinel,b"keep").unwrap();
        match case{
            "hardlink"=>fs::hard_link(&path,outside.join("alias")).unwrap(),
            "symlink"=>{fs::remove_file(&path).unwrap();symlink(&sentinel,&path).unwrap();},
            "nonempty"=>fs::write(&path,b"unknown occupant").unwrap(),
            "directory_symlink"=>{let directory=path.parent().unwrap();fs::rename(directory,directory.with_extension("retained")).unwrap();symlink(&outside,directory).unwrap();},
            _=>unreachable!(),
        }
        assert!(namespace.acquire().is_err(),"{case}");assert_eq!(fs::read(&sentinel).unwrap(),b"keep");
        if case=="nonempty"{assert_eq!(fs::read(&path).unwrap(),b"unknown occupant");}
        if case=="hardlink"{assert_eq!(fs::read(outside.join("alias")).unwrap(),b"");}
        assert!(!outside.join("writers.lock").exists());
    }
}
#[cfg(any(target_os="macos",target_os="linux"))]
#[test]
fn injected_roots_coordinate_across_process_profiles_and_release_after_termination(){
    use std::{process::{Command,Stdio},time::{Duration,Instant}};
    const CHILD:&str="READMD_MOBILE_SHARED_ADMISSION_TEST_ROOT";
    if let Some(path)=std::env::var_os(CHILD){
        let path=PathBuf::from(path);configure_mobile_root(&path).unwrap();
        let _admission=acquire().unwrap();fs::write(path.join("ready"),b"ready").unwrap();
        loop{std::thread::sleep(Duration::from_millis(25));}
    }
    struct Child(std::process::Child);
    impl Drop for Child{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let root=root();let mut child=Child(Command::new(std::env::current_exe().unwrap())
        .args(["--exact","capability_process::shared_admission::mobile::tests::injected_roots_coordinate_across_process_profiles_and_release_after_termination","--test-threads=1"])
        .env(CHILD,root.path()).env("READMD_DATA_DIR",root.path().join("child-profile"))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(fs::File::create(root.path().join("child.stderr")).unwrap()).spawn().unwrap());
    let deadline=Instant::now()+Duration::from_secs(10);
    while !root.path().join("ready").is_file(){
        assert!(child.0.try_wait().unwrap().is_none(),"child exited before acquiring admission");
        assert!(Instant::now()<deadline,"child admission timeout");std::thread::sleep(Duration::from_millis(10));
    }
    let namespace=Namespace::new();namespace.configure(root.path()).unwrap();let start=Instant::now();
    assert_eq!(namespace.acquire().err().unwrap().code,"capability_install_busy");assert!(start.elapsed()<Duration::from_millis(200));
    assert!(!root.path().join("child-profile").exists());child.0.kill().unwrap();child.0.wait().unwrap();
    namespace.acquire().unwrap().verify().unwrap();
}
