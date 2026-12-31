use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use lapcraft_domain::profile::{DriverProfile, valid_archive_profile};
use lapcraft_formats::{LapOrigin, LapRecord, validate_record};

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
    pub profiles: Vec<DriverProfile>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub laps: usize,
    pub bytes: u64,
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
    let mut profiles: Vec<DriverProfile> = Vec::new();
    let mut read_bytes: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?
            .into_owned();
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
                let parsed =
                    serde_json::from_slice::<Vec<DriverProfile>>(&data).unwrap_or_default();
                profiles = parsed.into_iter().filter(valid_archive_profile).collect();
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

    let mut report = ImportReport {
        profiles,
        ..ImportReport::default()
    };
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

pub fn export_archive(
    root_dir: &Path,
    lap_ids: &[String],
    exported_at: &str,
    profiles_json: Option<&str>,
) -> Result<(Vec<u8>, ExportReport), ArchiveError> {
    struct Entry {
        id: String,
        lap_json: String,
        files: Vec<(String, Vec<u8>)>,
    }
    let mut entries = Vec::new();
    for id in lap_ids {
        if !valid_id(id) {
            continue;
        }
        let dir = root_dir.join("laps").join(id);
        let Ok(lap_text) = fs::read_to_string(dir.join("lap.json")) else {
            continue;
        };
        let Ok(record) = LapRecord::from_json(&lap_text) else {
            continue;
        };
        if validate_record(&record).is_err() || record.origin == LapOrigin::Fetched {
            continue;
        }
        let mut files = Vec::new();
        for name in ["lap.gt7lap", "replay.mp4", "source.mp4", "raw.mp4"] {
            let path = dir.join(name);
            if path.is_file() {
                files.push((name.to_owned(), fs::read(path)?));
            }
        }
        let exported = LapRecord {
            schema_version: 4,
            ..record
        };
        let lap_json = serde_json::to_string(&exported)
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
        entries.push(Entry {
            id: id.clone(),
            lap_json,
            files,
        });
    }
    let profiles = profiles_json.map(str::as_bytes);
    let bytes: u64 = entries
        .iter()
        .map(|entry| {
            entry.lap_json.len() as u64
                + entry
                    .files
                    .iter()
                    .map(|(_, data)| data.len() as u64)
                    .sum::<u64>()
        })
        .sum::<u64>()
        + profiles.map_or(0, |data| data.len() as u64);
    let manifest = LibraryManifest {
        format: FORMAT,
        exported_at: exported_at.to_owned(),
        laps: entries.len(),
        bytes,
    };
    let manifest_json = serde_json::to_string(&manifest)
        .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        write_entry(&mut zip, "library.json", manifest_json.as_bytes(), false)?;
        if let Some(data) = profiles {
            write_entry(&mut zip, "profiles.json", data, false)?;
        }
        for entry in &entries {
            let prefix = format!("library/{}", entry.id);
            write_entry(
                &mut zip,
                &format!("{prefix}/lap.json"),
                entry.lap_json.as_bytes(),
                false,
            )?;
            for (name, data) in &entry.files {
                write_entry(
                    &mut zip,
                    &format!("{prefix}/{name}"),
                    data,
                    name.ends_with(".mp4"),
                )?;
            }
        }
        zip.finish()
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
    }
    let report = ExportReport {
        laps: entries.len(),
        bytes: bytes + manifest_json.len() as u64,
    };
    Ok((cursor.into_inner(), report))
}

fn write_entry(
    zip: &mut ZipWriter<&mut Cursor<Vec<u8>>>,
    name: &str,
    data: &[u8],
    stored: bool,
) -> Result<(), ArchiveError> {
    let method = if stored {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    let options = SimpleFileOptions::default().compression_method(method);
    zip.start_file(name, options)
        .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
    zip.write_all(data)?;
    Ok(())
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
