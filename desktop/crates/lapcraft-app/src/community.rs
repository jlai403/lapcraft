use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use lapcraft_community::{
    BoardLap, CommunityApi, CommunityError, download_clip_to_file, extract_lap_id,
};
use lapcraft_formats::{LapOrigin, LapRecord};
use lapcraft_storage::{
    LapError, LapStore, PublishedAction, PublishedDenial, PublishedError, PublishedOwnLap,
};

use crate::secrets::CommunitySession;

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
        .fetch_lap(&id, &fetched.record, &fetched.telemetry)
        .map_err(published_error)?;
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
    let state = store
        .published_state(lap_id, account_id)
        .ok_or_else(|| CommunityError::Failed("This lap is not on the device.".to_owned()))?;
    if let Some(denial) = state.denial(PublishedAction::FetchReplay) {
        return Err(published_denial_error(denial));
    }
    let record = store
        .load(lap_id)
        .ok_or_else(|| CommunityError::Failed("This lap is not on the device.".to_owned()))?;
    let fetched = record.origin == LapOrigin::Fetched;
    let server_id = if fetched {
        store
            .stored_published_id(lap_id)
            .unwrap_or_else(|| lap_id.to_owned())
    } else {
        account_id
            .and_then(|account_id| store.active_published_id(lap_id, account_id))
            .ok_or_else(|| published_denial_error(PublishedDenial::NotPublished))?
    };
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

pub fn reconcile_published_refs(
    store: &LapStore,
    account_id: &str,
    own_laps: &[BoardLap],
) -> usize {
    let rows = own_laps
        .iter()
        .map(|row| PublishedOwnLap {
            id: row.id.clone(),
            published_at: row.published_at.clone(),
        })
        .collect::<Vec<_>>();
    store.reconcile_own_laps(account_id, &rows)
}

pub fn restore_own_lap(
    api: &dyn CommunityApi,
    store: &LapStore,
    session: &CommunitySession,
    server_id: &str,
    account_id: &str,
) -> Result<String, CommunityError> {
    if let Some(denial) = session_account_denial(session, account_id) {
        return Err(published_denial_error(denial));
    }
    if let Some(local_id) = store.find_own_local(server_id, account_id) {
        return Ok(local_id);
    }
    let fetched = api.fetch(server_id)?;
    if fetched.id != server_id {
        return Err(CommunityError::Failed(
            "The server returned a different lap.".to_owned(),
        ));
    }
    if let Some(denial) = session_account_denial(session, account_id) {
        return Err(published_denial_error(denial));
    }
    let written = store
        .restore_own_lap(server_id, &fetched.record, &fetched.telemetry, account_id)
        .map_err(published_error)?;
    if written {
        return Ok(server_id.to_owned());
    }
    store
        .find_own_local(server_id, account_id)
        .ok_or_else(|| CommunityError::Failed("This lap is already on this device.".to_owned()))
}

pub fn unpublish_lap(
    api: &dyn CommunityApi,
    store: &LapStore,
    session: &CommunitySession,
    lap_id: &str,
    account_id: &str,
) -> Result<UnpublishReport, CommunityError> {
    if let Some(denial) = session_account_denial(session, account_id) {
        return Err(published_denial_error(denial));
    }
    let state = store
        .published_state(lap_id, Some(account_id))
        .ok_or_else(|| published_denial_error(PublishedDenial::MissingLap))?;
    if let Some(denial) = state.denial(PublishedAction::Unpublish) {
        return Err(published_denial_error(denial));
    }
    let server_id = store
        .active_published_id(lap_id, account_id)
        .ok_or_else(|| published_denial_error(PublishedDenial::NotPublished))?;
    api.unpublish(&server_id)?;
    if let Some(denial) = session_account_denial(session, account_id) {
        return Err(published_denial_error(denial));
    }
    store
        .complete_unpublish(lap_id, account_id, &server_id)
        .map_err(published_error)?;
    Ok(UnpublishReport { id: server_id })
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

pub(crate) fn session_account_denial(
    session: &CommunitySession,
    account_id: &str,
) -> Option<PublishedDenial> {
    if account_id.trim().is_empty() || session.token().is_none() {
        return Some(PublishedDenial::SignedOut);
    }
    if session.account_id().as_deref() == Some(account_id) {
        None
    } else {
        Some(PublishedDenial::PublishedByAnotherAccount)
    }
}

fn published_error(error: PublishedError) -> CommunityError {
    match error {
        PublishedError::Denied(denial) => published_denial_error(denial),
        PublishedError::Lap(error) => lap_error(error),
    }
}

fn published_denial_error(denial: PublishedDenial) -> CommunityError {
    match denial {
        PublishedDenial::FetchedReadOnly
        | PublishedDenial::PublishedByAnotherAccount
        | PublishedDenial::SignedOut => CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        },
        PublishedDenial::NotPublished
        | PublishedDenial::AlreadyPublished
        | PublishedDenial::PublishedIdRetired => CommunityError::Refused {
            code: "conflict".to_owned(),
            reason: None,
        },
        PublishedDenial::MissingLap => {
            CommunityError::Failed("This lap is no longer on the device.".to_owned())
        }
        PublishedDenial::InvalidPublishedId => {
            CommunityError::Failed("The lap id is not valid.".to_owned())
        }
    }
}

fn lap_error(error: LapError) -> CommunityError {
    CommunityError::Failed(error.to_string())
}
