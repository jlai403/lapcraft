use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lapcraft_domain::Sample;
use lapcraft_formats::{
    BRAKE_BALANCE_LEVELS, LapOrigin, LapRecord, PublishedRef, TCS_LEVELS, TyreCompound,
    decode_telemetry, encode_telemetry, validate_record,
};
use serde::Serialize;
use thiserror::Error;

use crate::published::PublishedState;

#[derive(Debug, Error)]
pub enum LapError {
    #[error("invalid lap id")]
    InvalidId,
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("invalid lap record: {0}")]
    InvalidRecord(String),
    #[error("invalid telemetry: {0}")]
    InvalidTelemetry(String),
    #[error("missing lap record")]
    MissingRecord,
    #[error("missing replay source")]
    MissingSource,
    #[error("empty clip file")]
    EmptyClip,
    #[error("fetched lap is read-only")]
    ReadOnly,
    #[error("published lap id is retired")]
    PublishedIdRetired,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LapSummary {
    pub lap_id: String,
    pub lap_time_ms: i32,
    pub created_at: String,
    pub track_id: String,
    pub track_label: String,
    pub car_name: String,
    pub car_code: i32,
    pub has_replay: bool,
    pub replay_pending: bool,
    pub driver_psn_id: Option<String>,
    pub driver_country: Option<String>,
    pub event: Option<lapcraft_formats::EventTag>,
    pub tyre: Option<TyreCompound>,
    pub tcs: Option<i32>,
    pub brake_balance: Option<i32>,
    pub video_bytes: u64,
    pub telemetry_bytes: u64,
    pub pending_bytes: u64,
    pub lap_count: i32,
    pub origin: LapOrigin,
    pub published: Option<PublishedRef>,
    pub published_here: bool,
    pub published_elsewhere: bool,
    #[serde(skip)]
    pub published_state: PublishedState,
}

impl LapSummary {
    pub fn published_here(&self) -> bool {
        self.published_here
    }

    pub fn published_elsewhere(&self) -> bool {
        self.published_elsewhere
    }

    pub fn can_compare_with(&self, primary: &Self) -> bool {
        self.track_key() == primary.track_key()
            && self.event.as_ref().map(|event| event.match_key())
                == primary.event.as_ref().map(|event| event.match_key())
    }

    pub fn track_key(&self) -> String {
        if self.track_id.trim().is_empty() {
            self.track_label.trim().to_lowercase()
        } else {
            self.track_id.clone()
        }
    }
}

pub struct LapStore {
    root_dir: PathBuf,
}

impl LapStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn laps_dir(&self) -> PathBuf {
        self.root_dir.join("laps")
    }

    pub fn lap_dir(&self, id: &str) -> Result<PathBuf, LapError> {
        if !valid_id(id) {
            return Err(LapError::InvalidId);
        }
        Ok(self.laps_dir().join(id))
    }

    pub fn has_lap(&self, id: &str) -> bool {
        self.lap_dir(id)
            .is_ok_and(|dir| dir.join("lap.json").is_file())
    }

    pub fn list_ids(&self) -> Vec<String> {
        let mut entries: Vec<String> = fs::read_dir(self.laps_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.') && valid_id(name))
            .collect();
        entries.sort_by(|left, right| {
            let left_time = self
                .load(left)
                .map(|record| record.captured_at)
                .unwrap_or_default();
            let right_time = self
                .load(right)
                .map(|record| record.captured_at)
                .unwrap_or_default();
            right_time.cmp(&left_time).then_with(|| left.cmp(right))
        });
        entries
    }

    pub fn load(&self, id: &str) -> Option<LapRecord> {
        let dir = self.lap_dir(id).ok()?;
        let text = fs::read_to_string(dir.join("lap.json")).ok()?;
        let record = LapRecord::from_json(&text).ok()?;
        validate_record(&record).ok()?;
        Some(record)
    }

    pub fn save(&self, id: &str, record: &LapRecord) -> Result<(), LapError> {
        validate_record(record).map_err(LapError::InvalidRecord)?;
        let dir = self.lap_dir(id)?;
        fs::create_dir_all(&dir)?;
        let mut stored = record.clone();
        stored.schema_version = 4;
        let text = stored
            .to_json_pretty()
            .map_err(|error| LapError::InvalidRecord(error.to_string()))?;
        write_atomic(&dir.join("lap.json"), text.as_bytes())?;
        Ok(())
    }

    pub fn write_fetched(
        &self,
        id: &str,
        record: &LapRecord,
        telemetry: &[u8],
    ) -> Result<bool, LapError> {
        let dir = self.lap_dir(id)?;
        if self.is_published_id_retired(id) {
            return Err(LapError::PublishedIdRetired);
        }
        if self.has_lap(id) {
            return Ok(false);
        }
        let mut stored = record.clone();
        stored.schema_version = 4;
        stored.origin = LapOrigin::Fetched;
        if let Some(published) = &stored.published
            && self.is_published_id_retired(&published.id)
        {
            return Err(LapError::PublishedIdRetired);
        }
        validate_record(&stored).map_err(LapError::InvalidRecord)?;
        lapcraft_formats::validate_telemetry_header(telemetry)
            .map_err(|error| LapError::InvalidTelemetry(error.to_string()))?;
        self.write_lap_files(&dir, &stored, telemetry)?;
        Ok(true)
    }

    pub fn write_restored(
        &self,
        id: &str,
        record: &LapRecord,
        telemetry: &[u8],
    ) -> Result<bool, LapError> {
        let dir = self.lap_dir(id)?;
        if self.is_published_id_retired(id) {
            return Err(LapError::PublishedIdRetired);
        }
        if self.has_lap(id) {
            return Ok(false);
        }
        let mut stored = record.clone();
        stored.schema_version = 4;
        stored.origin = LapOrigin::Captured;
        if let Some(published) = &stored.published
            && self.is_published_id_retired(&published.id)
        {
            return Err(LapError::PublishedIdRetired);
        }
        validate_record(&stored).map_err(LapError::InvalidRecord)?;
        lapcraft_formats::validate_telemetry_header(telemetry)
            .map_err(|error| LapError::InvalidTelemetry(error.to_string()))?;
        self.write_lap_files(&dir, &stored, telemetry)?;
        Ok(true)
    }

    pub(crate) fn write_lap_files(
        &self,
        dir: &Path,
        record: &LapRecord,
        telemetry: &[u8],
    ) -> Result<(), LapError> {
        let existed = dir.exists();
        fs::create_dir_all(dir)?;
        let result = (|| -> Result<(), LapError> {
            write_atomic(&dir.join("lap.gt7lap"), telemetry)?;
            let text = record
                .to_json_pretty()
                .map_err(|error| LapError::InvalidRecord(error.to_string()))?;
            write_atomic(&dir.join("lap.json"), text.as_bytes())?;
            Ok(())
        })();
        if result.is_err() && !existed {
            let _ = fs::remove_dir_all(dir);
        }
        result
    }

    pub fn update_fetched(
        &self,
        id: &str,
        record: &LapRecord,
    ) -> Result<Option<LapRecord>, LapError> {
        self.lap_dir(id)?;
        if self.is_published_id_retired(id) {
            return Err(LapError::PublishedIdRetired);
        }
        let Some(existing) = self.load(id) else {
            return Ok(None);
        };
        if existing.origin != LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        let mut stored = record.clone();
        stored.schema_version = 4;
        stored.origin = LapOrigin::Fetched;
        if let Some(published) = &stored.published
            && self.is_published_id_retired(&published.id)
        {
            return Err(LapError::PublishedIdRetired);
        }
        validate_record(&stored).map_err(LapError::InvalidRecord)?;
        self.save(id, &stored)?;
        Ok(Some(LapRecord {
            schema_version: 4,
            ..stored
        }))
    }

    pub fn fetched_replay_target(&self, id: &str) -> Result<PathBuf, LapError> {
        let Some(record) = self.load(id) else {
            return Err(LapError::MissingRecord);
        };
        if record.origin != LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        let dir = self.lap_dir(id)?;
        fs::create_dir_all(&dir)?;
        Ok(dir.join("replay.mp4"))
    }

    pub fn fetched_replay_staging_path(&self, id: &str) -> Result<PathBuf, LapError> {
        let mut path = self.fetched_replay_target(id)?.into_os_string();
        path.push(".tmp");
        Ok(PathBuf::from(path))
    }

    pub fn mark_published(
        &self,
        id: &str,
        published: Option<PublishedRef>,
    ) -> Result<Option<LapRecord>, LapError> {
        let Some(mut record) = self.load(id) else {
            return Ok(None);
        };
        if record.origin == LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        if let Some(target) = &published {
            if !valid_id(&target.id) {
                return Err(LapError::InvalidId);
            }
            if self.is_published_id_retired(&target.id) {
                return Err(LapError::PublishedIdRetired);
            }
        }
        if let Some(previous) = &record.published {
            let same = published
                .as_ref()
                .is_some_and(|target| target.id == previous.id);
            if !same && valid_id(&previous.id) {
                self.retire_published_id(&previous.id)?;
            }
        }
        record.published = published;
        self.save(id, &record)?;
        Ok(Some(LapRecord {
            schema_version: 4,
            ..record
        }))
    }

    pub fn retire_published_id(&self, server_id: &str) -> Result<(), LapError> {
        if !valid_id(server_id) {
            return Err(LapError::InvalidId);
        }
        let mut retired = self.read_retired_published_ids();
        if retired.insert(server_id.to_owned()) {
            self.write_retired_published_ids(&retired)?;
        }
        Ok(())
    }

    pub fn is_published_id_retired(&self, server_id: &str) -> bool {
        self.read_retired_published_ids().contains(server_id)
    }

    pub fn retired_published_ids(&self) -> Vec<String> {
        self.read_retired_published_ids().into_iter().collect()
    }

    fn retired_published_path(&self) -> PathBuf {
        self.root_dir.join("retired-published.json")
    }

    fn read_retired_published_ids(&self) -> BTreeSet<String> {
        let Ok(text) = fs::read_to_string(self.retired_published_path()) else {
            return BTreeSet::new();
        };
        serde_json::from_str::<Vec<String>>(&text)
            .map(|ids| ids.into_iter().collect())
            .unwrap_or_default()
    }

    fn write_retired_published_ids(&self, ids: &BTreeSet<String>) -> Result<(), LapError> {
        let list: Vec<&String> = ids.iter().collect();
        let text = serde_json::to_string_pretty(&list)
            .map_err(|error| LapError::InvalidRecord(error.to_string()))?;
        write_atomic(&self.retired_published_path(), text.as_bytes())?;
        Ok(())
    }

    pub fn read_samples(&self, id: &str) -> Result<Vec<Sample>, LapError> {
        let dir = self.lap_dir(id)?;
        let bytes = fs::read(dir.join("lap.gt7lap"))?;
        decode_telemetry(&bytes).map_err(|error| LapError::InvalidTelemetry(error.to_string()))
    }

    pub fn write_samples(&self, id: &str, samples: &[Sample]) -> Result<(), LapError> {
        if self
            .load(id)
            .is_some_and(|record| record.origin == LapOrigin::Fetched)
        {
            return Err(LapError::ReadOnly);
        }
        let dir = self.lap_dir(id)?;
        fs::create_dir_all(&dir)?;
        write_atomic(&dir.join("lap.gt7lap"), &encode_telemetry(samples))?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> bool {
        let Ok(dir) = self.lap_dir(id) else {
            return false;
        };
        if !dir.is_dir() {
            return false;
        }
        fs::remove_dir_all(dir).is_ok()
    }

    pub fn set_tyre(
        &self,
        id: &str,
        tyre: Option<TyreCompound>,
    ) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| record.tyre = tyre)
    }

    pub fn set_tcs(&self, id: &str, tcs: Option<i32>) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| {
            record.tcs = tcs.map(|value| value.clamp(*TCS_LEVELS.start(), *TCS_LEVELS.end()))
        })
    }

    pub fn set_brake_balance(
        &self,
        id: &str,
        balance: Option<i32>,
    ) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| {
            record.brake_balance = balance.map(|value| {
                value.clamp(*BRAKE_BALANCE_LEVELS.start(), *BRAKE_BALANCE_LEVELS.end())
            })
        })
    }

    pub fn set_driver(
        &self,
        id: &str,
        psn_id: Option<String>,
    ) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| {
            record.driver_psn_id = psn_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
    }

    pub fn set_event(
        &self,
        id: &str,
        event: Option<lapcraft_formats::EventTag>,
    ) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| record.event = event)
    }

    pub fn update_metadata(
        &self,
        id: &str,
        update: impl FnOnce(&mut LapRecord),
    ) -> Result<Option<LapRecord>, LapError> {
        let Some(mut record) = self.load(id) else {
            return Ok(None);
        };
        if record.origin == LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        update(&mut record);
        validate_record(&record).map_err(LapError::InvalidRecord)?;
        self.save(id, &record)?;
        Ok(Some(LapRecord {
            schema_version: 4,
            ..record
        }))
    }
    pub fn rename_track(&self, id: &str, label: String) -> Result<Option<LapRecord>, LapError> {
        self.update(id, |record| record.track_label = label)
    }

    pub fn copy_source(&self, id: &str, source: &Path) -> Result<PathBuf, LapError> {
        let dir = self.lap_dir(id)?;
        if !self.has_lap(id) {
            return Err(LapError::MissingRecord);
        }
        if self
            .load(id)
            .is_some_and(|record| record.origin == LapOrigin::Fetched)
        {
            return Err(LapError::ReadOnly);
        }
        if !source.is_file() {
            return Err(LapError::MissingSource);
        }
        if fs::metadata(source).map_or(true, |meta| meta.len() == 0) {
            return Err(LapError::EmptyClip);
        }
        fs::create_dir_all(&dir)?;
        let destination = dir.join("source.mp4");
        let temp = dir.join("source.mp4.tmp");
        let _ = fs::remove_file(&temp);
        if let Err(error) = copy_file(source, &temp) {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        replace_file(&temp, &destination)?;
        delete_scrub_artifacts(&dir);
        Ok(destination)
    }

    pub fn discard_source(&self, id: &str) -> Result<bool, LapError> {
        if self
            .load(id)
            .is_some_and(|record| record.origin == LapOrigin::Fetched)
        {
            return Err(LapError::ReadOnly);
        }
        let dir = self.lap_dir(id)?;
        let existed = dir.join("source.mp4").is_file();
        let _ = fs::remove_file(dir.join("source.mp4"));
        delete_scrub_artifacts(&dir);
        Ok(existed)
    }

    pub fn attach_trimmed_clip(
        &self,
        id: &str,
        trimmed: &Path,
        lead_in_ms: i32,
    ) -> Result<Option<LapRecord>, LapError> {
        let dir = self.lap_dir(id)?;
        let Some(record) = self.load(id) else {
            return Ok(None);
        };
        if record.origin == LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        if !trimmed.is_file() {
            return Err(LapError::MissingSource);
        }
        if fs::metadata(trimmed).map_or(true, |meta| meta.len() == 0) {
            return Err(LapError::EmptyClip);
        }
        fs::create_dir_all(&dir)?;
        let stage = dir.join("replay.mp4.tmp");
        if trimmed != stage {
            let _ = fs::remove_file(&stage);
            if let Err(error) = copy_file(trimmed, &stage) {
                let _ = fs::remove_file(&stage);
                return Err(error.into());
            }
        }
        let destination = dir.join("replay.mp4");
        let backup = dir.join("replay.mp4.bak");
        let _ = fs::remove_file(&backup);
        let had_clip = destination.is_file();
        if had_clip {
            fs::rename(&destination, &backup)?;
        }
        if let Err(error) = fs::rename(&stage, &destination) {
            if had_clip {
                let _ = fs::rename(&backup, &destination);
            }
            return Err(error.into());
        }
        let updated = LapRecord {
            lead_in_ms,
            ..record
        };
        if let Err(error) = self.save(id, &updated) {
            let _ = fs::remove_file(&destination);
            if had_clip {
                let _ = fs::rename(&backup, &destination);
            }
            return Err(error);
        }
        let _ = fs::remove_file(&backup);
        let _ = fs::remove_file(dir.join("source.mp4"));
        delete_scrub_artifacts(&dir);
        Ok(Some(updated))
    }

    pub fn recover_replay_artifacts(&self, id: &str) -> Result<(), LapError> {
        let dir = self.lap_dir(id)?;
        if !dir.is_dir() {
            return Ok(());
        }
        let destination = dir.join("replay.mp4");
        let backup = dir.join("replay.mp4.bak");
        if !destination.is_file() && backup.is_file() {
            fs::rename(&backup, &destination)?;
        }
        delete_scrub_artifacts(&dir);
        Ok(())
    }

    pub fn attach_clip(&self, id: &str, lead_in_ms: i32) -> Result<Option<LapRecord>, LapError> {
        let Some(updated) = self.update(id, |record| record.lead_in_ms = lead_in_ms)? else {
            return Ok(None);
        };
        let dir = self.lap_dir(id)?;
        let _ = fs::remove_file(dir.join("source.mp4"));
        delete_scrub_artifacts(&dir);
        Ok(Some(updated))
    }

    pub fn remove_replay(&self, id: &str) -> Result<bool, LapError> {
        let dir = self.lap_dir(id)?;
        if !dir.is_dir() {
            return Ok(false);
        }
        let record = self.load(id);
        if record
            .as_ref()
            .is_some_and(|record| record.origin == LapOrigin::Fetched)
        {
            return Err(LapError::ReadOnly);
        }
        let had_clip = ["replay.mp4", "source.mp4", "raw.mp4"]
            .iter()
            .any(|name| dir.join(name).is_file());
        delete_replay_artifacts(&dir);
        if let Some(record) = record {
            self.save(
                id,
                &LapRecord {
                    lead_in_ms: 0,
                    ..record
                },
            )?;
        }
        Ok(had_clip)
    }

    pub fn summaries(&self, account_id: Option<&str>) -> Vec<LapSummary> {
        let mut summaries: Vec<LapSummary> = self
            .list_ids()
            .into_iter()
            .filter_map(|id| {
                let _ = self.recover_replay_artifacts(&id);
                self.summary_with_account(&id, account_id)
            })
            .collect();
        summaries.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| left.lap_id.cmp(&right.lap_id))
        });
        summaries
    }

    pub fn summary(&self, id: &str) -> Option<LapSummary> {
        self.summary_with_account(id, None)
    }

    pub fn summary_with_account(&self, id: &str, account_id: Option<&str>) -> Option<LapSummary> {
        let record = self.load(id)?;
        let dir = self.lap_dir(id).ok()?;
        let size = |name: &str| {
            fs::metadata(dir.join(name))
                .ok()
                .filter(|meta| meta.is_file())
                .map_or(0, |meta| meta.len())
        };
        let replay = dir.join("replay.mp4");
        let pending = dir.join("source.mp4");
        let published_here = record.origin == LapOrigin::Captured
            && record
                .published
                .as_ref()
                .is_some_and(|published| published.is_active_for(account_id));
        let published_elsewhere = record.origin == LapOrigin::Captured
            && record.published.is_some()
            && account_id.is_some()
            && !published_here;
        let published_state = PublishedState::from_record(&record, account_id);
        Some(LapSummary {
            lap_id: id.to_owned(),
            lap_time_ms: record.lap_time_ms,
            created_at: record.captured_at,
            track_id: record.track_id,
            track_label: record.track_label,
            car_name: record.car_name,
            car_code: record.car_code,
            has_replay: replay.is_file(),
            replay_pending: pending.is_file(),
            driver_psn_id: record.driver_psn_id,
            driver_country: record.driver_country,
            event: record.event,
            tyre: record.tyre,
            tcs: record.tcs,
            brake_balance: record.brake_balance,
            video_bytes: size("replay.mp4"),
            telemetry_bytes: size("lap.gt7lap"),
            pending_bytes: size("source.mp4"),
            lap_count: record.lap_count,
            origin: record.origin,
            published: record.published,
            published_here,
            published_elsewhere,
            published_state,
        })
    }

    fn update(
        &self,
        id: &str,
        update: impl FnOnce(&mut LapRecord),
    ) -> Result<Option<LapRecord>, LapError> {
        let Some(mut record) = self.load(id) else {
            return Ok(None);
        };
        if record.origin == LapOrigin::Fetched {
            return Err(LapError::ReadOnly);
        }
        update(&mut record);
        self.save(id, &record)?;
        Ok(Some(LapRecord {
            schema_version: 4,
            ..record
        }))
    }
}

fn copy_file(source: &Path, destination: &Path) -> io::Result<()> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::create(destination)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(())
}

fn replace_file(temp: &Path, destination: &Path) -> io::Result<()> {
    match fs::rename(temp, destination) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(destination);
            fs::rename(temp, destination)
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!("{file_name}.{}.{}.tmp", std::process::id(), unique));
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(path);
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
    }
    Ok(())
}

pub(crate) fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let first = bytes[0];
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn delete_scrub_artifacts(dir: &Path) {
    for suffix in [".tmp", ".bak", ".compact.mp4", ".reencode.mp4"] {
        let _ = fs::remove_file(dir.join(format!("replay.mp4{suffix}")));
        let _ = fs::remove_file(dir.join(format!("source.mp4{suffix}")));
    }
    let _ = fs::remove_dir_all(dir.join("replay.preview"));
    let _ = fs::remove_dir_all(dir.join("replay.preview.tmp"));
    let _ = fs::remove_dir_all(dir.join("source.preview"));
    let _ = fs::remove_dir_all(dir.join("source.preview.tmp"));
}

fn delete_replay_artifacts(dir: &Path) {
    for name in ["replay.mp4", "source.mp4", "raw.mp4"] {
        let _ = fs::remove_file(dir.join(name));
    }
    delete_scrub_artifacts(dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    static PATH_COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn write_atomic_uses_unique_sibling_temp_files_under_concurrency() {
        let root = std::env::temp_dir().join(format!(
            "lapcraft-storage-atomic-{}-{}",
            std::process::id(),
            PATH_COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&root).unwrap();
        let target = root.join("settings.json");
        let payloads = (0..8u8)
            .map(|index| vec![b'a' + index; 16_384])
            .collect::<Vec<_>>();
        let handles = payloads
            .iter()
            .cloned()
            .map(|payload| {
                let target = target.clone();
                thread::spawn(move || write_atomic(&target, &payload).unwrap())
            })
            .collect::<Vec<_>>();
        for handle in handles {
            handle.join().unwrap();
        }
        let final_bytes = fs::read(&target).unwrap();
        assert_eq!(final_bytes.len(), 16_384);
        assert!(payloads.contains(&final_bytes));
        let entries = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], "settings.json");
        let _ = fs::remove_dir_all(&root);
    }
}
