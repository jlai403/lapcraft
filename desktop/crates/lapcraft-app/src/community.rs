use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use lapcraft_community::{CommunityApi, CommunityError, download_clip_to_file, extract_lap_id};
use lapcraft_formats::{LapOrigin, LapRecord};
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
    let record = store
        .load(lap_id)
        .ok_or_else(|| CommunityError::Failed("This lap is not on the device.".to_owned()))?;
    if record.origin != LapOrigin::Fetched {
        return Err(CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        });
    }
    let target = store.fetched_replay_target(lap_id).map_err(lap_error)?;
    download_clip_to_file(api, lap_id, &target, resume, on_progress)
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
