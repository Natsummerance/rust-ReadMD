//! Cross-process read/use versus install/remove exclusion for managed packs.
//! The empty lock files are stable names, never PID files and never unlinked.
//! Normal owners explicitly unlock before closing; process termination also
//! releases exclusion after inherited descriptors close. Handles stay CLOEXEC.
//! No new dependency or MSRV increase is needed.
use crate::{ApiError,ApiResult};
use std::{fs,path::{Path,PathBuf},sync::atomic::{AtomicUsize,Ordering}};

#[derive(Clone,Copy)]
pub(crate) enum Mode { Shared, Exclusive }
pub(crate) struct Guard {
    _file:fs::File,
    #[cfg(unix)]
    _directory:Option<crate::server::AnchoredDirectory>,
}
impl Guard {
    fn new(file:fs::File)->Self{Self{_file:file,#[cfg(unix)] _directory:None}}
}
#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
mod anchored;
#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
impl Drop for Guard {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        // flock belongs to the open file description, including fork's copies.
        // CLOEXEC only closes those copies at exec, so close alone can retain a
        // dropped owner's lock in an unrelated child before its exec. Each
        // Guard opens independently: unlocking one Shared owner cannot release
        // another Shared owner's lock. Fork children must exec or _exit, never
        // run the parent's Rust destructors.
        loop {
            if unsafe { libc::flock(self._file.as_raw_fd(),libc::LOCK_UN) }==0 { break; }
            if std::io::Error::last_os_error().kind()!=std::io::ErrorKind::Interrupted { break; }
        }
        // File::drop still closes on every path, including an unlock failure.
    }
}
/// Reading an already-verified universal pack only needs the resource lease.
/// Mutating packs additionally requires the shared installation namespace and
/// an anchored native space check. Mobile has neither certified primitive yet.
pub(crate) fn require_managed_mutation()->ApiResult<()> {
    #[cfg(test)]
    if DENY_MANAGED_MUTATION.with(|deny|deny.get()) { return Err(mutation_unsupported()); }
    if !cfg!(any(windows,target_os="linux",target_os="macos")) {
        return Err(mutation_unsupported());
    }
    Ok(())
}
fn mutation_unsupported()->ApiError {
    ApiError::new(422,"capability_install_failed").noted("reason","managed_mutation_unsupported")
}
#[cfg(test)]
thread_local! { static DENY_MANAGED_MUTATION:std::cell::Cell<bool>=const { std::cell::Cell::new(false) }; }
#[cfg(test)]
pub(crate) fn without_managed_mutations<T>(run:impl FnOnce()->T)->T {
    struct Restore(bool);
    impl Drop for Restore {fn drop(&mut self){DENY_MANAGED_MUTATION.with(|deny|deny.set(self.0));}}
    let _restore=Restore(DENY_MANAGED_MUTATION.with(|deny|deny.replace(true)));
    run()
}
/// One profile's installation writers share the same quota observation. This
/// gate is held through staging and commit, never by ordinary resource readers.
pub(crate) fn install_admission(data:&Path)->ApiResult<Guard> {
    require_managed_mutation()?;
    try_key(data,"installation",Key::InstallAdmission,Mode::Exclusive)?
        .ok_or_else(||ApiError::new(409,"capability_install_busy"))
}

#[cfg(any(windows,target_os="linux",target_os="macos"))]
mod shared_admission;
/// Profiles can share a volume/quota and APFS volumes can share a container.
/// Serialize managed writers for this user, independently of resource readers.
pub(crate) struct SharedInstallAdmission {
    #[cfg(any(windows,target_os="linux",target_os="macos"))]
    guard: shared_admission::Admission,
}
impl SharedInstallAdmission {
    pub(crate) fn acquire()->ApiResult<Self> {
        require_managed_mutation()?;
        Ok(Self {
            #[cfg(any(windows,target_os="linux",target_os="macos"))]
            guard: shared_admission::Admission::acquire()?,
        })
    }
    pub(crate) fn verify(&self)->ApiResult<()> {
        require_managed_mutation()?;
        #[cfg(any(windows,target_os="linux",target_os="macos"))]
        self.guard.verify()?;
        Ok(())
    }
}
// Fixed names coordinate all current clients of one profile. Do not make the
// number a caller argument: clients using different limits would overcommit.
const WORKER_SLOTS:usize=2;
// One fixed protocol for desktop, MCP, browser uploads and installer CLI.
// Round each declaration up to 64 MiB: at most four active transfers and
// 2 GiB reserved compressed input per profile, including their installation.
// This bounds active input, not expanded engines or retained recovery data.
const TRANSFER_SLOTS:usize=4;
const TRANSFER_BYTES_SLOTS:usize=32;
const TRANSFER_QUANTUM:u64=crate::capability_archive::MAX_DOWNLOAD/TRANSFER_BYTES_SLOTS as u64;
pub(crate) struct TransferReservation { _count:Guard,_bytes:Vec<Guard> }
pub(crate) fn reserve_transfer(data:&Path,total:u64)->ApiResult<TransferReservation> {
    require_managed_mutation()?;
    if total==0||total>crate::capability_archive::MAX_DOWNLOAD { return Err(invalid()); }
    let busy=||ApiError::new(409,"capability_install_busy");
    // Share ancestor handles across the fixed byte/count slots. A maximum
    // transfer must not multiply its directory descriptors by all 32 slots.
    #[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
    let (_,directory)=anchored::location(data,"transfers",Key::TransferGate,true)?.ok_or_else(invalid)?;
    let acquire=|key|{
        #[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
        {anchored::try_at(&directory,&lock_name("transfers",key)?,Mode::Exclusive)}
        #[cfg(not(any(target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
        {try_key(data,"transfers",key,Mode::Exclusive)}
    };
    // Serialize only allocation, never network, hashing or installation. This
    // avoids two partially acquired byte allocations starving each other.
    let _gate=acquire(Key::TransferGate)?.ok_or_else(busy)?;
    let mut count=None;
    for index in 0..TRANSFER_SLOTS {
        if let Some(guard)=acquire(Key::TransferCount(index))? {
            count=Some(guard);break;
        }
    }
    let count=count.ok_or_else(busy)?;
    let required=total.div_ceil(TRANSFER_QUANTUM) as usize;
    let mut bytes=Vec::with_capacity(required);
    for index in 0..TRANSFER_BYTES_SLOTS {
        if let Some(guard)=acquire(Key::TransferBytes(index))? {
            bytes.push(guard);
            if bytes.len()==required { return Ok(TransferReservation{_count:count,_bytes:bytes}); }
        }
    }
    // Drop every partial allocation, including the count, on all failures.
    Err(busy())
}
pub(crate) struct LocalWorker { active:&'static AtomicUsize }
impl LocalWorker {
    pub(crate) fn acquire(id:&str,active:&'static AtomicUsize)->ApiResult<Self> {
        let code=worker_busy(id)?;
        active.fetch_update(Ordering::AcqRel,Ordering::Acquire,|n|if n<WORKER_SLOTS{Some(n+1)}else{None})
            .map_err(|_|ApiError::new(409,code))?;
        Ok(Self{active})
    }
}
impl Drop for LocalWorker { fn drop(&mut self) { self.active.fetch_sub(1,Ordering::AcqRel); } }
pub(crate) struct WorkerReservation { _local:LocalWorker,_process:Guard }
fn worker_busy(id:&str)->ApiResult<&'static str> {
    match id {
        "latex" => Ok("latex_busy"),
        "typst" => Ok("typst_busy"),
        "ocr" => Ok("ocr_busy"),
        "node" | crate::whisper_cpp::WHISPER_ID => Ok("capability_install_busy"),
        _ => Err(invalid()),
    }
}
pub(crate) fn reserve_worker(data:&Path,id:&str,active:&'static AtomicUsize)->ApiResult<WorkerReservation> {
    let code=worker_busy(id)?;
    let local=LocalWorker::acquire(id,active)?;
    let process=try_worker_slot(data,id)?.ok_or_else(||ApiError::new(409,code))?;
    Ok(WorkerReservation{_local:local,_process:process})
}
#[derive(Clone,Copy)]
enum Key { Resource, Worker(usize), TransferGate, TransferCount(usize), TransferBytes(usize), InstallAdmission }
fn invalid()->ApiError { ApiError::new(422,"capability_pack_invalid") }
fn real_directory(path:&Path)->ApiResult<()> {
    let metadata=fs::symlink_metadata(path).map_err(|_|invalid())?;
    if !metadata.is_dir()||metadata.file_type().is_symlink() { return Err(invalid()); }
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes()&0x400!=0 { return Err(invalid()); }
    }
    Ok(())
}
fn lock_name(id:&str,key:Key)->ApiResult<String>{
    // Callers additionally resolve a fixed capability Spec. Keep this module
    // incapable of naming arbitrary paths even when invoked incorrectly.
    Ok(match key {
        Key::Resource if matches!(id, "pdfium" | "typst" | "ocr" | "fonts" | "latex" | "node"
            | crate::whisper_cpp::WHISPER_ID | crate::whisper_cpp::DECODER_ID) => format!("{id}.lock"),
        Key::Worker(index) if index < WORKER_SLOTS
            && matches!(id, "latex" | "typst" | "ocr" | "node" | crate::whisper_cpp::WHISPER_ID) =>
            format!("{id}.worker-{index}.lock"),
        Key::TransferGate if id=="transfers"=>"transfer-v1.gate.lock".into(),
        Key::TransferCount(index) if id=="transfers"&&index<TRANSFER_SLOTS=>format!("transfer-v1.count-{index}.lock"),
        Key::TransferBytes(index) if id=="transfers"&&index<TRANSFER_BYTES_SLOTS=>format!("transfer-v1.bytes-{index}.lock"),
        Key::InstallAdmission if id=="installation"=>"install-admission-v1.lock".into(),
        _=>return Err(invalid()),
    })
}
#[cfg(not(any(target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
fn location(data:&Path,id:&str,key:Key)->ApiResult<(PathBuf,PathBuf)> {
    let name=lock_name(id,key)?;
    let base=data.canonicalize().map_err(|_|invalid())?;
    real_directory(&base)?;
    let mut parent=base.clone();
    for name in ["capabilities",crate::capability_store::PROTOCOL,".locks"] {
        parent.push(name);
        match fs::create_dir(&parent) {
            Ok(())=>(),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>(),
            Err(_)=>return Err(invalid()),
        }
        real_directory(&parent)?;
    }
    if !parent.canonicalize().map_err(|_|invalid())?.starts_with(&base) { return Err(invalid()); }
    Ok((parent.join(name),parent))
}
#[cfg(all(test,any(target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
fn location(data:&Path,id:&str,key:Key)->ApiResult<(PathBuf,PathBuf)>{
    let(name,directory)=anchored::location(data,id,key,true)?.ok_or_else(invalid)?;
    Ok((directory.path().join(name),directory.path().to_path_buf()))
}
fn check_file(file:&fs::File)->ApiResult<()> {
    let metadata=file.metadata().map_err(|_|invalid())?;
    if !metadata.is_file()||metadata.len()!=0 { return Err(invalid()); }
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink()!=1{return Err(invalid());}
    }
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes()&0x400!=0 { return Err(invalid()); }
    }
    Ok(())
}

enum SlotProbe { Missing, Busy, Available(Guard) }
/// Advisory fast rejection only. Never creates a profile, lock or worker slot
/// and never replaces the authoritative reservation under the resource guard.
/// A free observation may race; reserve_worker still enforces the actual limit.
#[cfg(not(any(target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
pub(crate) fn check_worker_capacity(data:&Path,id:&str)->ApiResult<()> {
    let busy=worker_busy(id)?;
    match fs::symlink_metadata(data) {
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),
        Err(_)=>return Err(invalid()),
        Ok(_)=>(),
    }
    let base=data.canonicalize().map_err(|_|invalid())?;
    // Match location(): an explicitly selected profile alias resolves once;
    // redirects inside that canonical profile remain forbidden.
    real_directory(&base)?;
    let mut parent=base.clone();
    for name in ["capabilities",crate::capability_store::PROTOCOL,".locks"] {
        parent.push(name);
        match fs::symlink_metadata(&parent) {
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),
            Err(_)=>return Err(invalid()),
            Ok(_)=>real_directory(&parent)?,
        }
    }
    if parent.canonicalize().map_err(|_|invalid())?!=parent { return Err(invalid()); }
    for index in 0..WORKER_SLOTS {
        let path=parent.join(format!("{id}.worker-{index}.lock"));
        match probe_existing_slot(&path)? {
            SlotProbe::Missing=>return Ok(()),
            SlotProbe::Busy=>(),
            SlotProbe::Available(guard)=>{
                check_file(&guard._file)?;
                real_directory(&parent)?;
                real_directory(parent.parent().ok_or_else(invalid)?)?;
                if parent.canonicalize().map_err(|_|invalid())?!=parent { return Err(invalid()); }
                return Ok(());
            }
        }
    }
    Err(ApiError::new(409,busy))
}
#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
pub(crate) fn check_worker_capacity(data:&Path,id:&str)->ApiResult<()>{anchored::check_worker_capacity(data,id)}

#[cfg(windows)]
fn probe_existing_slot(path:&Path)->ApiResult<SlotProbe> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    match fs::OpenOptions::new().read(true).write(true).share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0).open(path) {
        Ok(file)=>Ok(SlotProbe::Available(Guard::new(file))),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(SlotProbe::Missing),
        Err(e) if e.raw_os_error()==Some(32)=>Ok(SlotProbe::Busy),
        Err(_)=>Err(invalid()),
    }
}
#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
fn probe_existing_slot(path:&Path)->ApiResult<SlotProbe> {
    anchored::probe_path(path)
}
#[cfg(not(any(windows,target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
fn probe_existing_slot(_:&Path)->ApiResult<SlotProbe> { Err(invalid()) }

/// None means actual contention, not a corrupt path or failed permissions.
pub(crate) fn try_acquire(data:&Path,id:&str,mode:Mode)->ApiResult<Option<Guard>> {
    try_key(data,id,Key::Resource,mode)
}

/// Reserve one of the profile's two engine slots without waiting or hashing.
/// The caller must already hold the shared resource lease (or its install
/// guard for a probe). A corrupt slot is an error, not an extra available slot.
pub(crate) fn try_worker_slot(data:&Path,id:&str)->ApiResult<Option<Guard>> {
    for index in 0..WORKER_SLOTS {
        if let Some(guard)=try_key(data,id,Key::Worker(index),Mode::Exclusive)? {
            return Ok(Some(guard));
        }
    }
    Ok(None)
}

#[cfg(not(any(target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
fn try_key(data:&Path,id:&str,key:Key,mode:Mode)->ApiResult<Option<Guard>> {
    let (path,parent)=location(data,id,key)?;
    let Some(file)=open(&path,mode)? else { return Ok(None); };
    // Own the lock before fallible validation, so rejection releases it too.
    let guard=Guard::new(file);
    check_file(&guard._file)?;
    real_directory(&parent)?;
    real_directory(parent.parent().ok_or_else(invalid)?)?;
    // Check that an intermediate directory was not redirected while opening.
    if parent.canonicalize().map_err(|_|invalid())?!=parent { return Err(invalid()); }
    Ok(Some(guard))
}
#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
fn try_key(data:&Path,id:&str,key:Key,mode:Mode)->ApiResult<Option<Guard>>{anchored::try_key(data,id,key,mode)}

#[cfg(windows)]
fn open(path:&Path,mode:Mode)->ApiResult<Option<fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT,FILE_SHARE_READ};
    let mut options=fs::OpenOptions::new();
    options.read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    match mode {
        Mode::Shared=>{options.share_mode(FILE_SHARE_READ.0);},
        Mode::Exclusive=>{options.write(true).create(true).truncate(false).share_mode(0);},
    }
    match options.open(path) {
        Ok(file)=>Ok(Some(file)),
        Err(e) if e.raw_os_error()==Some(32)=>Ok(None), // ERROR_SHARING_VIOLATION
        Err(e) if matches!(mode,Mode::Shared)&&e.kind()==std::io::ErrorKind::NotFound=>{
            // A read-only open cannot create a file. Create once without
            // truncation, close it, then reopen with the shared contract.
            let created=fs::OpenOptions::new().read(true).write(true).create_new(true)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0).share_mode(0).open(path);
            match created {
                Ok(file)=>{check_file(&file)?;drop(file);},
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>(),
                Err(e) if e.raw_os_error()==Some(32)=>return Ok(None),
                Err(_)=>return Err(invalid()),
            }
            match options.open(path) {
                Ok(file)=>Ok(Some(file)),
                Err(e) if e.raw_os_error()==Some(32)=>Ok(None),
                Err(_)=>Err(invalid()),
            }
        },
        Err(_)=>Err(invalid()),
    }
}

#[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
fn open(path:&Path,mode:Mode)->ApiResult<Option<Guard>> {
    anchored::open_path(path,mode)
}
#[cfg(not(any(windows,target_os="linux",target_os="macos",target_os="ios",target_os="android")))]
fn open(_:&Path,_:Mode)->ApiResult<Option<fs::File>> { Err(invalid()) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process::{Child,Command,Stdio},time::{Duration,Instant}};
    #[test]
    #[cfg(any(target_os="linux",target_os="macos",target_os="ios",target_os="android"))]
    fn native_resource_flock_stays_available_when_managed_mutations_are_unsupported(){
        use std::os::fd::AsRawFd;
        let root=tempfile::tempdir().unwrap();
        without_managed_mutations(||{
            assert_eq!(require_managed_mutation().unwrap_err().payload()["reason"],"managed_mutation_unsupported");
            assert!(install_admission(root.path()).is_err());assert!(SharedInstallAdmission::acquire().is_err());
            assert!(reserve_transfer(root.path(),1).is_err());assert_eq!(fs::read_dir(root.path()).unwrap().count(),0);
            let first=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
            let second=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
            let flags=unsafe{libc::fcntl(first._file.as_raw_fd(),libc::F_GETFD)};assert_ne!(flags&libc::FD_CLOEXEC,0);
            assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
            drop(first);assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
            drop(second);drop(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap());
            let(path,_)=location(root.path(),"fonts",Key::Resource).unwrap();
            let SlotProbe::Available(probe)=probe_existing_slot(&path).unwrap() else{panic!("native flock unavailable")};
            assert!(try_acquire(root.path(),"fonts",Mode::Shared).unwrap().is_none());drop(probe);
            fs::remove_file(&path).unwrap();let outside=root.path().join("outside");fs::write(&outside,b"preserve outside").unwrap();
            std::os::unix::fs::symlink(&outside,&path).unwrap();
            assert!(try_acquire(root.path(),"fonts",Mode::Shared).is_err());assert!(probe_existing_slot(&path).is_err());
            assert_eq!(fs::read(outside).unwrap(),b"preserve outside");
        });
    }
    #[test]
    #[cfg(any(target_os="ios",target_os="android"))]
    fn mobile_cfg_cannot_report_a_successful_empty_install_admission(){
        assert_eq!(require_managed_mutation().unwrap_err().payload()["reason"],"managed_mutation_unsupported");
        assert!(SharedInstallAdmission::acquire().is_err());
        assert!(SharedInstallAdmission{}.verify().is_err());
    }
    #[test]
    fn legacy_locks_and_budget_records_cannot_block_or_mutate_the_new_protocol() {
        let root=tempfile::tempdir().unwrap();
        let old=root.path().join("capabilities/.locks");
        fs::create_dir_all(&old).unwrap();
        let old_resource=old.join("fonts.lock");
        let legacy_guard=open(&old_resource,Mode::Exclusive).unwrap().unwrap();
        let count=old.join("transfer-v1.count-0.lock");
        fs::write(&count,b"preserve unknown legacy record").unwrap();
        let current=try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap();
        assert!(try_acquire(root.path(),"fonts",Mode::Shared).unwrap().is_none());
        let transfer=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap();
        assert_eq!(fs::read(&count).unwrap(),b"preserve unknown legacy record");
        assert!(root.path().join("capabilities/managed-v2/.locks/fonts.lock").is_file());
        drop((current,transfer,legacy_guard));
        assert!(try_acquire(root.path(),"fonts",Mode::Shared).unwrap().is_some());
    }
    struct OwnedChild(Child);
    impl Drop for OwnedChild {
        fn drop(&mut self) { let _=self.0.kill();let _=self.0.wait(); }
    }
    // Fork in a dedicated single-test process: the main parallel test harness
    // must not lend unrelated tests' descriptors to our deliberately idle child.
    #[cfg(any(target_os="linux",target_os="macos"))]
    fn isolated_fork_test(name:&str)->bool {
        const KEY:&str="READMD_FLOCK_FORK_TEST";
        if std::env::var_os(KEY).as_deref()==Some(std::ffi::OsStr::new(name)) { return false; }
        let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
            .args(["--exact",name,"--test-threads=1"]).env(KEY,name)
            .stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
        let deadline=Instant::now()+Duration::from_secs(20);
        loop {
            if let Some(status)=child.0.try_wait().unwrap() {
                assert!(status.success(),"Isolated fork regression failed: {status}");
                return true;
            }
            assert!(Instant::now()<deadline,"Isolated fork regression did not finish");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[cfg(any(target_os="linux",target_os="macos"))]
    struct ForkedDescriptorHolder { pid:libc::pid_t,channel:std::os::unix::net::UnixStream }
    #[cfg(any(target_os="linux",target_os="macos"))]
    impl ForkedDescriptorHolder {
        fn spawn()->Self {
            use std::{io::Read,os::fd::AsRawFd};
            let (channel,child_channel)=std::os::unix::net::UnixStream::pair().unwrap();
            let parent_fd=channel.as_raw_fd();let child_fd=child_channel.as_raw_fd();
            let pid=unsafe { libc::fork() };
            if pid==0 {
                // Only async-signal-safe POSIX calls and stack data after fork.
                // Never return, allocate, lock Rust IO, or drop inherited Guards.
                unsafe {
                    libc::close(parent_fd);
                    let ready=[1u8];
                    if libc::write(child_fd,ready.as_ptr().cast(),1)!=1 { libc::_exit(10); }
                    let mut stop=[0u8];
                    let received=libc::read(child_fd,stop.as_mut_ptr().cast(),1);
                    libc::close(child_fd);
                    libc::_exit(if received==1 {0} else {11});
                }
            }
            assert!(pid>0,"fork failed: {}",std::io::Error::last_os_error());
            let mut holder=Self{pid,channel};
            drop(child_channel);
            holder.channel.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            holder.channel.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut ready=[0u8];holder.channel.read_exact(&mut ready).unwrap();
            assert_eq!(ready,[1]);
            holder
        }
        fn finish(mut self) {
            use std::io::Write;
            self.channel.write_all(&[1]).unwrap();
            let mut status=0;
            loop {
                let waited=unsafe { libc::waitpid(self.pid,&mut status,0) };
                if waited==self.pid { self.pid=0;break; }
                assert!(waited<0&&std::io::Error::last_os_error().kind()==std::io::ErrorKind::Interrupted,
                    "waitpid failed: {}",std::io::Error::last_os_error());
            }
            assert!(libc::WIFEXITED(status));assert_eq!(libc::WEXITSTATUS(status),0);
        }
    }
    #[cfg(any(target_os="linux",target_os="macos"))]
    impl Drop for ForkedDescriptorHolder {
        fn drop(&mut self) {
            if self.pid<=0 { return; }
            // Also reap on any parent assertion/IO failure. No child can keep
            // inherited descriptors alive after this test unwinds.
            unsafe { libc::kill(self.pid,libc::SIGKILL); }
            let mut status=0;
            loop {
                let waited=unsafe { libc::waitpid(self.pid,&mut status,0) };
                if waited>=0||std::io::Error::last_os_error().kind()!=std::io::ErrorKind::Interrupted { break; }
            }
        }
    }
    #[cfg(any(target_os="linux",target_os="macos"))]
    fn assert_cloexec(file:&fs::File) {
        use std::os::fd::AsRawFd;
        let flags=unsafe { libc::fcntl(file.as_raw_fd(),libc::F_GETFD) };
        assert!(flags>=0);assert_ne!(flags&libc::FD_CLOEXEC,0);
    }
    #[test]
    #[cfg(any(target_os="linux",target_os="macos"))]
    fn unix_guard_drop_releases_inherited_transfer_locks_before_child_exec() {
        use std::os::fd::AsRawFd;
        if isolated_fork_test("capability_process::tests::unix_guard_drop_releases_inherited_transfer_locks_before_child_exec") { return; }
        let root=tempfile::tempdir().unwrap();
        let reservation=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap();
        let gate=try_key(root.path(),"transfers",Key::TransferGate,Mode::Exclusive).unwrap().unwrap();
        assert_cloexec(&gate._file);assert_cloexec(&reservation._count._file);
        for bytes in &reservation._bytes { assert_cloexec(&bytes._file); }
        // A raw File is the negative control for the old close-only lifetime.
        let (control_path,_)=location(root.path(),"fonts",Key::Resource).unwrap();
        let control=crate::server::AnchoredDirectory::open(control_path.parent().unwrap()).unwrap()
            .open_rw_file("fonts.lock",true).unwrap();
        assert_eq!(unsafe{libc::flock(control.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)},0);assert_cloexec(&control);
        let child=ForkedDescriptorHolder::spawn();
        drop(control);
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none(),
            "The live fork child must actually retain the raw inherited description");
        drop(gate);
        drop(try_key(root.path(),"transfers",Key::TransferGate,Mode::Exclusive).unwrap().unwrap());
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        drop(reservation);
        // No retry or exec: gate, count and every byte lock must release now.
        let replacement=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
        drop(replacement);child.finish();
        drop(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap());
    }
    #[test]
    #[cfg(any(target_os="linux",target_os="macos"))]
    fn unix_guard_drop_preserves_independent_shared_owners_with_inherited_fds() {
        if isolated_fork_test("capability_process::tests::unix_guard_drop_preserves_independent_shared_owners_with_inherited_fds") { return; }
        let root=tempfile::tempdir().unwrap();
        let first=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
        let second=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
        assert_cloexec(&first._file);assert_cloexec(&second._file);
        let child=ForkedDescriptorHolder::spawn();
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
        drop(first);
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none(),
            "Another independently opened Shared owner must keep exclusion");
        drop(second);
        let exclusive=try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap();
        assert!(try_acquire(root.path(),"fonts",Mode::Shared).unwrap().is_none());
        drop(exclusive);child.finish();
    }
    #[test]
    fn install_admission_is_profile_wide_and_keeps_resource_leases_independent() {
        let root=tempfile::tempdir().unwrap();
        let admission=install_admission(root.path()).unwrap();
        assert_eq!(install_admission(root.path()).err().unwrap().code,"capability_install_busy");
        let reader=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
        let worker=try_worker_slot(root.path(),"typst").unwrap().unwrap();
        let other=tempfile::tempdir().unwrap();drop(install_admission(other.path()).unwrap());
        drop((admission,reader,worker));drop(install_admission(root.path()).unwrap());
        let lock=root.path().join("capabilities/managed-v2/.locks/install-admission-v1.lock");
        fs::write(&lock,b"unrecognized content").unwrap();
        assert_eq!(install_admission(root.path()).err().unwrap().code,"capability_pack_invalid");
        assert_eq!(fs::read(lock).unwrap(),b"unrecognized content");
    }
    #[test]
    fn install_admission_releases_after_real_process_termination() {
        if let Some(root)=std::env::var_os("READMD_INSTALL_ADMISSION_CHILD") {
            let root=PathBuf::from(root);
            let _admission=install_admission(&root).unwrap();
            fs::write(root.join("admission.ready"),b"ready").unwrap();
            let deadline=Instant::now()+Duration::from_secs(20);
            while !root.join("admission.stop").exists() {
                assert!(Instant::now()<deadline,"Parent did not stop the owned admission child");
                std::thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        let root=tempfile::tempdir().unwrap();
        let mut child=OwnedChild(crate::silent_command(std::env::current_exe().unwrap())
            .args(["--exact","capability_process::tests::install_admission_releases_after_real_process_termination","--test-threads=1"])
            .env("READMD_INSTALL_ADMISSION_CHILD",root.path()).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
        let deadline=Instant::now()+Duration::from_secs(20);
        while !root.path().join("admission.ready").is_file() {
            if let Some(status)=child.0.try_wait().unwrap(){panic!("Admission child exited: {status}");}
            assert!(Instant::now()<deadline,"Admission child not ready");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(install_admission(root.path()).err().unwrap().code,"capability_install_busy");
        child.0.kill().unwrap();assert!(!child.0.wait().unwrap().success());
        drop(install_admission(root.path()).unwrap());
        assert_eq!(fs::metadata(root.path().join("capabilities/managed-v2/.locks/install-admission-v1.lock")).unwrap().len(),0);
    }
    #[test]
    fn transfer_allocations_bound_count_and_bytes_and_release_partial_failures() {
        let root=tempfile::tempdir().unwrap();
        for size in [0,crate::capability_archive::MAX_DOWNLOAD+1] {
            assert_eq!(reserve_transfer(root.path(),size).err().unwrap().code,"capability_pack_invalid");
        }
        assert!(!root.path().join("capabilities").exists());
        let all=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        // Engine execution and another explicit profile have independent limits.
        let engine=try_worker_slot(root.path(),"latex").unwrap().unwrap();drop(engine);
        let other=tempfile::tempdir().unwrap();
        drop(reserve_transfer(other.path(),1).unwrap());
        drop(all);
        let almost=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD-TRANSFER_QUANTUM+1).unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        drop(almost);
        let mut small=Vec::new();
        for _ in 0..TRANSFER_SLOTS { small.push(reserve_transfer(root.path(),1).unwrap()); }
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        small.pop();small.push(reserve_transfer(root.path(),1).unwrap());drop(small);
        drop(reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap());
    }
    #[test]
    fn transfer_allocations_preserve_corrupt_slots_and_reject_invalid_keys() {
        let root=tempfile::tempdir().unwrap();
        for key in [Key::TransferCount(TRANSFER_SLOTS),Key::TransferBytes(TRANSFER_BYTES_SLOTS)] {
            assert!(try_key(root.path(),"transfers",key,Mode::Exclusive).is_err());
        }
        assert!(try_acquire(root.path(),"transfers",Mode::Exclusive).is_err());
        assert!(!root.path().join("capabilities").exists());
        drop(reserve_transfer(root.path(),1).unwrap());
        let bytes=root.path().join("capabilities/managed-v2/.locks/transfer-v1.bytes-0.lock");
        fs::write(&bytes,b"Unrecognized data must survive").unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_pack_invalid");
        assert_eq!(fs::read(&bytes).unwrap(),b"Unrecognized data must survive");
        // Only this fixture repairs its corrupted empty slot. The product never
        // truncates a lock to make capacity appear available.
        fs::write(&bytes,b"").unwrap();
        drop(reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap());
        let gate=root.path().join("capabilities/managed-v2/.locks/transfer-v1.gate.lock");
        fs::write(&gate,b"Unknown gate").unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_pack_invalid");
        assert_eq!(fs::read(gate).unwrap(),b"Unknown gate");
    }
    #[test]
    fn cross_process_transfer_count_bytes_exit_and_handle_inheritance() {
        if let Some(root)=std::env::var_os("READMD_TRANSFER_SLOT_ROOT") {
            let root=PathBuf::from(root);
            let name=std::env::var("READMD_TRANSFER_SLOT_NAME").unwrap();
            assert!(matches!(name.as_str(),"first"|"second"|"idle"));
            let _reservation=if name=="idle" { None } else {
                Some(reserve_transfer(&root,crate::capability_archive::MAX_DOWNLOAD/2).unwrap())
            };
            fs::write(root.join(format!("{name}.ready")),b"ready").unwrap();
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{name}.stop")).is_file() {
                assert!(Instant::now()<until,"Parent did not release transfer child");
                std::thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        fn holder(root:&Path,name:&str)->OwnedChild {
            let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
                .args(["--exact","capability_process::tests::cross_process_transfer_count_bytes_exit_and_handle_inheritance","--test-threads=1"])
                .env("READMD_TRANSFER_SLOT_ROOT",root).env("READMD_TRANSFER_SLOT_NAME",name)
                .stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{name}.ready")).is_file() {
                if let Some(status)=child.0.try_wait().unwrap() { panic!("Transfer child exited: {status}"); }
                assert!(Instant::now()<until,"Transfer child not ready");
                std::thread::sleep(Duration::from_millis(10));
            }
            child
        }
        let root=tempfile::tempdir().unwrap();
        let mut first=holder(root.path(),"first");let mut second=holder(root.path(),"second");
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        first.0.kill().unwrap();assert!(!first.0.wait().unwrap().success());
        let replacement=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD/2).unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        let mut idle=holder(root.path(),"idle");drop(replacement);
        let replacement=reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD/2).unwrap();
        assert_eq!(reserve_transfer(root.path(),1).err().unwrap().code,"capability_install_busy");
        drop(replacement);
        fs::write(root.path().join("idle.stop"),b"stop").unwrap();assert!(idle.0.wait().unwrap().success());
        fs::write(root.path().join("second.stop"),b"stop").unwrap();assert!(second.0.wait().unwrap().success());
        drop(reserve_transfer(root.path(),crate::capability_archive::MAX_DOWNLOAD).unwrap());
        for entry in fs::read_dir(root.path().join("capabilities/managed-v2/.locks")).unwrap() {
            assert_eq!(entry.unwrap().metadata().unwrap().len(),0);
        }
    }
    fn child(root:&Path,mode:&str,name:&str)->OwnedChild {
        let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
            .args(["--exact","capability_process::tests::cross_process_readers_writers_exit_and_handle_inheritance","--test-threads=1"])
            .env("READMD_CAP_LOCK_TEST_ROOT",root).env("READMD_CAP_LOCK_TEST_MODE",mode)
            .env("READMD_CAP_LOCK_TEST_NAME",name).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
        let until=Instant::now()+Duration::from_secs(20);
        while !root.join(format!("{name}.ready")).is_file() {
            if let Some(status)=child.0.try_wait().unwrap() { panic!("Lock child exited before ready: {status}"); }
            assert!(Instant::now()<until,"Lock child did not become ready");
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }
    #[test]
    fn capacity_check_is_non_creating_and_rejects_existing_full_or_corrupt_slots() {
        let root=tempfile::tempdir().unwrap();
        for id in ["latex","typst","ocr"] { check_worker_capacity(root.path(),id).unwrap(); }
        check_worker_capacity(&root.path().join("missing-profile"),"latex").unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(),0);
        let first=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        check_worker_capacity(root.path(),"latex").unwrap();
        assert!(!root.path().join("capabilities/managed-v2/.locks/latex.worker-1.lock").exists());
        let second=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        assert_eq!(check_worker_capacity(root.path(),"latex").unwrap_err().code,"latex_busy");
        check_worker_capacity(root.path(),"ocr").unwrap();
        drop((first,second));
        let slot=root.path().join("capabilities/managed-v2/.locks/latex.worker-0.lock");
        fs::write(&slot,b"Unknown slot contents").unwrap();
        assert_eq!(check_worker_capacity(root.path(),"latex").unwrap_err().code,"capability_pack_invalid");
        assert_eq!(fs::read(&slot).unwrap(),b"Unknown slot contents");
        assert!(check_worker_capacity(root.path(),"../outside").is_err());
    }
    #[test]
    fn full_external_slots_reject_managed_tex_before_loading_a_manifest_or_creating_task_files() {
        let root=tempfile::tempdir().unwrap();
        let first=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        let second=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        let task=root.path().join("must-remain-absent");
        let assets=root.path().join("missing-assets");
        let result=crate::latex_compile::compile_managed("valid input",&task,"pdflatex",Duration::from_secs(30),root.path(),&assets);
        assert_eq!(result.unwrap_err(),"latex_busy");
        assert!(!task.exists()&&!assets.exists());
        crate::speech::with_cancel(std::sync::Arc::new(||true),|| {
            assert_eq!(crate::latex_compile::compile_managed("valid input",&task,"pdflatex",Duration::from_secs(30),root.path(),&assets).unwrap_err(),"cancelled");
        });
        drop((first,second));
        assert_eq!(crate::latex_compile::compile_managed("valid input",&task,"pdflatex",Duration::from_secs(30),root.path(),&assets).unwrap_err(),"latex_engine_unavailable");
        assert!(!task.exists()&&!assets.exists());
    }
    #[test]
    fn cross_process_readers_writers_exit_and_handle_inheritance() {
        if let Some(root)=std::env::var_os("READMD_CAP_LOCK_TEST_ROOT") {
            let root=PathBuf::from(root);
            let name=std::env::var("READMD_CAP_LOCK_TEST_NAME").unwrap();
            assert!(matches!(name.as_str(),"reader"|"writer"|"idle"));
            let mode=std::env::var("READMD_CAP_LOCK_TEST_MODE").unwrap();
            let _guard=match mode.as_str() {
                "shared"=>Some(try_acquire(&root,"fonts",Mode::Shared).unwrap().unwrap()),
                "exclusive"=>Some(try_acquire(&root,"fonts",Mode::Exclusive).unwrap().unwrap()),
                "idle"=>None,
                _=>panic!("Invalid test mode"),
            };
            fs::write(root.join(format!("{name}.ready")),b"ready").unwrap();
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{name}.stop")).is_file() {
                assert!(Instant::now()<until,"Parent did not release child");
                std::thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        let root=tempfile::tempdir().unwrap();
        let shared=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
        let mut reader=child(root.path(),"shared","reader");
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
        let second=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();drop(second);drop(shared);
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
        reader.0.kill().unwrap();assert!(!reader.0.wait().unwrap().success());drop(reader);
        let exclusive=try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap();drop(exclusive);
        let mut writer=child(root.path(),"exclusive","writer");
        assert!(try_acquire(root.path(),"fonts",Mode::Shared).unwrap().is_none());
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().is_none());
        fs::write(root.path().join("writer.stop"),b"stop").unwrap();assert!(writer.0.wait().unwrap().success());drop(writer);
        let shared=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();
        let mut idle=child(root.path(),"idle","idle");drop(shared);
        // A still-running child must not inherit the parent's pack lease.
        let exclusive=try_acquire(root.path(),"fonts",Mode::Exclusive).unwrap().unwrap();drop(exclusive);
        fs::write(root.path().join("idle.stop"),b"stop").unwrap();assert!(idle.0.wait().unwrap().success());
        let other=try_acquire(root.path(),"ocr",Mode::Exclusive).unwrap().unwrap();
        let fonts=try_acquire(root.path(),"fonts",Mode::Shared).unwrap().unwrap();drop((fonts,other));
    }
    #[test]
    fn failed_global_reservations_release_the_local_counter() {
        static ACTIVE:AtomicUsize=AtomicUsize::new(0);
        let root=tempfile::tempdir().unwrap();
        let first=try_worker_slot(root.path(),"typst").unwrap().unwrap();
        let second=try_worker_slot(root.path(),"typst").unwrap().unwrap();
        let busy=reserve_worker(root.path(),"typst",&ACTIVE).err().unwrap();
        assert_eq!(busy.code,"typst_busy");assert_eq!(ACTIVE.load(Ordering::Acquire),0);
        drop((first,second));
        let reserved=reserve_worker(root.path(),"typst",&ACTIVE).unwrap();
        assert_eq!(ACTIVE.load(Ordering::Acquire),1);drop(reserved);
        assert_eq!(ACTIVE.load(Ordering::Acquire),0);
        let slot=root.path().join("capabilities/managed-v2/.locks/typst.worker-0.lock");
        fs::write(&slot,b"Unknown content").unwrap();
        assert_eq!(reserve_worker(root.path(),"typst",&ACTIVE).err().unwrap().code,"capability_pack_invalid");
        assert_eq!(ACTIVE.load(Ordering::Acquire),0);
        assert_eq!(fs::read(slot).unwrap(),b"Unknown content");
    }
    #[test]
    fn cross_process_worker_budget_releases_only_owner_slots() {
        if let Some(root)=std::env::var_os("READMD_WORKER_SLOT_ROOT") {
            let root=PathBuf::from(root);
            let name=std::env::var("READMD_WORKER_SLOT_NAME").unwrap();
            assert!(matches!(name.as_str(),"first"|"second"|"idle"));
            let _resource=if name=="idle" { None } else {
                Some(try_acquire(&root,"latex",Mode::Shared).unwrap().unwrap())
            };
            let _slot=if name=="idle" { None } else {
                Some(try_worker_slot(&root,"latex").unwrap().unwrap())
            };
            fs::write(root.join(format!("{name}.ready")),b"ready").unwrap();
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{name}.stop")).is_file() {
                assert!(Instant::now()<until,"Parent did not release slot child");
                std::thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        fn worker(root:&Path,name:&str)->OwnedChild {
            let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
                .args(["--exact","capability_process::tests::cross_process_worker_budget_releases_only_owner_slots","--test-threads=1"])
                .env("READMD_WORKER_SLOT_ROOT",root).env("READMD_WORKER_SLOT_NAME",name)
                .stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{name}.ready")).is_file() {
                if let Some(status)=child.0.try_wait().unwrap() { panic!("Slot child exited: {status}"); }
                assert!(Instant::now()<until,"Slot child did not become ready");
                std::thread::sleep(Duration::from_millis(10));
            }
            child
        }
        let root=tempfile::tempdir().unwrap();
        let mut first=worker(root.path(),"first");
        let mut second=worker(root.path(),"second");
        assert_eq!(check_worker_capacity(root.path(),"latex").unwrap_err().code,"latex_busy");
        assert!(try_worker_slot(root.path(),"latex").unwrap().is_none());
        assert!(try_acquire(root.path(),"latex",Mode::Exclusive).unwrap().is_none());
        let other_engine=try_worker_slot(root.path(),"ocr").unwrap().unwrap();
        let other_profile=tempfile::tempdir().unwrap();
        let other_slot=try_worker_slot(other_profile.path(),"latex").unwrap().unwrap();
        drop((other_engine,other_slot));
        first.0.kill().unwrap();assert!(!first.0.wait().unwrap().success());drop(first);
        check_worker_capacity(root.path(),"latex").unwrap();
        let replacement=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        assert!(try_worker_slot(root.path(),"latex").unwrap().is_none());
        // A child started while the parent owns a slot must not inherit it.
        let mut idle=worker(root.path(),"idle");drop(replacement);
        let replacement=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        assert!(try_worker_slot(root.path(),"latex").unwrap().is_none());
        drop(replacement);
        fs::write(root.path().join("idle.stop"),b"stop").unwrap();assert!(idle.0.wait().unwrap().success());
        fs::write(root.path().join("second.stop"),b"stop").unwrap();assert!(second.0.wait().unwrap().success());drop(second);
        let first=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        let second=try_worker_slot(root.path(),"latex").unwrap().unwrap();
        assert!(try_worker_slot(root.path(),"latex").unwrap().is_none());drop((first,second));
        for index in 0..WORKER_SLOTS {
            assert_eq!(fs::metadata(root.path().join(format!("capabilities/managed-v2/.locks/latex.worker-{index}.lock"))).unwrap().len(),0);
        }
        assert!(try_acquire(root.path(),"latex",Mode::Exclusive).unwrap().is_some());
    }
    #[test]
    fn cross_process_typst_ocr_crash_releases_only_owner_slots_and_keeps_sibling_leases() {
        if let Some(root)=std::env::var_os("READMD_FAULT_OWNER_ROOT") {
            let root=PathBuf::from(root);
            let name=std::env::var("READMD_FAULT_OWNER_NAME").unwrap();
            let engine=std::env::var("READMD_FAULT_OWNER_ENGINE").unwrap();
            assert!(matches!(name.as_str(),"first"|"second"));
            assert!(matches!(engine.as_str(),"typst"|"ocr"));
            // Same lease shape as the real matrix observers: the engine's own
            // Shared resource lease plus one of its two worker slots.
            let _lease=try_acquire(&root,&engine,Mode::Shared).unwrap().unwrap();
            let _slot=try_worker_slot(&root,&engine).unwrap().unwrap();
            fs::write(root.join(format!("{engine}.{name}.ready")),b"ready").unwrap();
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{engine}.{name}.stop")).is_file() {
                assert!(Instant::now()<until,"Parent did not release fault owner child");
                std::thread::sleep(Duration::from_millis(10));
            }
            return;
        }
        fn fault_owner(root:&Path,engine:&str,name:&str)->OwnedChild {
            let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
                .args(["--exact","capability_process::tests::cross_process_typst_ocr_crash_releases_only_owner_slots_and_keeps_sibling_leases","--test-threads=1"])
                .env("READMD_FAULT_OWNER_ROOT",root).env("READMD_FAULT_OWNER_NAME",name).env("READMD_FAULT_OWNER_ENGINE",engine)
                .stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().unwrap());
            let until=Instant::now()+Duration::from_secs(20);
            while !root.join(format!("{engine}.{name}.ready")).is_file() {
                if let Some(status)=child.0.try_wait().unwrap() { panic!("Fault owner child exited: {status}"); }
                assert!(Instant::now()<until,"Fault owner child did not become ready");
                std::thread::sleep(Duration::from_millis(10));
            }
            child
        }
        let root=tempfile::tempdir().unwrap();
        for engine in ["typst","ocr"] {
            let other=if engine=="typst" {"ocr"} else {"typst"};
            let busy=worker_busy(engine).unwrap();
            let mut first=fault_owner(root.path(),engine,"first");
            let mut second=fault_owner(root.path(),engine,"second");
            assert_eq!(check_worker_capacity(root.path(),engine).unwrap_err().code,busy);
            assert!(try_worker_slot(root.path(),engine).unwrap().is_none());
            // Both holders keep the engine resource lease Shared, and the
            // other engine keeps its own independent capacity and lease space.
            assert!(try_acquire(root.path(),engine,Mode::Exclusive).unwrap().is_none());
            check_worker_capacity(root.path(),other).unwrap();
            let other_slot=try_worker_slot(root.path(),other).unwrap().unwrap();
            first.0.kill().unwrap();assert!(!first.0.wait().unwrap().success());drop(first);
            // Killing one owner recovers exactly its own slot; the survivor
            // keeps its slot and its Shared lease still blocks Exclusive.
            check_worker_capacity(root.path(),engine).unwrap();
            let replacement=try_worker_slot(root.path(),engine).unwrap().unwrap();
            assert!(try_worker_slot(root.path(),engine).unwrap().is_none());
            assert!(try_acquire(root.path(),engine,Mode::Exclusive).unwrap().is_none());
            drop(replacement);
            fs::write(root.path().join(format!("{engine}.second.stop")),b"stop").unwrap();
            assert!(second.0.wait().unwrap().success());drop(second);
            drop(other_slot);
            for index in 0..WORKER_SLOTS {
                assert_eq!(fs::metadata(root.path().join(format!("capabilities/managed-v2/.locks/{engine}.worker-{index}.lock"))).unwrap().len(),0);
            }
            assert!(try_acquire(root.path(),engine,Mode::Exclusive).unwrap().is_some());
        }
        for engine in ["typst","ocr"] {
            assert_eq!(fs::metadata(root.path().join(format!("capabilities/managed-v2/.locks/{engine}.lock"))).unwrap().len(),0);
        }
    }
    #[test]
    fn worker_slots_fail_closed_for_unknown_engines_and_corrupt_files() {
        let root=tempfile::tempdir().unwrap();
        for id in ["fonts","pdfium","../outside","latex.worker-2"] {
            assert!(try_worker_slot(root.path(),id).is_err());
        }
        assert_eq!(fs::read_dir(root.path()).unwrap().count(),0);
        fs::create_dir_all(root.path().join("capabilities/managed-v2/.locks")).unwrap();
        let file=root.path().join("capabilities/managed-v2/.locks/latex.worker-0.lock");
        fs::write(&file,b"Preserve unknown user bytes").unwrap();
        assert!(try_worker_slot(root.path(),"latex").is_err());
        assert_eq!(fs::read(&file).unwrap(),b"Preserve unknown user bytes");
        assert!(!root.path().join("capabilities/managed-v2/.locks/latex.worker-1.lock").exists());
    }
    #[test]
    fn invalid_names_and_nonempty_or_redirected_paths_are_not_overwritten() {
        let root=tempfile::tempdir().unwrap();
        assert!(try_acquire(root.path(),"../outside",Mode::Exclusive).is_err());
        assert!(!root.path().join("capabilities").exists());
        fs::create_dir_all(root.path().join("capabilities/managed-v2/.locks")).unwrap();
        let file=root.path().join("capabilities/managed-v2/.locks/fonts.lock");fs::write(&file,b"Synthetic user data").unwrap();
        assert!(try_acquire(root.path(),"fonts",Mode::Exclusive).is_err());
        assert_eq!(fs::read(&file).unwrap(),b"Synthetic user data");
        fs::remove_file(&file).unwrap();fs::create_dir(&file).unwrap();
        assert!(try_acquire(root.path(),"fonts",Mode::Shared).is_err());
        #[cfg(unix)] {
            fs::remove_dir(&file).unwrap();
            let outside=root.path().join("outside");fs::write(&outside,b"Synthetic outside").unwrap();
            std::os::unix::fs::symlink(&outside,&file).unwrap();
            assert!(try_acquire(root.path(),"fonts",Mode::Shared).is_err());
            assert_eq!(fs::read(outside).unwrap(),b"Synthetic outside");
        }
    }
}
