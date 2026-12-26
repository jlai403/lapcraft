use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use lapcraft_community::{
    BoardLap, CommunityApi, CommunityError, download_clip_to_file, extract_lap_id,
};
use lapcraft_formats::{LapOrigin, LapRecord, PublishedRef};
use lapcraft_storage::{LapError, LapStore};

#[derive(Clone, Debug, PartialEq)]
pub struct FetchReport {
    pub id: String,
    pub already_present: bool,
    pub record: Option<LapRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnpublishReport {
    pub id: String,
}

impl fmt::Display for UnpublishReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.id)
    }
}

pub fn fetch_lap_to_library(
    api: &dyn CommunityApi,
    store: &LapStore,
    input: &str,
) -> Result<FetchReport, CommunityError> {
    fetch_lap_to_library_cancelable(api, store, input, &AtomicBool::new(false))
}

pub fn fetch_lap_to_library_cancelable(
    api: &dyn CommunityApi,
    store: &LapStore,
    input: &str,
    cancel: &AtomicBool,
) -> Result<FetchReport, CommunityError> {
    let cancelled = || CommunityError::Failed("Fetch cancelled.".to_owned());
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled());
    }
    let id = extract_lap_id(input).ok_or_else(|| CommunityError::Refused {
        code: "invalid_request".to_owned(),
        reason: None,
    })?;
    if store.has_lap(&id) {
        return Ok(FetchReport {
            id,
            already_present: true,
            record: None,
        });
    }
    let fetched = api.fetch(&id)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(cancelled());
    }
    if fetched.id != id {
        return Err(CommunityError::Failed(
            "The server returned a different lap.".to_owned(),
        ));
    }
    let written = store
        .write_fetched(&id, &fetched.record, &fetched.telemetry)
        .map_err(lap_error)?;
    if !written {
        return Ok(FetchReport {
            id,
            already_present: true,
            record: None,
        });
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = store.delete(&id);
        return Err(cancelled());
    }
    Ok(FetchReport {
        id,
        already_present: false,
        record: Some(fetched.record),
    })
}

pub fn download_fetched_replay(
    api: &dyn CommunityApi,
    store: &LapStore,
    lap_id: &str,
    resume: bool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, CommunityError> {
    fetch_clip(api, store, lap_id, None, resume, on_progress)
}

pub fn fetch_clip(
    api: &dyn CommunityApi,
    store: &LapStore,
    lap_id: &str,
    account_id: Option<&str>,
    resume: bool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, CommunityError> {
    let record = store
        .load(lap_id)
        .ok_or_else(|| CommunityError::Failed("This lap is not on the device.".to_owned()))?;
    let fetched = record.origin == LapOrigin::Fetched;
    let own_published = record.origin == LapOrigin::Captured
        && record
            .published
            .as_ref()
            .is_some_and(|published| published.is_active_for(account_id));
    if !fetched && !own_published {
        return Err(CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        });
    }
    let server_id = record
        .published
        .as_ref()
        .map(|published| published.id.clone())
        .unwrap_or_else(|| lap_id.to_owned());
    let target = if fetched {
        store.fetched_replay_target(lap_id).map_err(lap_error)?
    } else {
        store
            .lap_dir(lap_id)
            .map(|dir| dir.join("replay.mp4"))
            .map_err(lap_error)?
    };
    download_clip_to_file(api, &server_id, &target, resume, on_progress)
}

pub fn download_replay_staging_path(
    store: &LapStore,
    lap_id: &str,
) -> Result<PathBuf, CommunityError> {
    let mut path = store
        .lap_dir(lap_id)
        .map_err(lap_error)?
        .join("replay.mp4")
        .into_os_string();
    path.push(".tmp");
    Ok(PathBuf::from(path))
}

pub struct ReconcilePublishedRefs<'a> {
    store: &'a LapStore,
}

impl<'a> ReconcilePublishedRefs<'a> {
    pub fn new(store: &'a LapStore) -> Self {
        Self { store }
    }

    pub fn reconcile(&self, account_id: &str, own_laps: &[BoardLap]) -> usize {
        reconcile_published_refs(self.store, account_id, own_laps)
    }
}

pub fn reconcile_published_refs(
    store: &LapStore,
    account_id: &str,
    own_laps: &[BoardLap],
) -> usize {
    let mut updated_count = 0;
    for summary in store.summaries(Some(account_id)) {
        if summary.origin == LapOrigin::Fetched {
            continue;
        }
        let Some(reference) = summary.published.as_ref() else {
            continue;
        };
        let Some(row) = own_laps.iter().find(|row| row.id == reference.id) else {
            continue;
        };
        match reference.account_id.as_deref() {
            Some(owner) if owner != account_id => continue,
            Some(_) => {}
            None => {}
        }
        let updated = PublishedRef {
            id: reference.id.clone(),
            published_at: row.published_at.clone(),
            account_id: Some(account_id.to_owned()),
        };
        if updated != *reference && store.mark_published(&summary.lap_id, Some(updated)).is_ok() {
            updated_count += 1;
        }
    }
    updated_count
}

pub struct RestoreOwnLap<'a> {
    store: &'a LapStore,
    api: &'a dyn CommunityApi,
}

impl<'a> RestoreOwnLap<'a> {
    pub fn new(store: &'a LapStore, api: &'a dyn CommunityApi) -> Self {
        Self { store, api }
    }

    pub fn restore(&self, server_id: &str, account_id: &str) -> Result<String, CommunityError> {
        restore_own_lap(self.api, self.store, server_id, account_id)
    }
}

pub fn restore_own_lap(
    api: &dyn CommunityApi,
    store: &LapStore,
    server_id: &str,
    account_id: &str,
) -> Result<String, CommunityError> {
    if let Some(local_id) = find_own_local(store, server_id, account_id) {
        return Ok(local_id);
    }
    let fetched = api.fetch(server_id)?;
    if fetched.id != server_id {
        return Err(CommunityError::Failed(
            "The server returned a different lap.".to_owned(),
        ));
    }
    let published_at = fetched
        .record
        .published
        .as_ref()
        .and_then(|published| published.published_at.clone());
    let record = LapRecord {
        schema_version: 4,
        origin: LapOrigin::Captured,
        published: Some(PublishedRef {
            id: fetched.id.clone(),
            published_at,
            account_id: Some(account_id.to_owned()),
        }),
        ..fetched.record
    };
    let written = store
        .write_restored(server_id, &record, &fetched.telemetry)
        .map_err(lap_error)?;
    if written {
        return Ok(server_id.to_owned());
    }
    find_own_local(store, server_id, account_id)
        .ok_or_else(|| CommunityError::Failed("This lap is already on this device.".to_owned()))
}

fn find_own_local(store: &LapStore, server_id: &str, account_id: &str) -> Option<String> {
    store
        .summaries(Some(account_id))
        .into_iter()
        .find(|summary| {
            summary.origin == LapOrigin::Captured
                && summary.published.as_ref().is_some_and(|published| {
                    published.account_id.as_deref() == Some(account_id) && published.id == server_id
                })
        })
        .map(|summary| summary.lap_id)
}

pub fn unpublish_lap(
    api: &dyn CommunityApi,
    store: &LapStore,
    lap_id: &str,
) -> Result<UnpublishReport, CommunityError> {
    let record = store
        .load(lap_id)
        .ok_or_else(|| CommunityError::Failed("This lap is no longer on the device.".to_owned()))?;
    if record.origin == LapOrigin::Fetched {
        return Err(CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        });
    }
    let published = record.published.ok_or_else(|| CommunityError::Refused {
        code: "conflict".to_owned(),
        reason: None,
    })?;
    api.unpublish(&published.id)?;
    store.mark_published(lap_id, None).map_err(lap_error)?;
    Ok(UnpublishReport { id: published.id })
}

pub fn local_remove_lap(store: &LapStore, lap_id: &str) -> bool {
    store.delete(lap_id)
}

pub fn fetched_replay_staging_path(
    store: &LapStore,
    lap_id: &str,
) -> Result<PathBuf, CommunityError> {
    store.fetched_replay_staging_path(lap_id).map_err(lap_error)
}

fn lap_error(error: LapError) -> CommunityError {
    CommunityError::Failed(error.to_string())
}
