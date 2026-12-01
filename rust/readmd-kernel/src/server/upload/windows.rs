use super::*;
use ::windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
};
use std::{
    fs::OpenOptions,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    sync::Arc,
};

const REPARSE: u32 = 0x00200000;
const BACKUP: u32 = 0x02000000;
pub(super) struct Directory {
    path: PathBuf,
    _anchors: Vec<Arc<File>>,
    identity: (u64, u64, u64),
}
fn identity(file: &File) -> io::Result<(u64, u64, u64)> {
    let mut value = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut value)
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
    }
    Ok((
        value.dwVolumeSerialNumber as u64,
        ((value.nFileIndexHigh as u64) << 32) | value.nFileIndexLow as u64,
        ((value.ftCreationTime.dwHighDateTime as u64) << 32)
            | value.ftCreationTime.dwLowDateTime as u64,
    ))
}
fn directory(path: &Path, sharing: u32) -> io::Result<File> {
    let file = OpenOptions::new()
        .access_mode(0x80)
        .share_mode(sharing)
        .custom_flags(REPARSE | BACKUP)
        .open(path)?;
    let info = file.metadata()?;
    if !info.is_dir() || info.file_attributes() & 0x400 != 0 {
        return Err(invalid());
    }
    Ok(file)
}
impl Directory {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(invalid());
        }
        let mut prefix = PathBuf::new();
        let mut anchors = Vec::new();
        for part in path.components() {
            match part {
                Component::Prefix(_) => {
                    prefix.push(part.as_os_str());
                    continue;
                }
                Component::RootDir | Component::Normal(_) => prefix.push(part.as_os_str()),
                _ => return Err(invalid()),
            }
            // Keep every ancestor stable against deletion, rename and reparse
            // mutation while the full-path CREATE_NEW call is in progress.
            anchors.push(Arc::new(directory(&prefix, 1)?));
        }
        let id = identity(anchors.last().ok_or_else(invalid)?)?;
        Ok(Self {
            path: path.into(),
            _anchors: anchors,
            identity: id,
        })
    }
    pub(super) fn child(&self, name: &str, exclusive: bool) -> io::Result<Self> {
        let path = self.path.join(name);
        if let Err(error) = std::fs::create_dir(&path) {
            if exclusive || error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        let file = directory(&path, 1)?;
        let id = identity(&file)?;
        let mut anchors = self._anchors.clone();
        anchors.push(Arc::new(file));
        Ok(Self {
            path,
            _anchors: anchors,
            identity: id,
        })
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    pub(super) fn still_named(&self) -> bool {
        directory(&self.path, 7)
            .is_ok_and(|file| identity(&file).is_ok_and(|id| id == self.identity))
    }
    pub(super) fn create_file(&self, name: &str) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(7)
            .custom_flags(REPARSE)
            .open(self.path.join(name))
    }
    pub(super) fn read_file(&self, name: &str) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(7)
            .custom_flags(REPARSE)
            .open(self.path.join(name))?;
        if !file.metadata()?.is_file() || file.metadata()?.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
        Ok(file)
    }
    pub(super) fn names_file(&self, name: &str, file: &File) -> io::Result<bool> {
        Ok(identity(file)? == identity(&self.read_file(name)?)?)
    }
    pub(super) fn witness(&self) -> io::Result<File> {
        let file = directory(&self.path, 7)?;
        if identity(&file)? != self.identity {
            return Err(invalid());
        }
        Ok(file)
    }
}
