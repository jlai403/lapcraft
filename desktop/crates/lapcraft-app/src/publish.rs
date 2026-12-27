use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    ClipUploadState, CommunityApi, CommunityError, FetchedLap, LapMetadata, PublishKey,
    PublishedLap, UploadFailure, upload_clip_file_with_state,
};
use lapcraft_formats::LapRecord;
use lapcraft_storage::{
    AppPaths, DriverProfileStore, LapStore, PublishedAction, PublishedDenial, Settings,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::account::{AccountIdentity, resolve_account_id};
use crate::community::session_account_denial;
use crate::secrets::CommunitySession;

const JOBS_FILE: &str = "publish-jobs.json";
const MAX_RETRIES: usize = 2;
const DEFAULT_RETRY_DELAY_MS: u64 = 50;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishOrigin {
    Manual,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishKind {
    Lap,
    Replay,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishStatus {
    #[default]
    Queued,
    Running,
    Succeeded,
    Failed,
    Canceled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishStage {
    PublishingLap,
    UploadingReplay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishJob {
    pub id: String,
    pub lap_id: String,
    pub origin: PublishOrigin,
    pub kind: PublishKind,
    #[serde(default)]
    pub status: PublishStatus,
    #[serde(default)]
    pub stage: Option<PublishStage>,
    #[serde(default)]
    pub progress: Option<u32>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub server_id: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_state: Option<ClipUploadState>,
    #[serde(default)]
    pub replay_uploaded: bool,
    #[serde(default)]
    pub upload_failed: bool,
    #[serde(default)]
    pub lap_published: bool,
    #[serde(default)]
    pub attempt: u32,
}

impl PublishJob {
    pub fn active(&self) -> bool {
        matches!(self.status, PublishStatus::Queued | PublishStatus::Running)
    }

    pub fn status_label(&self) -> String {
        match self.status {
            PublishStatus::Queued => match self.kind {
                PublishKind::Replay => "Waiting to upload replay".to_owned(),
                PublishKind::Lap => "Waiting to publish".to_owned(),
            },
            PublishStatus::Running => match self.stage {
                Some(PublishStage::PublishingLap) => "Publishing lap".to_owned(),
                Some(PublishStage::UploadingReplay) => match self.progress {
                    Some(progress) => format!("Uploading replay {progress}%"),
                    None => "Uploading replay".to_owned(),
                },
                None => "Working".to_owned(),
            },
            PublishStatus::Succeeded => self.message.clone().unwrap_or_else(|| match self.kind {
                PublishKind::Replay => "Replay uploaded.".to_owned(),
                PublishKind::Lap => "Published.".to_owned(),
            }),
            PublishStatus::Failed => self
                .message
                .clone()
                .unwrap_or_else(|| "Publish failed.".to_owned()),
            PublishStatus::Canceled => self
                .message
                .clone()
                .unwrap_or_else(|| "Publish cancelled.".to_owned()),
        }
    }
}

#[derive(Clone)]
pub struct PublishRuntime {
    inner: Arc<RuntimeInner>,
}

struct RuntimeInner {
    data_dir: PathBuf,
    config_dir: PathBuf,
    api: Arc<dyn CommunityApi>,
    session: Arc<CommunitySession>,
    retry_delay_ms: u64,
    state: Mutex<RuntimeState>,
    prompt_pending: AtomicBool,
}

struct RuntimeState {
    jobs: Vec<PublishJob>,
    worker_running: bool,
    cancel_flags: HashMap<String, Arc<AtomicBool>>,
    handled_terminals: HashSet<(String, u32)>,
    announced_lap_published: HashSet<String>,
    announced_replay_uploaded: HashSet<String>,
}

fn is_terminal(status: PublishStatus) -> bool {
    matches!(
        status,
        PublishStatus::Succeeded | PublishStatus::Failed | PublishStatus::Canceled
    )
}

impl RuntimeInner {
    fn lock(&self) -> MutexGuard<'_, RuntimeState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl PublishRuntime {
    pub fn new(
        paths: AppPaths,
        api: Arc<dyn CommunityApi>,
        session: Arc<CommunitySession>,
    ) -> Self {
        Self::with_retry_delay_ms(paths, api, session, DEFAULT_RETRY_DELAY_MS)
    }

    pub fn with_retry_delay_ms(
        paths: AppPaths,
        api: Arc<dyn CommunityApi>,
        session: Arc<CommunitySession>,
        retry_delay_ms: u64,
    ) -> Self {
        let jobs_path = paths.data_dir.join(JOBS_FILE);
        let jobs_existed = jobs_path.is_file();
        let store = LapStore::new(paths.data_dir.clone());
        let restored = read_jobs(&jobs_path)
            .into_iter()
            .map(|mut job| {
                if job.status == PublishStatus::Running {
                    job.status = PublishStatus::Queued;
                    job.stage = None;
                    job.progress = None;
                    job.message = None;
                }
                if job.kind == PublishKind::Replay && job.server_id.is_none() {
                    job.server_id = match job.account_id.as_deref() {
                        Some(account_id) => store.active_published_id(&job.lap_id, account_id),
                        None => store.stored_published_id(&job.lap_id),
                    };
                }
                job
            })
            .filter(|job| job.active() || job.upload_state.is_some())
            .collect::<Vec<_>>();
        let mut handled_terminals = HashSet::new();
        let mut announced_lap_published = HashSet::new();
        let mut announced_replay_uploaded = HashSet::new();
        for job in &restored {
            if is_terminal(job.status) {
                handled_terminals.insert((job.id.clone(), job.attempt));
                if job.lap_published {
                    announced_lap_published.insert(job.id.clone());
                }
                if job.replay_uploaded {
                    announced_replay_uploaded.insert(job.id.clone());
                }
            }
        }
        let runtime = Self {
            inner: Arc::new(RuntimeInner {
                data_dir: paths.data_dir,
                config_dir: paths.config_dir,
                api,
                session,
                retry_delay_ms,
                state: Mutex::new(RuntimeState {
                    jobs: restored,
                    worker_running: false,
                    cancel_flags: HashMap::new(),
                    handled_terminals,
                    announced_lap_published,
                    announced_replay_uploaded,
                }),
                prompt_pending: AtomicBool::new(false),
            }),
        };
        if jobs_existed {
            let state = runtime.inner.lock();
            let _ = persist_locked(&runtime.inner, &state.jobs);
        }
        start_worker_if_needed(&runtime.inner);
        runtime
    }

    pub fn jobs(&self) -> Vec<PublishJob> {
        self.inner.lock().jobs.clone()
    }

    pub fn job(&self, id: &str) -> Option<PublishJob> {
        self.inner
            .lock()
            .jobs
            .iter()
            .find(|job| job.id == id)
            .cloned()
    }

    pub fn jobs_file_path(&self) -> PathBuf {
        self.inner.data_dir.join(JOBS_FILE)
    }

    pub fn has_active(&self) -> bool {
        self.inner.lock().jobs.iter().any(PublishJob::active)
    }

    pub fn is_busy(&self) -> bool {
        let state = self.inner.lock();
        state.worker_running || state.jobs.iter().any(PublishJob::active)
    }

    pub fn has_pending(&self) -> bool {
        self.inner
            .lock()
            .jobs
            .iter()
            .any(|job| job.status == PublishStatus::Queued)
    }

    pub fn resume(&self) {
        start_worker_if_needed(&self.inner);
    }

    pub fn unhandled_terminal_jobs(&self) -> Vec<PublishJob> {
        let state = self.inner.lock();
        state
            .jobs
            .iter()
            .filter(|job| {
                is_terminal(job.status)
                    && !state
                        .handled_terminals
                        .contains(&(job.id.clone(), job.attempt))
            })
            .cloned()
            .collect()
    }

    pub fn mark_terminal_handled(&self, id: &str, attempt: u32) {
        self.inner
            .lock()
            .handled_terminals
            .insert((id.to_owned(), attempt));
    }

    pub fn claim_lap_published_announcement(&self, job_id: &str) -> bool {
        self.inner
            .lock()
            .announced_lap_published
            .insert(job_id.to_owned())
    }

    pub fn claim_replay_uploaded_announcement(&self, job_id: &str) -> bool {
        self.inner
            .lock()
            .announced_replay_uploaded
            .insert(job_id.to_owned())
    }

    pub fn auto_publish_prompt_pending(&self) -> bool {
        self.inner.prompt_pending.load(Ordering::SeqCst)
    }

    pub fn take_auto_publish_prompt(&self) -> bool {
        self.inner.prompt_pending.swap(false, Ordering::SeqCst)
    }

    pub fn enqueue(
        &self,
        lap_id: impl Into<String>,
        origin: PublishOrigin,
        kind: PublishKind,
    ) -> PublishJob {
        let lap_id = lap_id.into();
        let account_id = self.inner.session.account_id();
        let published_server_id = (kind == PublishKind::Replay)
            .then(|| {
                account_id.as_deref().and_then(|account| {
                    LapStore::new(self.inner.data_dir.clone()).active_published_id(&lap_id, account)
                })
            })
            .flatten();
        let created = {
            let mut state = self.inner.lock();
            if let Some(same) = state
                .jobs
                .iter()
                .find(|job| job.lap_id == lap_id && job.kind == kind && job.active())
            {
                return same.clone();
            }
            if kind == PublishKind::Replay
                && let Some(publishing) = state.jobs.iter().find(|job| {
                    job.lap_id == lap_id && job.kind == PublishKind::Lap && job.active()
                })
            {
                return publishing.clone();
            }
            let server_id = if kind == PublishKind::Lap {
                Some(
                    state
                        .jobs
                        .iter()
                        .filter(|job| {
                            job.lap_id == lap_id
                                && job.kind == PublishKind::Lap
                                && job.account_id == account_id
                                && job.server_id.is_some()
                                && matches!(
                                    job.status,
                                    PublishStatus::Failed | PublishStatus::Canceled
                                )
                        })
                        .max_by_key(|job| job.created_at)
                        .and_then(|job| job.server_id.clone())
                        .unwrap_or_else(|| format!("lap-{}", Uuid::new_v4())),
                )
            } else {
                published_server_id.clone()
            };
            let upload_state = if kind == PublishKind::Replay {
                let target_server_id = published_server_id.as_deref();
                state
                    .jobs
                    .iter()
                    .filter(|job| {
                        job.lap_id == lap_id
                            && !job.active()
                            && (job.upload_failed || job.status == PublishStatus::Canceled)
                            && job.upload_state.is_some()
                            && job.account_id == account_id
                            && job.server_id.is_some()
                            && job.server_id.as_deref() == target_server_id
                    })
                    .max_by_key(|job| job.created_at)
                    .and_then(|job| job.upload_state.clone())
            } else {
                None
            };
            let mut job = PublishJob {
                id: Uuid::new_v4().to_string(),
                lap_id: lap_id.clone(),
                origin,
                kind,
                status: PublishStatus::Queued,
                stage: None,
                progress: None,
                message: None,
                server_id,
                account_id,
                created_at: now_ms(),
                upload_state,
                replay_uploaded: false,
                upload_failed: false,
                lap_published: false,
                attempt: 0,
            };
            state.jobs.push(job.clone());
            if let Err(_error) = persist_locked(&self.inner, &state.jobs) {
                job.status = PublishStatus::Failed;
                job.message = Some("Could not save the publish job.".to_owned());
                if let Some(existing) = state.jobs.iter_mut().find(|entry| entry.id == job.id) {
                    *existing = job.clone();
                }
                let _ = persist_locked(&self.inner, &state.jobs);
            }
            job
        };
        if created.status == PublishStatus::Queued {
            start_worker_if_needed(&self.inner);
        }
        created
    }

    pub fn request_cancel(&self, id: &str) {
        let mut state = self.inner.lock();
        let Some(index) = state.jobs.iter().position(|job| job.id == id) else {
            return;
        };
        if !state.jobs[index].active() {
            return;
        }
        cancel_job_locked(&mut state, index);
        let _ = persist_locked(&self.inner, &state.jobs);
    }

    pub fn cancel_for_lap(&self, lap_id: &str) {
        let mut state = self.inner.lock();
        let indices = state
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, job)| job.lap_id == lap_id && job.active())
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        for index in indices {
            cancel_job_locked(&mut state, index);
        }
        let _ = persist_locked(&self.inner, &state.jobs);
    }

    pub fn cancel_auto(&self) {
        let mut state = self.inner.lock();
        let indices = state
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, job)| job.origin == PublishOrigin::Auto && job.active())
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        for index in indices {
            cancel_job_locked(&mut state, index);
        }
        let _ = persist_locked(&self.inner, &state.jobs);
    }

    pub fn forget_server_id(&self, lap_id: &str) {
        let mut state = self.inner.lock();
        let mut kept = Vec::with_capacity(state.jobs.len());
        let mut forgotten_ids = Vec::new();
        for mut job in state.jobs.drain(..) {
            if job.lap_id != lap_id {
                kept.push(job);
                continue;
            }
            forgotten_ids.push(job.id.clone());
            let keep = job.active()
                || (job.kind == PublishKind::Lap
                    && matches!(job.status, PublishStatus::Failed | PublishStatus::Canceled));
            if !keep {
                continue;
            }
            job.server_id = None;
            job.upload_state = None;
            job.replay_uploaded = false;
            job.upload_failed = false;
            job.lap_published = false;
            job.message = None;
            kept.push(job);
        }
        for id in forgotten_ids {
            state.announced_lap_published.remove(&id);
            state.announced_replay_uploaded.remove(&id);
        }
        state.jobs = kept;
        let _ = persist_locked(&self.inner, &state.jobs);
    }

    pub fn retry(&self, lap_id: &str, kind: Option<PublishKind>) -> Option<PublishJob> {
        let current_account = self.inner.session.account_id();
        let retried = {
            let mut state = self.inner.lock();
            let index = state
                .jobs
                .iter()
                .enumerate()
                .filter(|(_, job)| {
                    job.lap_id == lap_id
                        && kind.is_none_or(|kind| job.kind == kind)
                        && (matches!(job.status, PublishStatus::Failed | PublishStatus::Canceled)
                            || (job.status == PublishStatus::Succeeded && job.upload_failed))
                        && match job.account_id.as_deref() {
                            Some(stored) => current_account.as_deref() == Some(stored),
                            None => true,
                        }
                })
                .max_by_key(|(index, job)| (job.created_at, *index))
                .map(|(index, _)| index)?;
            let job = &mut state.jobs[index];
            job.status = PublishStatus::Queued;
            job.stage = None;
            job.progress = None;
            job.message = None;
            job.created_at = now_ms();
            job.replay_uploaded = false;
            job.upload_failed = false;
            job.attempt = job.attempt.saturating_add(1);
            if job.account_id.is_none() {
                job.account_id = current_account;
            }
            if job.kind == PublishKind::Lap && job.server_id.is_none() {
                job.server_id = Some(format!("lap-{}", Uuid::new_v4()));
            }
            let retried = job.clone();
            let _ = persist_locked(&self.inner, &state.jobs);
            retried
        };
        start_worker_if_needed(&self.inner);
        Some(retried)
    }

    pub fn auto_publish_lap_saved(
        &self,
        settings: &Settings,
        store: &LapStore,
        owner_psn: Option<&str>,
        lap_id: &str,
    ) -> Option<PublishJob> {
        if !settings.auto_publish || self.inner.session.token().is_none() {
            return None;
        }
        let account_id = self.inner.session.account_id()?;
        let record = store.load(lap_id)?;
        if !auto_publish_lap_eligible(store, lap_id, &record, &account_id, owner_psn) {
            return None;
        }
        Some(self.enqueue(lap_id, PublishOrigin::Auto, PublishKind::Lap))
    }

    pub fn auto_publish_replay_saved(
        &self,
        settings: &Settings,
        store: &LapStore,
        lap_id: &str,
    ) -> Option<PublishJob> {
        if !settings.auto_publish || self.inner.session.token().is_none() {
            return None;
        }
        let account_id = self.inner.session.account_id()?;
        let record = store.load(lap_id)?;
        if !auto_publish_replay_eligible(store, lap_id, &record, &account_id) {
            return None;
        }
        Some(self.enqueue(lap_id, PublishOrigin::Auto, PublishKind::Replay))
    }
}

pub fn auto_publish_lap_eligible(
    store: &LapStore,
    lap_id: &str,
    record: &LapRecord,
    account_id: &str,
    owner_psn: Option<&str>,
) -> bool {
    if account_id.trim().is_empty() {
        return false;
    }
    let Some(state) = store.published_state(lap_id, Some(account_id)) else {
        return false;
    };
    if !state.can(PublishedAction::Publish) {
        return false;
    }
    if record.track_id.trim().is_empty() || record.lap_time_ms <= 0 {
        return false;
    }
    let Some(owner) = owner_psn.map(str::trim).filter(|owner| !owner.is_empty()) else {
        return false;
    };
    let Some(driver) = record.driver_psn_id.as_deref().map(str::trim) else {
        return false;
    };
    if !driver.eq_ignore_ascii_case(owner) {
        return false;
    }
    telemetry_present(store, lap_id)
}

pub fn auto_publish_replay_eligible(
    store: &LapStore,
    lap_id: &str,
    _record: &LapRecord,
    account_id: &str,
) -> bool {
    if account_id.trim().is_empty() {
        return false;
    }
    let Some(state) = store.published_state(lap_id, Some(account_id)) else {
        return false;
    };
    state.can(PublishedAction::UploadReplay)
        && store.active_published_id(lap_id, account_id).is_some()
        && replay_file_present(store, lap_id)
}

fn telemetry_present(store: &LapStore, lap_id: &str) -> bool {
    store
        .lap_dir(lap_id)
        .ok()
        .and_then(|dir| fs::metadata(dir.join("lap.gt7lap")).ok())
        .is_some_and(|metadata| metadata.len() > 0)
}

fn replay_file_present(store: &LapStore, lap_id: &str) -> bool {
    store
        .lap_dir(lap_id)
        .ok()
        .is_some_and(|dir| dir.join("replay.mp4").is_file())
}

fn cancel_job_locked(state: &mut RuntimeState, index: usize) {
    let job = &mut state.jobs[index];
    job.status = PublishStatus::Canceled;
    job.stage = None;
    job.progress = None;
    job.message = Some("Publish cancelled.".to_owned());
    let id = job.id.clone();
    if let Some(flag) = state.cancel_flags.get(&id) {
        flag.store(true, Ordering::SeqCst);
    } else {
        let flag = Arc::new(AtomicBool::new(true));
        state.cancel_flags.insert(id, flag);
    }
}

fn start_worker_if_needed(inner: &Arc<RuntimeInner>) {
    let should_start = {
        let mut state = inner.lock();
        if state.worker_running
            || !state
                .jobs
                .iter()
                .any(|job| job.status == PublishStatus::Queued)
        {
            false
        } else {
            state.worker_running = true;
            true
        }
    };
    if should_start {
        let worker_inner = inner.clone();
        let _ = thread::Builder::new()
            .name("lapcraft-publish".to_owned())
            .spawn(move || worker_loop(worker_inner));
    }
}

fn worker_loop(inner: Arc<RuntimeInner>) {
    loop {
        let next = {
            let mut state = inner.lock();
            let Some(index) = next_queued_index(&state.jobs) else {
                state.worker_running = false;
                return;
            };
            let job = &mut state.jobs[index];
            job.status = PublishStatus::Running;
            job.stage = Some(match job.kind {
                PublishKind::Lap => PublishStage::PublishingLap,
                PublishKind::Replay => PublishStage::UploadingReplay,
            });
            job.progress = None;
            job.message = None;
            job.replay_uploaded = false;
            job.upload_failed = false;
            job.attempt = job.attempt.saturating_add(1);
            let job = job.clone();
            let _ = persist_locked(&inner, &state.jobs);
            let flag = Arc::new(AtomicBool::new(false));
            state.cancel_flags.insert(job.id.clone(), flag.clone());
            (job, flag)
        };
        let job_id = next.0.id.clone();
        execute_job(&inner, next.0, next.1);
        let mut state = inner.lock();
        if state.jobs.iter().any(|job| job.id == job_id) {
            state.cancel_flags.remove(&job_id);
        }
    }
}

fn next_queued_index(jobs: &[PublishJob]) -> Option<usize> {
    jobs.iter()
        .enumerate()
        .filter(|(_, job)| job.status == PublishStatus::Queued)
        .min_by_key(|(index, job)| (job.created_at, *index))
        .map(|(index, _)| index)
}

fn execute_job(inner: &Arc<RuntimeInner>, mut job: PublishJob, cancel: Arc<AtomicBool>) {
    if is_cancelled(inner, &job, &cancel) {
        return;
    }
    let account_id = match resolve_account_id(inner.api.as_ref(), inner.session.as_ref()) {
        AccountIdentity::Resolved(account_id) => account_id,
        AccountIdentity::SignedOut => {
            let message = if job.kind == PublishKind::Replay {
                "Sign in from Settings to upload a replay.".to_owned()
            } else {
                "Sign in from Settings to publish.".to_owned()
            };
            finish_job(inner, &job.id, PublishStatus::Failed, message, false, false);
            return;
        }
        AccountIdentity::Unavailable(message) => {
            finish_job(inner, &job.id, PublishStatus::Failed, message, false, false);
            return;
        }
    };
    if is_cancelled(inner, &job, &cancel) {
        return;
    }
    if let Some(job_account) = job.account_id.as_deref()
        && job_account != account_id
    {
        finish_job(
            inner,
            &job.id,
            PublishStatus::Failed,
            "Account changed. Publish again.".to_owned(),
            false,
            false,
        );
        return;
    }
    let mut changed_identity = false;
    if job.account_id.is_none() {
        job.account_id = Some(account_id.clone());
        changed_identity = true;
    }
    if job.kind == PublishKind::Lap && job.server_id.is_none() {
        job.server_id = Some(format!("lap-{}", Uuid::new_v4()));
        changed_identity = true;
    }
    if job.kind == PublishKind::Replay && job.server_id.is_none() {
        let store = LapStore::new(inner.data_dir.clone());
        if let Some(published_id) = store.active_published_id(&job.lap_id, &account_id) {
            job.server_id = Some(published_id);
            changed_identity = true;
        }
    }
    if changed_identity {
        let mut state = inner.lock();
        if let Some(current) = state.jobs.iter_mut().find(|entry| entry.id == job.id) {
            current.account_id = job.account_id.clone();
            current.server_id = job.server_id.clone();
        }
        let _ = persist_locked(inner, &state.jobs);
    }
    let mut attempt = 0usize;
    loop {
        if is_cancelled(inner, &job, &cancel) {
            return;
        }
        match flow_publish(inner, &job, &account_id, &cancel) {
            FlowResult::Done {
                published,
                replay_uploaded,
                upload_failed,
                message,
            } => {
                let succeeded = if job.kind == PublishKind::Lap {
                    published
                } else {
                    replay_uploaded
                };
                finish_job(
                    inner,
                    &job.id,
                    if succeeded {
                        PublishStatus::Succeeded
                    } else {
                        PublishStatus::Failed
                    },
                    message,
                    replay_uploaded,
                    upload_failed,
                );
                return;
            }
            FlowResult::Retry {
                published,
                replay_uploaded,
                upload_failed,
                message,
            } => {
                if attempt >= MAX_RETRIES {
                    let succeeded = if job.kind == PublishKind::Lap {
                        published
                    } else {
                        replay_uploaded
                    };
                    finish_job(
                        inner,
                        &job.id,
                        if succeeded {
                            PublishStatus::Succeeded
                        } else {
                            PublishStatus::Failed
                        },
                        message,
                        replay_uploaded,
                        upload_failed,
                    );
                    return;
                }
                attempt += 1;
                let delay = inner.retry_delay_ms.saturating_mul(attempt as u64);
                if delay > 0 {
                    thread::sleep(Duration::from_millis(delay));
                }
            }
            FlowResult::Cancelled => return,
        }
    }
}

enum FlowResult {
    Done {
        published: bool,
        replay_uploaded: bool,
        upload_failed: bool,
        message: String,
    },
    Retry {
        published: bool,
        replay_uploaded: bool,
        upload_failed: bool,
        message: String,
    },
    Cancelled,
}

impl FlowResult {
    fn done(published: bool, message: impl Into<String>) -> Self {
        Self::Done {
            published,
            replay_uploaded: false,
            upload_failed: false,
            message: message.into(),
        }
    }

    fn retry(published: bool, message: impl Into<String>) -> Self {
        Self::Retry {
            published,
            replay_uploaded: false,
            upload_failed: false,
            message: message.into(),
        }
    }
}

fn flow_publish(
    inner: &Arc<RuntimeInner>,
    job: &PublishJob,
    account_id: &str,
    cancel: &Arc<AtomicBool>,
) -> FlowResult {
    let store = LapStore::new(inner.data_dir.clone());
    let Some(mut record) = store.load(&job.lap_id) else {
        return FlowResult::done(false, "This lap is no longer on the device.");
    };
    let Some(state) = store.published_state(&job.lap_id, Some(account_id)) else {
        return FlowResult::done(false, "This lap is no longer on the device.");
    };
    match job.kind {
        PublishKind::Replay => {
            if let Some(denial) = state.denial(PublishedAction::UploadReplay) {
                return FlowResult::done(false, flow_denial_message(denial));
            }
        }
        PublishKind::Lap => {
            if !state.is_published_here()
                && let Some(denial) = state.denial(PublishedAction::Publish)
            {
                return FlowResult::done(false, flow_denial_message(denial));
            }
        }
    }
    let api = CancellableApi {
        inner: inner.api.as_ref(),
        cancel: cancel.clone(),
    };
    if job.kind == PublishKind::Lap && !state.is_published_here() {
        update_progress(inner, &job.id, PublishStage::PublishingLap, None);
        if is_cancelled(inner, job, cancel) {
            return FlowResult::Cancelled;
        }
        let country = record
            .driver_country
            .as_deref()
            .filter(|country| !country.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| {
                let psn = record.driver_psn_id.as_deref()?.trim();
                if psn.is_empty() {
                    return None;
                }
                DriverProfileStore::new(&inner.config_dir)
                    .load()
                    .profile(psn)
                    .and_then(|profile| profile.country_code.clone())
                    .map(|country| country.trim().to_ascii_uppercase())
                    .filter(|country| country.len() == 2)
            });
        if let Some(country) = country
            && record.driver_country.as_deref() != Some(country.as_str())
        {
            record.driver_country = Some(country);
            let _ = store.save(&job.lap_id, &record);
        }
        let telemetry = store
            .lap_dir(&job.lap_id)
            .ok()
            .and_then(|dir| fs::read(dir.join("lap.gt7lap")).ok());
        let Some(telemetry) = telemetry.filter(|bytes| !bytes.is_empty()) else {
            return FlowResult::done(false, "This lap has no telemetry to publish.");
        };
        let server_id = job
            .server_id
            .clone()
            .unwrap_or_else(|| format!("lap-{}", Uuid::new_v4()));
        let key = match PublishKey::from_id(server_id) {
            Ok(key) => key,
            Err(error) => return FlowResult::done(false, error.display_message()),
        };
        if store.is_published_id_retired(key.as_str()) {
            return FlowResult::done(
                false,
                flow_denial_message(PublishedDenial::PublishedIdRetired),
            );
        }
        if is_cancelled(inner, job, cancel) {
            return FlowResult::Cancelled;
        }
        let published = match api.publish_lap(&record, &key, &telemetry) {
            Ok(published) => published,
            Err(error) => return publish_error_result(inner, job, cancel, error),
        };
        if session_account_denial(&inner.session, account_id).is_some() {
            return FlowResult::done(false, "Account changed. Publish again.");
        }
        if let Err(error) = store.record_published(
            &job.lap_id,
            account_id,
            &published.id,
            published.published_at.as_deref(),
        ) {
            return FlowResult::done(
                false,
                format!("Published, but the local lap could not be updated: {error}"),
            );
        }
        mark_lap_published(inner, &job.id);
        if is_cancelled(inner, job, cancel) {
            return FlowResult::Cancelled;
        }
        return upload_replay_result(inner, job, &store, account_id, &api, cancel);
    }
    upload_replay_result(inner, job, &store, account_id, &api, cancel)
}

fn flow_denial_message(denial: PublishedDenial) -> &'static str {
    match denial {
        PublishedDenial::FetchedReadOnly => "This lap is not yours to publish.",
        PublishedDenial::NotPublished => "Publish the lap before uploading its replay.",
        PublishedDenial::PublishedByAnotherAccount
        | PublishedDenial::AlreadyPublished
        | PublishedDenial::SignedOut => "This lap is not published from this account.",
        PublishedDenial::PublishedIdRetired => "The published lap id is retired.",
        PublishedDenial::MissingLap => "This lap is no longer on the device.",
        PublishedDenial::InvalidPublishedId => "The lap id is not valid.",
    }
}

fn publish_error_result(
    inner: &Arc<RuntimeInner>,
    job: &PublishJob,
    cancel: &Arc<AtomicBool>,
    error: CommunityError,
) -> FlowResult {
    if is_cancelled(inner, job, cancel) {
        return FlowResult::Cancelled;
    }
    note_api_error(inner, &error);
    let message = error.display_message();
    if is_retryable(&error) {
        FlowResult::retry(false, message)
    } else {
        FlowResult::done(false, message)
    }
}

fn upload_replay_result(
    inner: &Arc<RuntimeInner>,
    job: &PublishJob,
    store: &LapStore,
    account_id: &str,
    api: &CancellableApi<'_>,
    cancel: &Arc<AtomicBool>,
) -> FlowResult {
    if session_account_denial(&inner.session, account_id).is_some() {
        return FlowResult::done(false, "Account changed. Publish again.");
    }
    let Some(state) = store.published_state(&job.lap_id, Some(account_id)) else {
        return FlowResult::done(false, "This lap is no longer on the device.");
    };
    if let Some(denial) = state.denial(PublishedAction::UploadReplay) {
        return FlowResult::done(false, flow_denial_message(denial));
    }
    let Some(published_id) = store.active_published_id(&job.lap_id, account_id) else {
        return FlowResult::done(false, "This lap is not published from this account.");
    };
    let replay_path = match store.lap_dir(&job.lap_id) {
        Ok(dir) => dir.join("replay.mp4"),
        Err(error) => {
            return FlowResult::Done {
                published: true,
                replay_uploaded: false,
                upload_failed: true,
                message: format!("Could not open this lap folder: {error}"),
            };
        }
    };
    if !replay_path.is_file() {
        return if job.kind == PublishKind::Replay {
            FlowResult::Done {
                published: true,
                replay_uploaded: false,
                upload_failed: true,
                message: "This lap has no replay to upload.".to_owned(),
            }
        } else {
            FlowResult::done(true, "Published.")
        };
    }
    update_progress(inner, &job.id, PublishStage::UploadingReplay, Some(0));
    if is_cancelled(inner, job, cancel) {
        return FlowResult::Cancelled;
    }
    let scope_server_id = job.server_id.as_deref().unwrap_or(&published_id);
    let resume_state = current_upload_state(inner, &job.id, scope_server_id, account_id);
    let uploaded = upload_clip_file_with_state(
        api,
        &published_id,
        &replay_path,
        resume_state,
        &mut |done, total| {
            let percent = done
                .saturating_mul(100)
                .checked_div(total)
                .unwrap_or(0)
                .min(100) as u32;
            update_progress(inner, &job.id, PublishStage::UploadingReplay, Some(percent));
        },
        &mut |state| {
            set_upload_state(
                inner,
                &job.id,
                scope_server_id,
                account_id,
                Some(state.clone()),
            );
        },
    );
    match uploaded {
        Ok(_) => FlowResult::Done {
            published: true,
            replay_uploaded: true,
            upload_failed: false,
            message: "Published with its replay.".to_owned(),
        },
        Err(failure) => {
            let UploadFailure { error, state } = failure;
            set_upload_state(
                inner,
                &job.id,
                scope_server_id,
                account_id,
                state.map(|state| *state),
            );
            if is_cancelled(inner, job, cancel) {
                return FlowResult::Cancelled;
            }
            note_api_error(inner, &error);
            let message = format!(
                "{} The lap is published without a replay.",
                error.display_message()
            );
            if is_retryable(&error) {
                FlowResult::Retry {
                    published: true,
                    replay_uploaded: false,
                    upload_failed: true,
                    message,
                }
            } else {
                FlowResult::Done {
                    published: true,
                    replay_uploaded: false,
                    upload_failed: true,
                    message,
                }
            }
        }
    }
}

fn is_retryable(error: &CommunityError) -> bool {
    matches!(
        error,
        CommunityError::Unavailable(_) | CommunityError::Failed(_)
    )
}

fn note_api_error(inner: &Arc<RuntimeInner>, error: &CommunityError) {
    if matches!(error, CommunityError::Unauthorized) {
        inner.session.clear();
    }
}

fn is_cancelled(inner: &Arc<RuntimeInner>, job: &PublishJob, cancel: &Arc<AtomicBool>) -> bool {
    if cancel.load(Ordering::SeqCst) {
        return true;
    }
    inner
        .lock()
        .jobs
        .iter()
        .find(|entry| entry.id == job.id)
        .is_none_or(|entry| entry.status != PublishStatus::Running)
}

fn update_progress(
    inner: &Arc<RuntimeInner>,
    id: &str,
    stage: PublishStage,
    progress: Option<u32>,
) {
    let mut state = inner.lock();
    if let Some(job) = state.jobs.iter_mut().find(|job| job.id == id)
        && job.status == PublishStatus::Running
    {
        job.stage = Some(stage);
        job.progress = progress;
    }
}

fn mark_lap_published(inner: &Arc<RuntimeInner>, id: &str) {
    let mut state = inner.lock();
    if let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) {
        job.lap_published = true;
    }
    let _ = persist_locked(inner, &state.jobs);
}

fn current_upload_state(
    inner: &Arc<RuntimeInner>,
    id: &str,
    server_id: &str,
    account_id: &str,
) -> Option<ClipUploadState> {
    inner
        .lock()
        .jobs
        .iter()
        .find(|job| {
            job.id == id
                && job.status == PublishStatus::Running
                && job.server_id.as_deref() == Some(server_id)
                && job.account_id.as_deref() == Some(account_id)
        })
        .and_then(|job| job.upload_state.clone())
}

fn set_upload_state(
    inner: &Arc<RuntimeInner>,
    id: &str,
    server_id: &str,
    account_id: &str,
    upload_state: Option<ClipUploadState>,
) {
    let mut state = inner.lock();
    let updated = if let Some(job) = state.jobs.iter_mut().find(|job| job.id == id)
        && job.status == PublishStatus::Running
        && job.server_id.as_deref() == Some(server_id)
        && job.account_id.as_deref() == Some(account_id)
    {
        job.upload_state = upload_state;
        true
    } else {
        false
    };
    if updated {
        let _ = persist_locked(inner, &state.jobs);
    }
}

fn finish_job(
    inner: &Arc<RuntimeInner>,
    id: &str,
    status: PublishStatus,
    message: String,
    replay_uploaded: bool,
    upload_failed: bool,
) {
    let prompt = {
        let mut state = inner.lock();
        let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) else {
            return;
        };
        if job.status != PublishStatus::Running {
            return;
        }
        job.status = status;
        job.message = Some(message);
        job.stage = None;
        job.progress = None;
        job.replay_uploaded = replay_uploaded;
        job.upload_failed = upload_failed;
        if status == PublishStatus::Succeeded && !upload_failed {
            job.upload_state = None;
        }
        let prompt = status == PublishStatus::Succeeded
            && job.kind == PublishKind::Lap
            && job.origin == PublishOrigin::Manual;
        let _ = persist_locked(inner, &state.jobs);
        prompt
    };
    if prompt {
        inner.prompt_pending.store(true, Ordering::SeqCst);
    }
}

fn persist_locked(inner: &RuntimeInner, jobs: &[PublishJob]) -> io::Result<()> {
    let persisted = jobs
        .iter()
        .filter(|job| job.active() || job.upload_state.is_some())
        .cloned()
        .collect::<Vec<_>>();
    let text = serde_json::to_string_pretty(&persisted).map_err(io::Error::other)?;
    write_atomic(&inner.data_dir.join(JOBS_FILE), text.as_bytes())
}

fn read_jobs(path: &Path) -> Vec<PublishJob> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<PublishJob>>(&text).unwrap_or_default()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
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

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

struct CancellableApi<'a> {
    inner: &'a dyn CommunityApi,
    cancel: Arc<AtomicBool>,
}

impl CancellableApi<'_> {
    fn check(&self) -> Result<(), CommunityError> {
        if self.cancel.load(Ordering::SeqCst) {
            Err(CommunityError::Failed("Publish cancelled.".to_owned()))
        } else {
            Ok(())
        }
    }
}

impl CommunityApi for CancellableApi<'_> {
    fn request_code(&self, email: &str) -> Result<(), CommunityError> {
        self.check()?;
        self.inner.request_code(email)
    }

    fn sign_in(&self, email: &str, code: &str) -> Result<String, CommunityError> {
        self.check()?;
        self.inner.sign_in(email, code)
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        self.inner.sign_out()
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        self.check()?;
        self.inner.me()
    }

    fn set_psn(&self, psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        self.check()?;
        self.inner.set_psn(psn)
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        self.check()?;
        self.inner.settings()
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        self.check()?;
        self.inner.put_settings(values)
    }

    fn browse(&self, query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        self.check()?;
        self.inner.browse(query)
    }

    fn own_laps(&self, cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        self.check()?;
        self.inner.own_laps(cursor)
    }

    fn own_laps_with_limit(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<BoardPage, CommunityError> {
        self.check()?;
        self.inner.own_laps_with_limit(cursor, limit)
    }

    fn create_draft(&self, record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        self.check()?;
        self.inner.create_draft(record, server_id)
    }

    fn upload_telemetry(
        &self,
        record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        self.check()?;
        self.inner.upload_telemetry(record, server_id, bytes)
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        self.check()?;
        self.inner.publish(server_id)
    }

    fn fetch_metadata(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        self.check()?;
        self.inner.fetch_metadata(server_id)
    }

    fn publish_status(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        self.check()?;
        self.inner.publish_status(server_id)
    }

    fn fetch_telemetry(&self, server_id: &str) -> Result<Vec<u8>, CommunityError> {
        self.check()?;
        self.inner.fetch_telemetry(server_id)
    }

    fn fetch(&self, server_id: &str) -> Result<FetchedLap, CommunityError> {
        self.check()?;
        self.inner.fetch(server_id)
    }

    fn begin_clip(&self, server_id: &str, bytes: u64) -> Result<ClipTicket, CommunityError> {
        self.check()?;
        self.inner.begin_clip(server_id, bytes)
    }

    fn put_clip_part(
        &self,
        server_id: &str,
        upload_id: &str,
        part_number: u32,
        offset: u64,
        bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        self.check()?;
        let part = self
            .inner
            .put_clip_part(server_id, upload_id, part_number, offset, bytes)?;
        self.check()?;
        Ok(part)
    }

    fn complete_clip(
        &self,
        server_id: &str,
        upload_id: &str,
        parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError> {
        self.check()?;
        self.inner.complete_clip(server_id, upload_id, parts, bytes)
    }

    fn download_clip(
        &self,
        server_id: &str,
        offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        self.check()?;
        self.inner
            .download_clip(server_id, offset, sink, on_progress)
    }

    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError> {
        self.check()?;
        self.inner.unpublish(server_id)
    }
}
