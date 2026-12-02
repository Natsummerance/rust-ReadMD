//! The native host supplies one OS-owned App container for all profiles. A
//! process cannot rebind it later or silently fall back to HOME/data_dir. This
//! primitive alone does not enable managed mutations or certify volume space.
use super::*;
use crate::server::AnchoredDirectory as Directory;
use std::sync::Mutex;

const COMPONENTS:&[&str]=&["shared-install-admission-v1"];
struct Root{directory:Directory,identity:(u64,u64)}
impl Root{
    fn open(path:&Path)->ApiResult<Self>{
        // Native code resolves OS aliases before injection. Never follow a
        // mutable symlink here, even for the selected root or its ancestors.
        let directory=Directory::open(path).map_err(|_|invalid_namespace())?;
        let metadata=directory.witness().and_then(|file|file.metadata()).map_err(|_|invalid_namespace())?;
        if metadata.uid()!=unsafe{libc::geteuid()}{return Err(invalid_namespace());}
        let root=Self{directory,identity:(metadata.dev(),metadata.ino())};root.verify()?;Ok(root)
    }
    fn verify(&self)->ApiResult<()>{
        let metadata=self.directory.witness().and_then(|file|file.metadata()).map_err(|_|invalid_namespace())?;
        if !self.directory.still_named()||metadata.uid()!=unsafe{libc::geteuid()}||self.identity!=(metadata.dev(),metadata.ino()){
            return Err(invalid_namespace());
        }
        Ok(())
    }
}
struct Namespace{root:Mutex<Option<Root>>}
impl Namespace{
    const fn new()->Self{Self{root:Mutex::new(None)}}
    fn configure(&self,path:&Path)->ApiResult<()>{
        let candidate=Root::open(path)?;
        let mut state=self.root.lock().map_err(|_|invalid_namespace())?;
        if let Some(root)=state.as_ref(){
            root.verify()?;
            if root.identity!=candidate.identity||root.directory.path()!=candidate.directory.path(){return Err(invalid_namespace());}
        }else{
            candidate.verify()?;*state=Some(candidate);
        }
        Ok(())
    }
    fn acquire(&self)->ApiResult<Admission>{self.acquire_with(||{})}
    // A private boundary makes root replacement before the first mkdir/open
    // reproducible. No native/API caller can supply this callback.
    fn acquire_with(&self,after_snapshot:impl FnOnce())->ApiResult<Admission>{
        let directory={
            let state=self.root.lock().map_err(|_|invalid_namespace())?;
            let root=state.as_ref().ok_or_else(||ApiError::new(422,"capability_install_failed").noted("reason","space_admission_root_unconfigured"))?;
            root.verify()?;root.directory.clone()
        };
        after_snapshot();
        Admission::at_namespace(directory.path().to_path_buf(),COMPONENTS,directory)
    }
}
static NAMESPACE:Namespace=Namespace::new();
pub(super) fn configure(root:&Path)->ApiResult<()>{NAMESPACE.configure(root)}
pub(super) fn acquire()->ApiResult<Admission>{NAMESPACE.acquire()}

#[cfg(test)]
mod tests;
