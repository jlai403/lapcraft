use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::api::CommunityApi;
use crate::error::CommunityError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipDownload {
    pub written: u64,
    pub total_bytes: Option<u64>,
    pub resumed: bool,
}

pub trait ClipSink {
    fn reset(&mut self) -> Result<(), String>;
    fn write(&mut self, bytes: &[u8]) -> Result<(), String>;
}

pub struct FileClipSink {
    file: File,
}

impl FileClipSink {
    pub fn create(path: &Path) -> Result<Self, CommunityError> {
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(|error| CommunityError::Failed(error.to_string()))?;
        Ok(Self { file })
    }

    pub fn resume(path: &Path) -> Result<Self, CommunityError> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|error| CommunityError::Failed(error.to_string()))?;
        file.seek(SeekFrom::End(0))
            .map_err(|error| CommunityError::Failed(error.to_string()))?;
        Ok(Self { file })
    }

    pub fn file_len(&self) -> Result<u64, CommunityError> {
        self.file
            .metadata()
            .map(|metadata| metadata.len())
            .map_err(|error| CommunityError::Failed(error.to_string()))
    }

    pub fn finish(&mut self) -> Result<(), CommunityError> {
        self.file
            .flush()
            .map_err(|error| CommunityError::Failed(error.to_string()))
    }
}

impl ClipSink for FileClipSink {
    fn reset(&mut self) -> Result<(), String> {
        self.file.set_len(0).map_err(|error| error.to_string())?;
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.file
            .write_all(bytes)
            .map_err(|error| error.to_string())
    }
}

pub fn download_clip_to_file(
    api: &dyn CommunityApi,
    server_id: &str,
    target: &Path,
    resume: bool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, CommunityError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| CommunityError::Failed(error.to_string()))?;
    }
    let temp = temp_path(target);
    if !resume && temp.exists() {
        fs::remove_file(&temp).map_err(|error| CommunityError::Failed(error.to_string()))?;
    }
    let offset = if resume {
        fs::metadata(&temp)
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    } else {
        0
    };
    let mut sink = if offset > 0 {
        FileClipSink::resume(&temp)?
    } else {
        FileClipSink::create(&temp)?
    };
    api.download_clip(server_id, offset, &mut sink, on_progress)?;
    sink.finish()?;
    drop(sink);
    replace_file(&temp, target)?;
    fs::metadata(target)
        .map(|metadata| metadata.len())
        .map_err(|error| CommunityError::Failed(error.to_string()))
}

fn temp_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

fn backup_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

fn replace_file(temp: &Path, target: &Path) -> Result<(), CommunityError> {
    if fs::rename(temp, target).is_ok() {
        return Ok(());
    }
    if !target.is_file() {
        return Err(CommunityError::Failed(
            "The replay could not be saved.".to_owned(),
        ));
    }
    let backup = backup_path(target);
    if backup.exists() {
        fs::remove_file(&backup).map_err(|error| CommunityError::Failed(error.to_string()))?;
    }
    fs::rename(target, &backup)
        .map_err(|_| CommunityError::Failed("The replay could not be saved.".to_owned()))?;
    match fs::rename(temp, target) {
        Ok(()) => {
            let _ = fs::remove_file(&backup);
            Ok(())
        }
        Err(_) => {
            let _ = fs::rename(&backup, target);
            Err(CommunityError::Failed(
                "The replay could not be saved.".to_owned(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::replace_file;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn failed_fallback_rename_restores_existing_target() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lapcraft-community-replace-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("replay.mp4");
        fs::write(&target, b"old").unwrap();
        let missing_temp = dir.join("replay.mp4.tmp");
        let result = replace_file(&missing_temp, &target);
        assert!(result.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(!dir.join("replay.mp4.bak").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
