use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::PathBuf;

use lapcraft_formats::{
    LapOrigin, LapRecord, PublishedRef, validate_record, validate_telemetry_header,
};
use thiserror::Error;

use crate::store::{LapError, LapStore, valid_id, write_atomic};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishedStatus {
    NotPublished,
    PublishedHere,
    PublishedElsewhere,
    PublishedSignedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishedAction {
    Publish,
    Unpublish,
    UploadReplay,
    FetchReplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishedDenial {
    SignedOut,
    MissingLap,
    FetchedReadOnly,
    AlreadyPublished,
    PublishedByAnotherAccount,
    NotPublished,
    PublishedIdRetired,
    InvalidPublishedId,
}

impl fmt::Display for PublishedDenial {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::SignedOut => "signed out",
            Self::MissingLap => "missing lap",
            Self::FetchedReadOnly => "fetched lap is read-only",
            Self::AlreadyPublished => "already published",
            Self::PublishedByAnotherAccount => "published by another account",
            Self::NotPublished => "not published",
            Self::PublishedIdRetired => "published lap id is retired",
            Self::InvalidPublishedId => "invalid published lap id",
        })
    }
}

#[derive(Debug, Error)]
pub enum PublishedError {
    #[error("{0}")]
    Denied(PublishedDenial),
    #[error(transparent)]
    Lap(#[from] LapError),
}

impl PublishedError {
    pub fn denial(&self) -> Option<PublishedDenial> {
        match self {
            Self::Denied(denial) => Some(*denial),
            Self::Lap(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedOwnLap {
    pub id: String,
    pub published_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublishedState {
    status: PublishedStatus,
    has_ref: bool,
    fetched: bool,
    signed_in: bool,
}

impl Default for PublishedState {
    fn default() -> Self {
        Self {
            status: PublishedStatus::NotPublished,
            has_ref: false,
            fetched: false,
            signed_in: false,
        }
    }
}

impl PublishedState {
    pub(crate) fn from_record(record: &LapRecord, account_id: Option<&str>) -> Self {
        let signed_in = account_id.filter(|account| !account.trim().is_empty());
        let has_ref = record.published.is_some();
        let fetched = record.origin == LapOrigin::Fetched;
        let status = if fetched || !has_ref {
            PublishedStatus::NotPublished
        } else if signed_in.is_none() {
            PublishedStatus::PublishedSignedOut
        } else if record
            .published
            .as_ref()
            .is_some_and(|published| published.account_id.as_deref() == signed_in)
        {
            PublishedStatus::PublishedHere
        } else {
            PublishedStatus::PublishedElsewhere
        };
        Self {
            status,
            has_ref,
            fetched,
            signed_in: signed_in.is_some(),
        }
    }

    pub fn status(&self) -> PublishedStatus {
        self.status
    }

    pub fn has_published_ref(&self) -> bool {
        self.has_ref
    }

    pub fn is_published_here(&self) -> bool {
        self.status == PublishedStatus::PublishedHere
    }

    pub fn is_published_elsewhere(&self) -> bool {
        self.status == PublishedStatus::PublishedElsewhere
    }

    pub fn can(&self, action: PublishedAction) -> bool {
        self.denial(action).is_none()
    }

    pub fn denial(&self, action: PublishedAction) -> Option<PublishedDenial> {
        if self.fetched {
            return match action {
                PublishedAction::Publish
                | PublishedAction::Unpublish
                | PublishedAction::UploadReplay => Some(PublishedDenial::FetchedReadOnly),
                PublishedAction::FetchReplay => {
                    if !self.signed_in {
                        Some(PublishedDenial::SignedOut)
                    } else if self.has_ref {
                        None
                    } else {
                        Some(PublishedDenial::NotPublished)
                    }
                }
            };
        }
        if !self.signed_in {
            return Some(PublishedDenial::SignedOut);
        }
        match self.status {
            PublishedStatus::NotPublished => match action {
                PublishedAction::Publish => None,
                PublishedAction::Unpublish
                | PublishedAction::UploadReplay
                | PublishedAction::FetchReplay => Some(PublishedDenial::NotPublished),
            },
            PublishedStatus::PublishedHere => match action {
                PublishedAction::Publish => Some(PublishedDenial::AlreadyPublished),
                PublishedAction::Unpublish
                | PublishedAction::UploadReplay
                | PublishedAction::FetchReplay => None,
            },
            PublishedStatus::PublishedElsewhere => Some(PublishedDenial::PublishedByAnotherAccount),
            PublishedStatus::PublishedSignedOut => Some(PublishedDenial::SignedOut),
        }
    }
}

impl LapStore {
    pub fn is_published_id_retired(&self, server_id: &str) -> bool {
        self.read_retired_published_ids().contains(server_id)
    }

    pub fn retired_published_ids(&self) -> Vec<String> {
        self.read_retired_published_ids().into_iter().collect()
    }

    fn retire_published_id(&self, server_id: &str) -> Result<(), LapError> {
        if !valid_id(server_id) {
            return Err(LapError::InvalidId);
        }
        let mut retired = self.read_retired_published_ids();
        if retired.insert(server_id.to_owned()) {
            self.write_retired_published_ids(&retired)?;
        }
        Ok(())
    }

    fn retired_published_path(&self) -> PathBuf {
        self.root_dir().join("retired-published.json")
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

    pub(crate) fn reject_retired_published_ref(&self, record: &LapRecord) -> Result<(), LapError> {
        if record
            .published
            .as_ref()
            .is_some_and(|published| self.is_published_id_retired(&published.id))
        {
            return Err(LapError::PublishedIdRetired);
        }
        Ok(())
    }

    pub fn published_state(
        &self,
        lap_id: &str,
        account_id: Option<&str>,
    ) -> Option<PublishedState> {
        let record = self.load(lap_id)?;
        Some(PublishedState::from_record(&record, account_id))
    }

    pub fn active_published_id(&self, lap_id: &str, account_id: &str) -> Option<String> {
        let record = self.load(lap_id)?;
        let state = PublishedState::from_record(&record, Some(account_id));
        state
            .is_published_here()
            .then(|| record.published.map(|published| published.id))
            .flatten()
    }

    pub fn stored_published_id(&self, lap_id: &str) -> Option<String> {
        self.load(lap_id)?.published.map(|published| published.id)
    }

    pub fn find_own_local(&self, server_id: &str, account_id: &str) -> Option<String> {
        if account_id.trim().is_empty() || !valid_id(server_id) {
            return None;
        }
        self.unsorted_lap_ids().into_iter().find(|lap_id| {
            self.load(lap_id).is_some_and(|record| {
                record.origin == LapOrigin::Captured
                    && record.published.as_ref().is_some_and(|published| {
                        published.id == server_id
                            && published.account_id.as_deref() == Some(account_id)
                    })
            })
        })
    }

    pub fn own_local_by_server_id(&self, account_id: &str) -> BTreeMap<String, String> {
        if account_id.trim().is_empty() {
            return BTreeMap::new();
        }
        let mut found = BTreeMap::new();
        for lap_id in self.unsorted_lap_ids() {
            let Some(record) = self.load(&lap_id) else {
                continue;
            };
            if record.origin != LapOrigin::Captured {
                continue;
            }
            let Some(published) = record.published.as_ref() else {
                continue;
            };
            if published.account_id.as_deref() != Some(account_id) || !valid_id(&published.id) {
                continue;
            }
            found.entry(published.id.clone()).or_insert(lap_id);
        }
        found
    }

    pub fn fetch_lap(
        &self,
        id: &str,
        record: &LapRecord,
        telemetry: &[u8],
    ) -> Result<bool, PublishedError> {
        let dir = self.lap_dir(id)?;
        if self.is_published_id_retired(id) {
            return Err(PublishedError::Denied(PublishedDenial::PublishedIdRetired));
        }
        if self.has_lap(id) {
            return Ok(false);
        }
        let mut stored = record.clone();
        stored.schema_version = 4;
        stored.origin = LapOrigin::Fetched;
        if let Some(published) = &stored.published {
            if !valid_id(&published.id) {
                return Err(PublishedError::Denied(PublishedDenial::InvalidPublishedId));
            }
            if self.is_published_id_retired(&published.id) {
                return Err(PublishedError::Denied(PublishedDenial::PublishedIdRetired));
            }
        }
        validate_record(&stored).map_err(LapError::InvalidRecord)?;
        validate_telemetry_header(telemetry)
            .map_err(|error| LapError::InvalidTelemetry(error.to_string()))?;
        self.write_lap_files(&dir, &stored, telemetry)?;
        Ok(true)
    }

    pub fn restore_own_lap(
        &self,
        server_id: &str,
        fetched: &LapRecord,
        telemetry: &[u8],
        account_id: &str,
    ) -> Result<bool, PublishedError> {
        if account_id.trim().is_empty() {
            return Err(PublishedError::Denied(PublishedDenial::SignedOut));
        }
        if !valid_id(server_id) {
            return Err(PublishedError::Denied(PublishedDenial::InvalidPublishedId));
        }
        if self.is_published_id_retired(server_id) {
            return Err(PublishedError::Denied(PublishedDenial::PublishedIdRetired));
        }
        let dir = self.lap_dir(server_id)?;
        if self.has_lap(server_id) {
            return Ok(false);
        }
        let published_at = fetched
            .published
            .as_ref()
            .and_then(|published| published.published_at.clone());
        let stored = LapRecord {
            schema_version: 4,
            origin: LapOrigin::Captured,
            published: Some(PublishedRef {
                id: server_id.to_owned(),
                published_at,
                account_id: Some(account_id.to_owned()),
            }),
            ..fetched.clone()
        };
        validate_record(&stored).map_err(LapError::InvalidRecord)?;
        validate_telemetry_header(telemetry)
            .map_err(|error| LapError::InvalidTelemetry(error.to_string()))?;
        self.write_lap_files(&dir, &stored, telemetry)?;
        Ok(true)
    }

    pub fn record_published(
        &self,
        lap_id: &str,
        account_id: &str,
        server_id: &str,
        published_at: Option<&str>,
    ) -> Result<LapRecord, PublishedError> {
        if account_id.trim().is_empty() {
            return Err(PublishedError::Denied(PublishedDenial::SignedOut));
        }
        self.lap_dir(lap_id)?;
        if !valid_id(server_id) {
            return Err(PublishedError::Denied(PublishedDenial::InvalidPublishedId));
        }
        let Some(mut record) = self.load(lap_id) else {
            return Err(PublishedError::Denied(PublishedDenial::MissingLap));
        };
        if record.origin == LapOrigin::Fetched {
            return Err(PublishedError::Denied(PublishedDenial::FetchedReadOnly));
        }
        if self.is_published_id_retired(server_id) {
            return Err(PublishedError::Denied(PublishedDenial::PublishedIdRetired));
        }
        let target = PublishedRef {
            id: server_id.to_owned(),
            published_at: published_at.map(str::to_owned),
            account_id: Some(account_id.to_owned()),
        };
        match &record.published {
            Some(existing) if existing.account_id.as_deref() == Some(account_id) => {
                if existing.id != server_id {
                    return Err(PublishedError::Denied(PublishedDenial::AlreadyPublished));
                }
                if *existing != target || record.schema_version != 4 {
                    record.published = Some(target);
                    self.save(lap_id, &record)?;
                }
            }
            Some(_) => {
                return Err(PublishedError::Denied(
                    PublishedDenial::PublishedByAnotherAccount,
                ));
            }
            None => {
                record.published = Some(target);
                self.save(lap_id, &record)?;
            }
        }
        Ok(LapRecord {
            schema_version: 4,
            ..record
        })
    }

    pub fn complete_unpublish(
        &self,
        lap_id: &str,
        account_id: &str,
        server_id: &str,
    ) -> Result<LapRecord, PublishedError> {
        if account_id.trim().is_empty() {
            return Err(PublishedError::Denied(PublishedDenial::SignedOut));
        }
        self.lap_dir(lap_id)?;
        if !valid_id(server_id) {
            return Err(PublishedError::Denied(PublishedDenial::InvalidPublishedId));
        }
        let Some(mut record) = self.load(lap_id) else {
            return Err(PublishedError::Denied(PublishedDenial::MissingLap));
        };
        if record.origin == LapOrigin::Fetched {
            return Err(PublishedError::Denied(PublishedDenial::FetchedReadOnly));
        }
        let Some(existing) = record.published.as_ref() else {
            return Err(PublishedError::Denied(PublishedDenial::NotPublished));
        };
        if existing.account_id.as_deref() != Some(account_id) {
            return Err(PublishedError::Denied(
                PublishedDenial::PublishedByAnotherAccount,
            ));
        }
        if existing.id != server_id {
            return Err(PublishedError::Denied(PublishedDenial::NotPublished));
        }
        record.published = None;
        self.retire_published_id(server_id)?;
        self.save(lap_id, &record)?;
        Ok(LapRecord {
            schema_version: 4,
            ..record
        })
    }

    pub fn reconcile_own_laps(&self, account_id: &str, own_laps: &[PublishedOwnLap]) -> usize {
        if account_id.trim().is_empty() {
            return 0;
        }
        let mut updated_count = 0;
        for lap_id in self.list_ids() {
            let Some(mut record) = self.load(&lap_id) else {
                continue;
            };
            if record.origin == LapOrigin::Fetched {
                continue;
            }
            let Some(reference) = record.published.clone() else {
                continue;
            };
            if reference
                .account_id
                .as_deref()
                .is_some_and(|owner| owner != account_id)
            {
                continue;
            }
            let Some(row) = own_laps.iter().find(|row| row.id == reference.id) else {
                continue;
            };
            if self.is_published_id_retired(&reference.id) {
                continue;
            }
            let updated = PublishedRef {
                id: reference.id.clone(),
                published_at: row.published_at.clone(),
                account_id: Some(account_id.to_owned()),
            };
            if updated == reference {
                continue;
            }
            record.published = Some(updated);
            if self.save(&lap_id, &record).is_ok() {
                updated_count += 1;
            }
        }
        updated_count
    }
}
