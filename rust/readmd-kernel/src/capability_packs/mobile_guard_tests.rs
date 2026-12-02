//! Exercise the mobile fail-closed policy through the real services on the
//! host's native flock implementation. No environment can enable mobile writes.
use super::*;
use crate::capability_process::{without_managed_mutations,Mode};

fn fixture(legacy:bool)->(tempfile::TempDir,Arc<App>,Spec,Value,PathBuf){
    let root=tempfile::tempdir().unwrap();let data=root.path().join("data");let assets=root.path().join("assets");
    let selected=spec("fonts").unwrap();
    let directory=if legacy{data.join("capabilities/fonts").join(selected.version)}else{root_for(&data,selected).join(selected.version)};
    let lock=tests::fixture(&directory);fs::create_dir_all(assets.join("capabilities")).unwrap();
    fs::write(assets.join("capabilities").join(selected.lock_filename()),serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(assets.join("index.html"),"<!DOCTYPE html>").unwrap();
    let app=Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&data,&data.join("documents"),&assets)).unwrap());
    (root,app,selected,lock,directory)
}
fn bytes_under(root:&Path)->BTreeMap<PathBuf,Vec<u8>>{
    fn walk(base:&Path,path:&Path,out:&mut BTreeMap<PathBuf,Vec<u8>>){
        for entry in fs::read_dir(path).unwrap(){let path=entry.unwrap().path();
            if path.is_dir(){walk(base,&path,out);}else{out.insert(path.strip_prefix(base).unwrap().to_path_buf(),fs::read(path).unwrap());}
        }
    }
    let mut result=BTreeMap::new();walk(root,root,&mut result);result
}
fn unsupported<T>(result:ApiResult<T>){
    let error=result.err().expect("an unsupported mutation succeeded");
    assert_eq!(error.status,422);assert_eq!(error.code,"capability_install_failed");
    assert_eq!(error.payload()["reason"],"managed_mutation_unsupported");
}

#[test]
fn mobile_policy_rejects_all_public_write_routes_and_preserves_packages_and_upload_recovery(){
    let(_root,app,selected,lock,directory)=fixture(false);let capabilities=app.paths.data_dir.join("capabilities");
    let old_upload=crate::capability_store::root(&app.paths.data_dir).join("transfers").join(format!("upload-{}",uuid::Uuid::new_v4()));
    fs::create_dir_all(&old_upload).unwrap();fs::write(old_upload.join("owner.lock"),b"ReadMD capability upload v1\n").unwrap();
    fs::write(old_upload.join("body.readmd-pack"),b"retain old transfer").unwrap();let before=bytes_under(&capabilities);
    without_managed_mutations(||{
        for action in ["install","uninstall","repair","download","import","uninstall_start","upload_start","upload_finish"]{
            let(status,result)=crate::server::call_in_process(&app,"POST","/api/capabilities/packs",Some(&json!({"action":action,"id":"fonts"})));
            assert_eq!(status,422,"{action}: {result}");assert_eq!(result["reason"],"managed_mutation_unsupported","{action}: {result}");
        }
        for route in ["/api/capabilities/upload","/api/capabilities/upload/chunk"]{
            let(status,result)=crate::server::call_in_process(&app,"POST",route,Some(&json!({})));
            assert_eq!(status,422,"{route}: {result}");assert_eq!(result["reason"],"managed_mutation_unsupported");
        }
        unsupported(install_bytes(&app,b"unparsed payload","fonts"));
        unsupported(install_file(&app,Path::new("missing-pack"),"fonts",&InstallHooks::direct()));
        unsupported(legacy::disable(&app.paths.data_dir,selected,&lock));
        unsupported(staging::Stage::create(directory.parent().unwrap(),&lock));
        unsupported(replacement::commit(&directory.with_extension("missing-stage"),&directory,&lock));
        unsupported(transaction::remove_checked(&directory,&lock,&||Ok(()),&ignore_progress,&||Ok(())));
        unsupported(space::check(directory.parent().unwrap(),&lock));unsupported(space::verify(&None));
        crate::capability_delivery::cleanup_uploads(&app.paths.data_dir);
        assert_eq!(bytes_under(&capabilities),before);
    });
}

#[test]
fn mobile_policy_keeps_verified_shared_leases_and_does_not_mistake_inert_files_for_ready_fonts(){
    let(_root,app,selected,lock,directory)=fixture(false);let before=bytes_under(&directory);
    without_managed_mutations(||{
        let first=lease(&app.paths.data_dir,&app.paths.assets_dir,"fonts").unwrap();
        let second=lease(&app.paths.data_dir,&app.paths.assets_dir,"fonts").unwrap();
        assert!(crate::capability_process::try_acquire(&app.paths.data_dir,"fonts",Mode::Exclusive).unwrap().is_none());
        drop((first,second));
        let(status,result)=crate::server::call_in_process(&app,"POST","/api/capabilities/packs",Some(&json!({"action":"status","id":"fonts"})));
        assert_eq!(status,200,"{result}");assert_eq!(result["ready"],false);assert!(!ready(&app,"fonts"));
        validate(&directory,&lock).unwrap();assert_eq!(bytes_under(&directory),before);
        assert!(!root_for(&app.paths.data_dir,selected).join("legacy-migration-v1.json").exists());
    });
}

#[test]
fn mobile_policy_preserves_each_pending_journal_before_status_lease_or_recovery(){
    for(prefix,journal)in [("remove-txn-","removal-v1.json"),("install-txn-","replacement-v1.json"),("stage-txn-","staging-v1.json")]{
        let(_root,app,selected,lock,directory)=fixture(false);let parent=directory.parent().unwrap();
        let pending=parent.join(format!("{prefix}{}",uuid::Uuid::new_v4()));fs::create_dir(&pending).unwrap();
        fs::write(pending.join(journal),b"preserve journal for a capable writer").unwrap();let before=bytes_under(parent);
        without_managed_mutations(||{
            unsupported(recover_locked(&app.paths.data_dir,&app.paths.assets_dir,selected,&lock,&||Ok(())));
            unsupported(lease(&app.paths.data_dir,&app.paths.assets_dir,"fonts"));
            unsupported(runtime_revision_checked(&app.paths.data_dir,&app.paths.assets_dir,"fonts",&||Ok(())));
            let(status,result)=crate::server::call_in_process(&app,"POST","/api/capabilities/packs",Some(&json!({"action":"status","id":"fonts"})));
            assert_eq!(status,422,"{result}");assert_eq!(result["reason"],"managed_mutation_unsupported");assert!(!ready(&app,"fonts"));
            let trusted=history::Trusted::only(&lock).unwrap();
            match prefix{
                "remove-txn-"=>unsupported(transaction::recover_trusted(parent,&trusted,&||Ok(()))),
                "install-txn-"=>unsupported(replacement::recover_trusted(parent,&trusted,&||Ok(()))),
                _=>unsupported(staging::recover_trusted(parent,&trusted,&||Ok(()))),
            }
            assert_eq!(bytes_under(parent),before);
        });
    }
}

#[test]
fn mobile_policy_refuses_automatic_legacy_migration_before_creating_a_new_pack_or_receipt(){
    let(_root,app,selected,lock,origin)=fixture(true);let before=bytes_under(&origin);
    without_managed_mutations(||{
        unsupported(legacy::migrate(&app.paths.data_dir,selected,&lock,&||Ok(())));
        unsupported(prepare_legacy_access(&app.paths.data_dir,&app.paths.assets_dir,selected,&lock,&||Ok(())));
        unsupported(lease(&app.paths.data_dir,&app.paths.assets_dir,"fonts"));
        let(status,result)=crate::server::call_in_process(&app,"POST","/api/capabilities/packs",Some(&json!({"action":"status","id":"fonts"})));
        assert_eq!(status,422,"{result}");assert_eq!(result["reason"],"managed_mutation_unsupported");
        assert_eq!(bytes_under(&origin),before);assert!(!root_for(&app.paths.data_dir,selected).exists());
    });
}
