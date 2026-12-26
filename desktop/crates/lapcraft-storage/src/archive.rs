use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::ZipArchive;

use lapcraft_formats::{LapRecord, validate_record};

pub const MAX_ENTRIES: usize = 100_000;
pub const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_PROFILES_BYTES: u64 = 1024 * 1024;
const MAX_ENTRY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const FORMAT: u32 = 2;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryManifest {
    pub format: u32,
    pub exported_at: String,
    pub laps: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub laps: usize,
    pub skipped: usize,
    pub failed: usize,
}

#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("invalid archive: {0}")]
    Invalid(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn import_archive(root_dir: &Path, bytes: &[u8]) -> Result<ImportReport, ArchiveError> {
    let laps_dir = root_dir.join("laps");
    fs::create_dir_all(&laps_dir)?;
    sweep_staging(&laps_dir);
    let staging = laps_dir.join(format!(".import-{}", uuid_like()));
    fs::create_dir_all(&staging)?;

    let result = import_into(&laps_dir, &staging, bytes);
    let _ = fs::remove_dir_all(&staging);
    result
}

fn import_into(
    laps_dir: &Path,
    staging: &Path,
    bytes: &[u8],
) -> Result<ImportReport, ArchiveError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
    if archive.len() > MAX_ENTRIES {
        return Err(ArchiveError::Invalid("too many archive entries".to_owned()));
    }
    let mut manifest: Option<LibraryManifest> = None;
    let mut read_bytes: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_owned();
        let declared = entry.size();
        if declared > MAX_ENTRY_BYTES {
            return Err(ArchiveError::Invalid(format!(
                "archive entry too large: {name}"
            )));
        }
        match name.as_str() {
            "library.json" => {
                let data = read_limited(&mut entry, MAX_MANIFEST_BYTES)?;
                read_bytes += data.len() as u64;
                manifest = Some(
                    serde_json::from_slice::<LibraryManifest>(&data)
                        .map_err(|error| ArchiveError::Invalid(error.to_string()))?,
                );
            }
            "profiles.json" => {
                let data = read_limited(&mut entry, MAX_PROFILES_BYTES)?;
                read_bytes += data.len() as u64;
            }
            _ => {
                let relative = safe_entry_path(&name)?;
                let target = staging.join(relative);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut output = fs::File::create(&target)?;
                let copied = copy_limited(&mut entry, &mut output, MAX_ENTRY_BYTES)?;
                read_bytes += copied;
                if read_bytes > MAX_TOTAL_BYTES {
                    return Err(ArchiveError::Invalid("archive too large".to_owned()));
                }
            }
        }
        if read_bytes > MAX_TOTAL_BYTES {
            return Err(ArchiveError::Invalid("archive too large".to_owned()));
        }
    }

    let manifest =
        manifest.ok_or_else(|| ArchiveError::Invalid("missing library.json".to_owned()))?;
    if manifest.format != FORMAT {
        return Err(ArchiveError::Invalid(format!(
            "unsupported library format {}; expected {FORMAT}",
            manifest.format
        )));
    }

    let mut report = ImportReport::default();
    for entry in fs::read_dir(staging)? {
        let dir = entry?.path();
        if !dir.is_dir() {
            continue;
        }
        let id = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        if !valid_id(&id) {
            report.failed += 1;
            let _ = fs::remove_dir_all(&dir);
            continue;
        }
        if laps_dir.join(&id).exists() {
            report.skipped += 1;
            let _ = fs::remove_dir_all(&dir);
            continue;
        }
        if valid_staged_lap(&dir) && fs::rename(&dir, laps_dir.join(&id)).is_ok() {
            report.laps += 1;
        } else {
            report.failed += 1;
            let _ = fs::remove_dir_all(&dir);
        }
    }
    Ok(report)
}

fn valid_staged_lap(dir: &Path) -> bool {
    let Ok(lap_json) = fs::read_to_string(dir.join("lap.json")) else {
        return false;
    };
    let Ok(record) = LapRecord::from_json(&lap_json) else {
        return false;
    };
    if validate_record(&record).is_err() {
        return false;
    }
    let Ok(telemetry) = fs::read(dir.join("lap.gt7lap")) else {
        return false;
    };
    lapcraft_formats::validate_telemetry_header(&telemetry).is_ok()
}

fn safe_entry_path(name: &str) -> Result<PathBuf, ArchiveError> {
    let normalized = name.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    let unsafe_path = normalized.starts_with('/')
        || !normalized.starts_with("library/")
        || parts
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == "..");
    if unsafe_path || parts.len() < 3 {
        return Err(ArchiveError::Invalid(format!(
            "unsafe archive entry: {name}"
        )));
    }
    let mut path = PathBuf::new();
    for part in &parts[1..] {
        path.push(part);
    }
    Ok(path)
}

fn read_limited(reader: &mut impl Read, limit: u64) -> Result<Vec<u8>, ArchiveError> {
    let mut data = Vec::new();
    reader
        .by_ref()
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
    if data.len() as u64 > limit {
        return Err(ArchiveError::Invalid("archive entry too large".to_owned()));
    }
    Ok(data)
}

fn copy_limited(
    reader: &mut impl Read,
    output: &mut impl std::io::Write,
    limit: u64,
) -> Result<u64, ArchiveError> {
    let mut limited = reader.take(limit + 1);
    let copied = std::io::copy(&mut limited, output)?;
    if copied > limit {
        return Err(ArchiveError::Invalid("archive entry too large".to_owned()));
    }
    Ok(copied)
}

fn sweep_staging(laps_dir: &Path) {
    for entry in fs::read_dir(laps_dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if entry.path().is_dir() && name.to_string_lossy().starts_with(".import-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_alphanumeric()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("{nanos:x}-{}", std::process::id())
}
