use super::*;
use std::os::unix::fs::symlink;

#[test]
fn hardlinked_empty_locks_are_rejected_by_resources_workers_and_preflight(){
    let root=tempfile::tempdir().unwrap();
    let(name,directory)=location(root.path(),"fonts",Key::Resource,true).unwrap().unwrap();
    let outside=root.path().join("outside-empty");fs::write(&outside,b"").unwrap();
    fs::hard_link(&outside,directory.path().join(&name)).unwrap();
    assert!(try_key(root.path(),"fonts",Key::Resource,Mode::Shared).is_err());
    assert!(try_key(root.path(),"fonts",Key::Resource,Mode::Exclusive).is_err());
    fs::hard_link(&outside,directory.path().join("typst.worker-0.lock")).unwrap();
    assert!(super::super::try_worker_slot(root.path(),"typst").is_err());
    assert!(check_worker_capacity(root.path(),"typst").is_err());
    assert_eq!(fs::read(outside).unwrap(),b"");
}

#[test]
fn parent_replacement_between_location_and_open_cannot_create_an_external_lock(){
    for level in ["capabilities",crate::capability_store::PROTOCOL,".locks"]{
        for redirect in [true,false]{
          for create in [true,false]{
            let root=tempfile::tempdir().unwrap();let profile=root.path().join("profile");fs::create_dir(&profile).unwrap();
            let(name,directory)=location(&profile,"fonts",Key::Resource,true).unwrap().unwrap();
            let replaced=match level{
                "capabilities"=>profile.join("capabilities"),
                ".locks"=>directory.path().to_path_buf(),
                _=>directory.path().parent().unwrap().to_path_buf(),
            };
            let retained=replaced.with_extension("retained");let outside=root.path().join("outside");
            let suffix=directory.path().strip_prefix(&replaced).unwrap();let outside_locks=outside.join(suffix);
            fs::create_dir_all(&outside_locks).unwrap();let sentinel=outside.join("sentinel");fs::write(&sentinel,b"keep outside").unwrap();
            let result=acquire_with(&directory,&name,Mode::Exclusive,create,||{
                fs::rename(&replaced,&retained).unwrap();
                if redirect{symlink(&outside,&replaced).unwrap();}else{fs::create_dir_all(replaced.join(suffix)).unwrap();}
            },||{});
            assert!(result.is_err(),"{level} redirect={redirect} create={create}");
            assert!(!outside_locks.join(&name).exists());assert_eq!(fs::read(&sentinel).unwrap(),b"keep outside");
            assert!(!replaced.join(suffix).join(&name).exists(),"the replacement namespace must remain untouched");
          }
        }
    }
}

#[test]
fn replacing_or_hardlinking_the_opened_leaf_cannot_bless_a_different_lock_identity(){
    for alias in [true,false]{
        let root=tempfile::tempdir().unwrap();let(name,directory)=location(root.path(),"fonts",Key::Resource,true).unwrap().unwrap();
        let path=directory.path().join(&name);let changed=directory.path().join("changed.lock");
        let result=acquire_with(&directory,&name,Mode::Shared,true,||{},||{
            if alias{fs::hard_link(&path,&changed).unwrap();}
            else{fs::rename(&path,&changed).unwrap();fs::write(&path,b"").unwrap();}
        });
        assert!(result.is_err());assert_eq!(fs::read(&changed).unwrap(),b"");assert_eq!(fs::read(&path).unwrap(),b"");
    }
}
