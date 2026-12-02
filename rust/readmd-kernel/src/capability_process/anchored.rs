//! Reuse upload's descriptor-relative, no-follow directory chain, including
//! Linux/Android O_PATH ancestors. A renamed namespace never redirects a lock create.
use super::*;
use crate::server::AnchoredDirectory as Directory;
use std::os::fd::AsRawFd;

pub(super) fn location(data:&Path,id:&str,key:Key,create:bool)->ApiResult<Option<(String,Directory)>>{
    let name=lock_name(id,key)?;
    // Only the host-selected profile may resolve an OS alias, once.
    let base=match data.canonicalize(){
        Ok(base)=>base,
        Err(error)if !create&&error.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err(invalid()),
    };
    let mut directory=Directory::open(&base).map_err(|_|invalid())?;
    for part in ["capabilities",crate::capability_store::PROTOCOL,".locks"]{
        if !directory.still_named(){return Err(invalid());}
        directory=match if create{directory.child(part,false)}else{directory.existing_child(part)}{
            Ok(child)=>child,
            Err(error)if !create&&error.kind()==std::io::ErrorKind::NotFound=>{
                if !directory.still_named(){return Err(invalid());}
                return Ok(None);
            },
            Err(_)=>return Err(invalid()),
        };
    }
    if !directory.still_named(){return Err(invalid());}
    Ok(Some((name,directory)))
}
fn verify(directory:&Directory,name:&str,file:&fs::File)->ApiResult<()>{
    check_file(file)?;
    if !directory.still_named()||!directory.names_file(name,file).map_err(|_|invalid())?{return Err(invalid());}
    Ok(())
}
pub(super) fn acquire(directory:&Directory,name:&str,mode:Mode,create:bool)->ApiResult<SlotProbe>{
    acquire_with(directory,name,mode,create,||{},||{})
}
// Private boundaries reproduce replacement between validation/open and
// open/lock; no request can supply a path or callback.
fn acquire_with(directory:&Directory,name:&str,mode:Mode,create:bool,
    before_open:impl FnOnce(),after_open:impl FnOnce())->ApiResult<SlotProbe>{
    if !directory.still_named(){return Err(invalid());}
    before_open();
    let file=match directory.open_rw_file(name,create){
        Ok(file)=>file,
        Err(error)if !create&&error.kind()==std::io::ErrorKind::NotFound=>{
            if !directory.still_named(){return Err(invalid());}
            return Ok(SlotProbe::Missing);
        },
        Err(_)=>return Err(invalid()),
    };
    let guard=Guard{_file:file,_directory:Some(directory.clone())};
    after_open();
    verify(directory,name,&guard._file)?;
    let operation=match mode{Mode::Shared=>libc::LOCK_SH,Mode::Exclusive=>libc::LOCK_EX}|libc::LOCK_NB;
    loop{
        if unsafe{libc::flock(guard._file.as_raw_fd(),operation)}==0{break;}
        let error=std::io::Error::last_os_error();
        if error.kind()==std::io::ErrorKind::Interrupted{continue;}
        if error.kind()==std::io::ErrorKind::WouldBlock{
            verify(directory,name,&guard._file)?;
            return Ok(SlotProbe::Busy);
        }
        return Err(invalid());
    }
    // Guard exists before every fallible check, including post-lock checks.
    // Rejection explicitly unlocks even if a fork inherited its descriptor.
    verify(directory,name,&guard._file)?;
    Ok(SlotProbe::Available(guard))
}
pub(super) fn try_key(data:&Path,id:&str,key:Key,mode:Mode)->ApiResult<Option<Guard>>{
    let(name,directory)=location(data,id,key,true)?.ok_or_else(invalid)?;
    try_at(&directory,&name,mode)
}
pub(super) fn try_at(directory:&Directory,name:&str,mode:Mode)->ApiResult<Option<Guard>>{
    match acquire(directory,name,mode,true)?{
        SlotProbe::Available(guard)=>Ok(Some(guard)),SlotProbe::Busy=>Ok(None),SlotProbe::Missing=>Err(invalid()),
    }
}
pub(super) fn check_worker_capacity(data:&Path,id:&str)->ApiResult<()>{
    let busy=worker_busy(id)?;
    let Some((_,directory))=location(data,id,Key::Worker(0),false)? else{return Ok(());};
    for index in 0..WORKER_SLOTS{
        match acquire(&directory,&lock_name(id,Key::Worker(index))?,Mode::Exclusive,false)?{
            SlotProbe::Missing|SlotProbe::Available(_)=>return Ok(()),SlotProbe::Busy=>(),
        }
    }
    Err(ApiError::new(409,busy))
}
pub(super) fn probe_path(path:&Path)->ApiResult<SlotProbe>{
    let directory=Directory::open(path.parent().ok_or_else(invalid)?).map_err(|_|invalid())?;
    acquire(&directory,path.file_name().and_then(|name|name.to_str()).ok_or_else(invalid)?,Mode::Exclusive,false)
}
pub(super) fn open_path(path:&Path,mode:Mode)->ApiResult<Option<Guard>>{
    let directory=Directory::open(path.parent().ok_or_else(invalid)?).map_err(|_|invalid())?;
    match acquire(&directory,path.file_name().and_then(|name|name.to_str()).ok_or_else(invalid)?,mode,true)?{
        SlotProbe::Available(guard)=>Ok(Some(guard)),SlotProbe::Busy=>Ok(None),SlotProbe::Missing=>Err(invalid()),
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, any(target_os = "linux", target_os = "android")))]
mod permission_tests;
