use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb, rgba};
use lapcraft_app::{
    FetchReport, SettingsSync, SyncReport, apply_syncable_fields, download_replay_staging_path,
    fetch_clip, fetch_lap_to_library_cancelable, local_remove_lap, reconcile_published_refs,
    restore_own_lap, unpublish_lap,
};
use lapcraft_community::{
    AccountProfile, BoardLap, BoardPage, BoardSort, BrowseQuery, ClipDownload, ClipPart, ClipSink,
    ClipTicket, ClipUploadState, CommunityApi, CommunityError, FetchedLap, LapMetadata, PublishKey,
    PublishedLap, parse_community_link, upload_clip_file,
};
use lapcraft_formats::{EventKind, LapOrigin, LapRecord, PublishedRef, validate_record};
use lapcraft_storage::{LapStore, LapSummary, LibraryGrouping};

use super::{
    AppState, NoticeKind, Overlay, PaletteCommand, Section, action_button, format_bytes,
    format_date, format_lap_time, overlay_shell, panel, pill, segment_button, settings_panel,
    settings_row,
};
use crate::theme;

const COMMUNITY_LINK_BASE: &str = "https://lapcraft.jlai.ca/l/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommunityTab {
    Browse,
    Yours,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublishStep {
    Metadata,
    Telemetry,
}

pub(crate) struct PublishFlow {
    pub lap_id: String,
    pub step: PublishStep,
    pub key: PublishKey,
    pub account_id: String,
    pub busy: bool,
    pub auto: bool,
    pub error: Option<String>,
}

pub(crate) struct UploadJob {
    pub lap_id: String,
    pub running: bool,
    pub done: u64,
    pub total: u64,
    pub state: Option<ClipUploadState>,
    pub error: Option<String>,
    pub cancelled: bool,
    pub uploaded: bool,
    pub cancel_flag: Arc<AtomicBool>,
}

pub(crate) struct DownloadJob {
    pub lap_id: String,
    pub running: bool,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
    pub cancelled: bool,
    pub cancel_flag: Arc<AtomicBool>,
}

pub(crate) enum UploadMessage {
    Progress(u64, u64),
    Finished(Result<u64, lapcraft_community::UploadFailure>),
}

pub(crate) enum DownloadMessage {
    Progress(u64, u64),
    Finished(Result<u64, CommunityError>),
}

pub(crate) struct AccountSyncOutcome {
    profile: AccountProfile,
    psn_update_failed: bool,
}

type BrowseTask = (
    bool,
    u64,
    Receiver<(u64, u64, Result<BoardPage, CommunityError>)>,
);
type PublishTask = Receiver<(u64, String, Result<PublishedLap, CommunityError>)>;
type UnpublishTask = Receiver<(u64, String, Result<String, CommunityError>)>;
type YoursTask = (u64, String, Receiver<Result<Vec<BoardLap>, CommunityError>>);
type RestoreTask = Receiver<(u64, String, Result<String, CommunityError>)>;

pub(crate) struct CommunityUi {
    pub generation: u64,
    pub tab: CommunityTab,
    pub email_sent: bool,
    pub auth_busy: bool,
    pub auth_task: Option<Receiver<(u64, Result<String, CommunityError>)>>,
    pub auth_request_task: Option<Receiver<(u64, Result<(), CommunityError>)>>,
    pub account_task: Option<Receiver<(u64, Result<AccountSyncOutcome, CommunityError>)>>,
    pub account_profile: Option<AccountProfile>,
    pub status: Option<String>,
    pub error: Option<String>,
    pub browse_laps: Vec<BoardLap>,
    pub browse_next: Option<String>,
    pub browse_loading: bool,
    pub browse_loading_more: bool,
    pub browse_error: Option<String>,
    pub browse_task: Option<BrowseTask>,
    pub browse_request: u64,
    pub browse_selected: usize,
    pub browse_kind: Option<EventKind>,
    pub browse_sort: BoardSort,
    pub yours_selected: usize,
    pub yours_rows: Vec<BoardLap>,
    pub yours_loading: bool,
    pub yours_error: Option<String>,
    pub yours_task: Option<YoursTask>,
    pub identity_error: Option<String>,
    pub restore_running: Option<String>,
    pub restore_task: Option<RestoreTask>,
    pub restore_error: Option<String>,
    pub fetch: Option<BoardLap>,
    pub fetch_running: bool,
    pub fetch_error: Option<String>,
    pub fetch_task: Option<Receiver<(u64, Result<FetchReport, CommunityError>)>>,
    pub fetch_cancel: Option<Arc<AtomicBool>>,
    pub publish: Option<PublishFlow>,
    pub publish_task: Option<PublishTask>,
    pub pending_publish_keys: HashMap<String, PublishKey>,
    pub upload: Option<UploadJob>,
    pub upload_task: Option<Receiver<UploadMessage>>,
    pub download: Option<DownloadJob>,
    pub download_task: Option<Receiver<DownloadMessage>>,
    pub unpublish_lap: Option<String>,
    pub unpublish_running: bool,
    pub unpublish_error: Option<String>,
    pub unpublish_task: Option<UnpublishTask>,
    pub unpublish_cancel: Option<Arc<AtomicBool>>,
    pub remove_fetched: Option<String>,
    pub without_clip: HashSet<String>,
    pub sync_task: Option<Receiver<(u64, SettingsSync, lapcraft_storage::Settings, SyncReport)>>,
    pub sync_running: bool,
    pub sync_snapshot: Option<lapcraft_storage::Settings>,
}

impl Default for CommunityUi {
    fn default() -> Self {
        Self {
            generation: 0,
            tab: CommunityTab::Browse,
            email_sent: false,
            auth_busy: false,
            auth_task: None,
            auth_request_task: None,
            account_task: None,
            account_profile: None,
            status: None,
            error: None,
            browse_laps: Vec::new(),
            browse_next: None,
            browse_loading: false,
            browse_loading_more: false,
            browse_error: None,
            browse_task: None,
            browse_request: 0,
            browse_selected: 0,
            browse_kind: None,
            browse_sort: BoardSort::Fastest,
            yours_selected: 0,
            yours_rows: Vec::new(),
            yours_loading: false,
            yours_error: None,
            yours_task: None,
            identity_error: None,
            restore_running: None,
            restore_task: None,
            restore_error: None,
            fetch: None,
            fetch_running: false,
            fetch_error: None,
            fetch_task: None,
            fetch_cancel: None,
            publish: None,
            publish_task: None,
            pending_publish_keys: HashMap::new(),
            upload: None,
            upload_task: None,
            download: None,
            download_task: None,
            unpublish_lap: None,
            unpublish_running: false,
            unpublish_error: None,
            unpublish_task: None,
            unpublish_cancel: None,
            remove_fetched: None,
            without_clip: HashSet::new(),
            sync_task: None,
            sync_running: false,
            sync_snapshot: None,
        }
    }
}

struct CancelableApi<'a> {
    inner: &'a dyn CommunityApi,
    cancel: Arc<AtomicBool>,
}

struct CancelableSink<'a> {
    inner: &'a mut dyn ClipSink,
    cancel: Arc<AtomicBool>,
}

impl ClipSink for CancelableSink<'_> {
    fn reset(&mut self) -> Result<(), String> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err("Download cancelled.".to_owned());
        }
        self.inner.reset()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err("Download cancelled.".to_owned());
        }
        self.inner.write(bytes)
    }
}

impl CommunityApi for CancelableApi<'_> {
    fn request_code(&self, email: &str) -> Result<(), CommunityError> {
        self.inner.request_code(email)
    }

    fn sign_in(&self, email: &str, code: &str) -> Result<String, CommunityError> {
        self.inner.sign_in(email, code)
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        self.inner.sign_out()
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        self.inner.me()
    }

    fn set_psn(&self, psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        self.inner.set_psn(psn)
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        self.inner.settings()
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        self.inner.put_settings(values)
    }

    fn browse(&self, query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        self.inner.browse(query)
    }

    fn own_laps(&self, cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        self.inner.own_laps(cursor)
    }

    fn own_laps_with_limit(
        &self,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<BoardPage, CommunityError> {
        self.inner.own_laps_with_limit(cursor, limit)
    }

    fn create_draft(&self, record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        self.inner.create_draft(record, server_id)
    }

    fn upload_telemetry(
        &self,
        record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        self.inner.upload_telemetry(record, server_id, bytes)
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        self.inner.publish(server_id)
    }

    fn fetch_metadata(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        self.inner.fetch_metadata(server_id)
    }

    fn fetch_telemetry(&self, server_id: &str) -> Result<Vec<u8>, CommunityError> {
        self.inner.fetch_telemetry(server_id)
    }

    fn fetch(&self, server_id: &str) -> Result<FetchedLap, CommunityError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(CommunityError::Failed("Fetch cancelled.".to_owned()));
        }
        let fetched = self.inner.fetch(server_id)?;
        if self.cancel.load(Ordering::SeqCst) {
            return Err(CommunityError::Failed("Fetch cancelled.".to_owned()));
        }
        Ok(fetched)
    }

    fn begin_clip(&self, server_id: &str, bytes: u64) -> Result<ClipTicket, CommunityError> {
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
        if self.cancel.load(Ordering::SeqCst) {
            return Err(CommunityError::Failed("Upload cancelled.".to_owned()));
        }
        self.inner
            .put_clip_part(server_id, upload_id, part_number, offset, bytes)
    }

    fn complete_clip(
        &self,
        server_id: &str,
        upload_id: &str,
        parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(CommunityError::Failed("Upload cancelled.".to_owned()));
        }
        self.inner.complete_clip(server_id, upload_id, parts, bytes)
    }

    fn download_clip(
        &self,
        server_id: &str,
        offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        let cancel = self.cancel.clone();
        let mut wrapper = CancelableSink {
            inner: sink,
            cancel: cancel.clone(),
        };
        let mut progress = |done: u64, total: u64| {
            if !cancel.load(Ordering::SeqCst) {
                on_progress(done, total);
            }
        };
        self.inner
            .download_clip(server_id, offset, &mut wrapper, &mut progress)
    }

    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(CommunityError::Failed("Unpublish cancelled.".to_owned()));
        }
        self.inner.unpublish(server_id)
    }
}

impl AppState {
    pub(crate) fn community_signed_in(&self) -> bool {
        self.community_session.status().signed_in
    }

    #[cfg(test)]
    pub(crate) fn community_tasks_pending(&self) -> bool {
        let community = &self.community;
        community.auth_task.is_some()
            || community.auth_request_task.is_some()
            || community.account_task.is_some()
            || community.browse_task.is_some()
            || community.yours_task.is_some()
            || community.restore_task.is_some()
            || community.fetch_task.is_some()
            || community.publish_task.is_some()
            || community.upload_task.is_some()
            || community.download_task.is_some()
            || community.unpublish_task.is_some()
            || community.sync_task.is_some()
    }

    fn signed_in(&self) -> bool {
        self.community_signed_in()
    }

    fn community_action_available(&self) -> bool {
        self.overlay.is_none()
            && self.player.is_none()
            && self.compare.is_none()
            && self.replay_screen.is_none()
    }

    fn transfer_cancel_available(&self) -> bool {
        self.overlay.is_none()
    }

    fn community_shortcuts_active(&self) -> bool {
        self.section == Section::Community && self.community_action_available()
    }

    fn invalidate_community_tasks(&mut self) {
        self.community.generation = self.community.generation.wrapping_add(1);
        self.community.browse_request = self.community.browse_request.wrapping_add(1);
        if let Some(job) = self.community.upload.as_ref() {
            job.cancel_flag.store(true, Ordering::SeqCst);
        }
        if let Some(job) = self.community.download.as_ref() {
            job.cancel_flag.store(true, Ordering::SeqCst);
        }
        if let Some(flag) = self.community.fetch_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(flag) = self.community.unpublish_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
        self.community.auth_task = None;
        self.community.auth_request_task = None;
        self.community.auth_busy = false;
        self.community.account_task = None;
        self.community.browse_task = None;
        self.community.browse_loading = false;
        self.community.browse_loading_more = false;
        self.community.yours_task = None;
        self.community.yours_loading = false;
        self.community.restore_task = None;
        self.community.restore_running = None;
        self.community.fetch_task = None;
        self.community.fetch_running = false;
        self.community.publish_task = None;
        self.community.upload_task = None;
        self.community.download_task = None;
        self.community.unpublish_task = None;
        self.community.unpublish_running = false;
        self.community.sync_task = None;
        self.community.sync_running = false;
        self.community.sync_snapshot = None;
        self.settings_sync.cancel_pending();
    }

    fn cancel_download_for_lap(&mut self, lap_id: &str) {
        let matches = self
            .community
            .download
            .as_ref()
            .is_some_and(|job| job.lap_id == lap_id);
        if !matches {
            return;
        }
        if let Some(job) = self.community.download.as_ref() {
            job.cancel_flag.store(true, Ordering::SeqCst);
        }
        self.community.download = None;
        self.community.download_task = None;
    }

    fn cancel_fetch(&mut self) {
        let in_flight = self.community.fetch_task.is_some() || self.community.fetch_running;
        if let Some(flag) = self.community.fetch_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
        self.community.fetch_task = None;
        self.community.fetch_running = false;
        let lap_id = self.community.fetch.take().map(|lap| lap.id);
        self.community.fetch_error = None;
        if in_flight
            && let Some(lap_id) = lap_id
            && self
                .store
                .load(&lap_id)
                .is_some_and(|record| record.origin == LapOrigin::Fetched)
            && local_remove_lap(&self.store, &lap_id)
        {
            if self
                .player
                .as_ref()
                .is_some_and(|player| player.lap_id == lap_id)
            {
                self.player = None;
            }
            self.refresh_library();
        }
    }

    fn community_now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis() as u64)
    }

    fn set_community_status(&mut self, text: impl Into<String>) {
        self.community.status = Some(text.into());
    }

    fn set_community_error(&mut self, text: impl Into<String>) {
        self.community.error = Some(text.into());
    }

    pub(crate) fn on_community_section_entered(&mut self, cx: &mut Context<Self>) {
        if self.signed_in() {
            self.maybe_start_account_sync(cx);
            if self.community.browse_laps.is_empty()
                && !self.community.browse_loading
                && self.community.browse_task.is_none()
            {
                self.start_community_browse(true, cx);
            }
            if self.community.tab == CommunityTab::Yours {
                self.start_yours_load(true, cx);
            }
        }
    }

    pub(crate) fn ensure_account_identity(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.community.identity_error = None;
            return;
        }
        if self.community_session.account_id().is_some() {
            self.community.identity_error = None;
            return;
        }
        if self.community.account_task.is_none() {
            self.start_account_sync(cx);
        }
    }

    pub(crate) fn retry_identity(&mut self, cx: &mut Context<Self>) {
        self.community.identity_error = None;
        self.community.error = None;
        if !self.signed_in() {
            return;
        }
        if self.current_account_id().is_some() {
            return;
        }
        if self.community.account_task.is_none() {
            self.start_account_sync(cx);
        }
    }

    pub(crate) fn retry_yours(&mut self, cx: &mut Context<Self>) {
        self.community.yours_error = None;
        self.community.restore_error = None;
        if !self.signed_in() {
            return;
        }
        if self.current_account_id().is_none() {
            self.retry_identity(cx);
        } else {
            self.start_yours_load(true, cx);
        }
        cx.notify();
    }

    pub(crate) fn on_settings_section_entered(&mut self, cx: &mut Context<Self>) {
        if self.signed_in() {
            self.maybe_start_account_sync(cx);
        }
    }

    pub(crate) fn handle_external_url(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = url.trim();
        if trimmed.to_ascii_lowercase().starts_with("file://") {
            let paths: Vec<PathBuf> = lapcraft_app::classify_urls(&[trimmed.to_owned()])
                .into_iter()
                .map(lapcraft_app::FileRoute::into_path)
                .collect();
            self.open_paths(&paths, window, cx);
            return;
        }
        self.open_community_link(trimmed, cx);
        cx.notify();
    }

    pub(crate) fn open_community_link(&mut self, input: &str, cx: &mut Context<Self>) -> bool {
        let Some(link) = parse_community_link(input) else {
            self.set_notice(
                "That link is not a supported community lap link.",
                NoticeKind::Error,
            );
            cx.notify();
            return false;
        };
        cx.open_url(&link.url);
        self.set_notice("Opened community link in browser", NoticeKind::Info);
        cx.notify();
        true
    }

    fn expire_community_session(&mut self, cx: &mut Context<Self>) {
        self.invalidate_community_tasks();
        self.community_session.clear();
        self.settings.account_email.clear();
        let _ = self.settings.save(&self.settings_path);
        self.community.account_profile = None;
        self.community.email_sent = false;
        self.community.browse_laps.clear();
        self.community.browse_next = None;
        self.community.browse_error = None;
        self.community.yours_rows.clear();
        self.community.yours_error = None;
        self.community.yours_loading = false;
        self.community.identity_error = None;
        self.community.restore_error = None;
        self.community.fetch = None;
        self.community.publish = None;
        self.community.upload = None;
        self.community.download = None;
        self.community.unpublish_lap = None;
        self.community.remove_fetched = None;
        self.community.error = None;
        self.community.status = Some("Signed out. Sign in again.".to_owned());
        self.set_notice("Signed out. Sign in again.", NoticeKind::Error);
        self.refresh_library();
        self.refresh_diagnostics();
        cx.notify();
    }

    fn handle_community_error(&mut self, error: CommunityError, cx: &mut Context<Self>) {
        if matches!(error, CommunityError::Unauthorized) {
            self.expire_community_session(cx);
            return;
        }
        let message = error.display_message();
        self.set_community_error(message.clone());
        self.set_notice(message, NoticeKind::Error);
        cx.notify();
    }

    fn community_error_text(error: &CommunityError) -> String {
        error.display_message()
    }

    pub(crate) fn submit_community_email(&mut self, cx: &mut Context<Self>) {
        if self.community.auth_busy || self.community.auth_request_task.is_some() {
            return;
        }
        let email = self
            .community_email_field
            .read(cx)
            .content()
            .trim()
            .to_owned();
        if email.is_empty() {
            self.set_community_error("Enter your email.");
            cx.notify();
            return;
        }
        self.community.error = None;
        self.community.auth_busy = true;
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send((generation, api.request_code(&email)));
        });
        self.community.auth_request_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn submit_community_code(&mut self, cx: &mut Context<Self>) {
        if self.community.auth_busy || self.community.auth_task.is_some() {
            return;
        }
        let email = self
            .community_email_field
            .read(cx)
            .content()
            .trim()
            .to_owned();
        let code = self
            .community_code_field
            .read(cx)
            .content()
            .trim()
            .to_owned();
        if email.is_empty() {
            self.set_community_error("Enter your email.");
            cx.notify();
            return;
        }
        if code.len() < 4 {
            self.set_community_error("Enter the sign in code from your email.");
            cx.notify();
            return;
        }
        self.community.error = None;
        self.community.auth_busy = true;
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send((generation, api.sign_in(&email, &code)));
        });
        self.community.auth_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn submit_auth_primary(&mut self, cx: &mut Context<Self>) {
        if !self.community.email_sent {
            self.submit_community_email(cx);
        } else {
            self.submit_community_code(cx);
        }
    }

    fn start_account_sync(&mut self, cx: &mut Context<Self>) {
        if self.community.account_task.is_some() {
            return;
        }
        let api = self.community_api.clone();
        let local_owner = self
            .profile_book
            .owner()
            .map(|profile| profile.psn_id.clone());
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let outcome = api.me().and_then(|profile| {
                if profile.psn.is_none()
                    && let Some(psn) = local_owner
                    && !psn.trim().is_empty()
                {
                    return match api.set_psn(Some(&psn)) {
                        Ok(updated) => Ok(AccountSyncOutcome {
                            profile: updated,
                            psn_update_failed: false,
                        }),
                        Err(CommunityError::Unauthorized)
                        | Err(CommunityError::AccountSuspended) => {
                            api.me().map(|profile| AccountSyncOutcome {
                                profile,
                                psn_update_failed: true,
                            })
                        }
                        Err(_) => Ok(AccountSyncOutcome {
                            profile,
                            psn_update_failed: true,
                        }),
                    };
                }
                Ok(AccountSyncOutcome {
                    profile,
                    psn_update_failed: false,
                })
            });
            let _ = sender.send((generation, outcome));
        });
        self.community.account_task = Some(receiver);
        cx.notify();
    }

    fn maybe_start_account_sync(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() || self.community.account_task.is_some() {
            return;
        }
        if self.community.account_profile.is_none()
            || self.settings.account_email.is_empty()
            || self.community_session.account_id().is_none()
        {
            self.start_account_sync(cx);
        }
    }

    fn finish_sign_in(&mut self, token: String, window: &mut Window, cx: &mut Context<Self>) {
        let email = self
            .community_email_field
            .read(cx)
            .content()
            .trim()
            .to_owned();
        let status = self.community_session.remember(&token);
        self.community.email_sent = false;
        self.community.auth_busy = false;
        self.community.error = None;
        self.community.identity_error = None;
        self.community.yours_rows.clear();
        self.community.yours_error = None;
        self.community.yours_loading = false;
        self.community.restore_error = None;
        self.settings.account_email = email;
        let _ = self.settings.save(&self.settings_path);
        self.community_code_field
            .update(cx, |field, cx| field.clear(window, cx));
        if let Some(notice) = status.notice() {
            self.set_community_status(notice);
            self.set_notice(notice, NoticeKind::Info);
        } else {
            self.set_community_status("Signed in.");
            self.set_notice("Signed in.", NoticeKind::Success);
        }
        self.refresh_diagnostics();
        self.start_account_sync(cx);
        self.start_community_browse(true, cx);
        self.analytics
            .capture("community_signed_in", Vec::<(String, String)>::new());
        cx.notify();
    }

    pub(crate) fn sign_out_community(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return;
        }
        let api = self.community_api.clone();
        let token = self.community_session.token();
        self.invalidate_community_tasks();
        let status = self.community_session.clear();
        self.community.account_profile = None;
        self.community.email_sent = false;
        self.community.browse_laps.clear();
        self.community.browse_next = None;
        self.community.browse_error = None;
        self.community.yours_rows.clear();
        self.community.yours_error = None;
        self.community.yours_loading = false;
        self.community.identity_error = None;
        self.community.restore_error = None;
        self.community.fetch = None;
        self.community.publish = None;
        self.community.upload = None;
        self.community.download = None;
        self.community.unpublish_lap = None;
        self.community.remove_fetched = None;
        self.community.error = None;
        self.settings.account_email.clear();
        let _ = self.settings.save(&self.settings_path);
        if let Some(token) = token {
            std::thread::spawn(move || {
                let _ = api.sign_out_with_token(&token);
            });
        }
        if let Some(notice) = status.notice() {
            self.set_community_status(notice);
            self.set_notice(notice, NoticeKind::Info);
        } else {
            self.set_community_status("Signed out.");
            self.set_notice("Signed out.", NoticeKind::Info);
        }
        self.refresh_library();
        self.refresh_diagnostics();
        cx.notify();
    }

    pub(crate) fn open_account_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.signed_in() && self.community.email_sent {
            let handle = self.community_code_field.read(cx).focus_handle();
            window.focus(&handle, cx);
            return;
        }
        let text = self.settings.account_email.clone();
        self.community_email_field.update(cx, |field, cx| {
            if field.content().is_empty() {
                field.set_text(&text, window, cx);
            }
        });
        let handle = self.community_email_field.read(cx).focus_handle();
        window.focus(&handle, cx);
    }

    pub(crate) fn toggle_community_tab(&mut self, cx: &mut Context<Self>) {
        if self.section != Section::Community {
            return;
        }
        let next = match self.community.tab {
            CommunityTab::Browse => CommunityTab::Yours,
            CommunityTab::Yours => CommunityTab::Browse,
        };
        self.select_community_tab(next, cx);
    }

    pub(crate) fn select_community_tab(&mut self, tab: CommunityTab, cx: &mut Context<Self>) {
        if self.community.tab != tab {
            self.community.tab = tab;
            if tab == CommunityTab::Yours {
                self.community.yours_selected = 0;
            }
        }
        if !self.signed_in() {
            cx.notify();
            return;
        }
        match tab {
            CommunityTab::Browse => {
                if self.community.browse_laps.is_empty() {
                    self.start_community_browse(true, cx);
                }
            }
            CommunityTab::Yours => self.start_yours_load(true, cx),
        }
        cx.notify();
    }

    pub(crate) fn start_yours_load(&mut self, reset: bool, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return;
        }
        let Some(account_id) = self.current_account_id() else {
            self.community.yours_error = None;
            self.ensure_account_identity(cx);
            cx.notify();
            return;
        };
        if !reset && self.community.yours_task.is_some() {
            return;
        }
        self.community.yours_loading = true;
        self.community.yours_error = None;
        self.community.restore_error = None;
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let thread_account = account_id.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let mut cursor: Option<String> = None;
            loop {
                match api.own_laps(cursor.as_deref()) {
                    Ok(page) => {
                        all.extend(page.laps);
                        match page.next {
                            Some(next) if Some(&next) != cursor.as_ref() => cursor = Some(next),
                            _ => break,
                        }
                    }
                    Err(error) => {
                        let _ = sender.send(Err(error));
                        return;
                    }
                }
            }
            let _ = sender.send(Ok(all));
        });
        self.community.yours_task = Some((generation, thread_account, receiver));
        cx.notify();
    }

    pub(crate) fn download_own_lap(&mut self, server_id: &str, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.set_notice("Sign in to download your laps", NoticeKind::Error);
            cx.notify();
            return;
        }
        let Some(account_id) = self.current_account_id() else {
            self.retry_identity(cx);
            cx.notify();
            return;
        };
        if self.community.restore_task.is_some() {
            self.set_notice("A lap download is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let server_id = server_id.to_owned();
        self.community.restore_running = Some(server_id.clone());
        self.community.restore_error = None;
        let api = self.community_api.clone();
        let store = LapStore::new(self.paths.data_dir.clone());
        let generation = self.community.generation;
        let thread_server = server_id.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = restore_own_lap(api.as_ref(), &store, &thread_server, &account_id);
            let _ = sender.send((generation, thread_server, result));
        });
        self.community.restore_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn cycle_community_kind(&mut self, cx: &mut Context<Self>) {
        self.community.browse_kind = match self.community.browse_kind {
            None => Some(EventKind::Daily),
            Some(EventKind::Daily) => Some(EventKind::TimeTrial),
            Some(EventKind::TimeTrial) => Some(EventKind::Championship),
            Some(EventKind::Championship) => None,
        };
        if self.section == Section::Community && self.community.tab == CommunityTab::Browse {
            self.start_community_browse(true, cx);
        }
    }

    pub(crate) fn cycle_community_sort(&mut self, cx: &mut Context<Self>) {
        self.community.browse_sort = match self.community.browse_sort {
            BoardSort::Fastest => BoardSort::Newest,
            BoardSort::Newest => BoardSort::Fastest,
        };
        if self.section == Section::Community && self.community.tab == CommunityTab::Browse {
            self.start_community_browse(true, cx);
        }
    }

    pub(crate) fn start_community_browse(&mut self, reset: bool, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return;
        }
        if !reset
            && (self.community.browse_task.is_some()
                || self.community.browse_next.is_none()
                || self.community.browse_loading_more)
        {
            return;
        }
        let query_text = self
            .community_search_field
            .read(cx)
            .content()
            .trim()
            .to_owned();
        let query = BrowseQuery {
            q: query_text,
            kind: self.community.browse_kind,
            sort: self.community.browse_sort,
            cursor: if reset {
                None
            } else {
                self.community.browse_next.clone()
            },
            ..BrowseQuery::default()
        };
        self.community.browse_request = self.community.browse_request.wrapping_add(1);
        let request_id = self.community.browse_request;
        if reset {
            self.community.browse_loading = true;
            self.community.browse_loading_more = false;
        } else {
            self.community.browse_loading_more = true;
        }
        self.community.browse_error = None;
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send((generation, request_id, api.browse(&query)));
        });
        self.community.browse_task = Some((reset, request_id, receiver));
        cx.notify();
    }

    pub(crate) fn retry_community_browse(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Community && self.community.tab == CommunityTab::Browse {
            self.start_community_browse(true, cx);
        }
    }

    pub(crate) fn load_more_community(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Community && self.community.tab == CommunityTab::Browse {
            self.start_community_browse(false, cx);
        }
    }

    pub(crate) fn move_community_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.section != Section::Community || self.overlay.is_some() || self.player.is_some() {
            return;
        }
        match self.community.tab {
            CommunityTab::Browse => {
                let groups = self.community_groups();
                let count: usize = groups.iter().map(|(_, laps)| laps.len()).sum();
                if count == 0 {
                    return;
                }
                let current = self.community.browse_selected.min(count - 1) as isize;
                self.community.browse_selected =
                    (current + delta).rem_euclid(count as isize) as usize;
            }
            CommunityTab::Yours => {
                let count = self.community.yours_rows.len();
                if count == 0 {
                    return;
                }
                let current = self.community.yours_selected.min(count - 1) as isize;
                self.community.yours_selected =
                    (current + delta).rem_euclid(count as isize) as usize;
            }
        }
        cx.notify();
    }

    fn community_groups(&self) -> Vec<(String, Vec<BoardLap>)> {
        let mut groups: Vec<(String, Vec<BoardLap>)> = Vec::new();
        for lap in &self.community.browse_laps {
            let key = match self.settings.library_grouping {
                LibraryGrouping::Event => lap
                    .event
                    .as_ref()
                    .map(|event| event.label.clone())
                    .unwrap_or_else(|| "No event".to_owned()),
                LibraryGrouping::Track => {
                    if lap.track_label.trim().is_empty() {
                        "Unknown track".to_owned()
                    } else {
                        lap.track_label.clone()
                    }
                }
            };
            if let Some((_, laps)) = groups.iter_mut().find(|(label, _)| *label == key) {
                laps.push(lap.clone());
            } else {
                groups.push((key, vec![lap.clone()]));
            }
        }
        groups
    }

    pub(crate) fn yours_local_for(&self, server_id: &str) -> Option<&LapSummary> {
        self.library.iter().find(|summary| {
            summary.origin == LapOrigin::Captured
                && summary.published_here
                && summary
                    .published
                    .as_ref()
                    .is_some_and(|published| published.id == server_id)
        })
    }

    pub(crate) fn primary_community_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.section != Section::Community || self.overlay.is_some() || self.player.is_some() {
            return;
        }
        match self.community.tab {
            CommunityTab::Browse => {
                let rows: Vec<BoardLap> = self
                    .community_groups()
                    .into_iter()
                    .flat_map(|(_, laps)| laps)
                    .collect();
                let Some(lap) = rows.get(self.community.browse_selected).cloned() else {
                    return;
                };
                self.activate_board_lap(lap, window, cx);
            }
            CommunityTab::Yours => {
                let Some(row) = self
                    .community
                    .yours_rows
                    .get(self.community.yours_selected)
                    .cloned()
                else {
                    return;
                };
                if let Some(local_id) = self
                    .yours_local_for(&row.id)
                    .map(|summary| summary.lap_id.clone())
                {
                    self.open_lap(&local_id, cx);
                } else {
                    self.download_own_lap(&row.id, cx);
                }
            }
        }
    }

    pub(crate) fn activate_browse_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.primary_community_row(window, cx);
    }

    fn activate_board_lap(&mut self, lap: BoardLap, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.iter().any(|summary| summary.lap_id == lap.id) {
            self.open_lap(&lap.id, cx);
            return;
        }
        if !self.signed_in() {
            self.set_notice("Sign in to fetch community laps", NoticeKind::Error);
            cx.notify();
            return;
        }
        self.community.fetch = Some(lap);
        self.community.fetch_error = None;
        self.community.fetch_running = false;
        self.open_overlay(Overlay::FetchLap, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn request_fetch_board_lap(
        &mut self,
        lap: BoardLap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_board_lap(lap, window, cx);
    }

    pub(crate) fn confirm_fetch_lap(&mut self, cx: &mut Context<Self>) {
        if self.community.fetch_running || self.community.fetch_task.is_some() {
            return;
        }
        if !self.signed_in() {
            self.community.fetch_error = Some("Sign in to fetch community laps.".to_owned());
            cx.notify();
            return;
        }
        let Some(lap) = self.community.fetch.clone() else {
            return;
        };
        self.community.fetch_running = true;
        self.community.fetch_error = None;
        let api = self.community_api.clone();
        let store = LapStore::new(self.paths.data_dir.clone());
        let generation = self.community.generation;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel_flag.clone();
        let fetch_cancel = cancel_flag.clone();
        self.community.fetch_cancel = Some(cancel_flag);
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let cancel_api = CancelableApi {
                inner: api.as_ref(),
                cancel: thread_cancel,
            };
            let result =
                fetch_lap_to_library_cancelable(&cancel_api, &store, &lap.id, &fetch_cancel);
            let _ = sender.send((generation, result));
        });
        self.community.fetch_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn request_publish_lap(
        &mut self,
        lap_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.signed_in() {
            self.set_notice("Sign in to publish laps", NoticeKind::Error);
            cx.notify();
            return;
        }
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            self.set_notice("Select a lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        if summary.origin == LapOrigin::Fetched {
            self.set_notice(
                "Fetched laps are read-only and cannot be published",
                NoticeKind::Error,
            );
            cx.notify();
            return;
        }
        if summary.published.is_some() {
            let message = if summary.published_elsewhere {
                "Published by another account"
            } else {
                "This lap is already published"
            };
            self.set_notice(message, NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(account_id) = self.current_account_id() else {
            self.ensure_account_identity(cx);
            self.set_notice("Checking your account. Try again.", NoticeKind::Info);
            cx.notify();
            return;
        };
        let Some(record) = self.store.load(lap_id) else {
            self.set_notice("Could not read lap metadata", NoticeKind::Error);
            cx.notify();
            return;
        };
        let gate = publish_issues(&record);
        let key = self
            .community
            .pending_publish_keys
            .entry(lap_id.to_owned())
            .or_insert_with(PublishKey::generate)
            .clone();
        self.community.publish = Some(PublishFlow {
            lap_id: lap_id.to_owned(),
            step: PublishStep::Metadata,
            key,
            account_id,
            busy: false,
            auto: false,
            error: if gate.is_empty() {
                None
            } else {
                Some(gate.join(" "))
            },
        });
        self.open_overlay(Overlay::PublishLap, window, cx);
    }

    pub(crate) fn request_publish_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                (self.section == Section::Library)
                    .then(|| self.require_library_selected(cx).map(|lap| lap.lap_id))
                    .flatten()
            });
        let Some(lap_id) = lap_id else {
            self.set_notice("Select a lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.request_publish_lap(&lap_id, window, cx);
    }

    pub(crate) fn publish_overlay_continue(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.community.publish.as_ref() else {
            return;
        };
        let lap_id = flow.lap_id.clone();
        let Some(record) = self.store.load(&lap_id) else {
            self.set_community_error("This lap is no longer on the device.");
            cx.notify();
            return;
        };
        let issues = publish_issues(&record);
        if !issues.is_empty() {
            if let Some(flow) = self.community.publish.as_mut() {
                flow.error = Some(issues.join(" "));
            }
            cx.notify();
            return;
        }
        if let Some(flow) = self.community.publish.as_mut() {
            flow.step = PublishStep::Telemetry;
            flow.error = None;
        }
        cx.notify();
    }

    pub(crate) fn publish_overlay_back(&mut self, cx: &mut Context<Self>) {
        if let Some(flow) = self.community.publish.as_mut() {
            flow.step = PublishStep::Metadata;
            flow.error = None;
        }
        cx.notify();
    }

    pub(crate) fn publish_overlay_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.community.publish.as_ref() else {
            return;
        };
        if flow.busy || self.community.publish_task.is_some() {
            return;
        }
        if !self.signed_in() {
            if let Some(flow) = self.community.publish.as_mut() {
                flow.error = Some("Sign in to publish laps.".to_owned());
            }
            cx.notify();
            return;
        }
        let lap_id = flow.lap_id.clone();
        let key = flow.key.clone();
        let Some(record) = self.store.load(&lap_id) else {
            if let Some(flow) = self.community.publish.as_mut() {
                flow.error = Some("This lap is no longer on the device.".to_owned());
            }
            cx.notify();
            return;
        };
        let issues = publish_issues(&record);
        if !issues.is_empty() {
            if let Some(flow) = self.community.publish.as_mut() {
                flow.error = Some(issues.join(" "));
            }
            cx.notify();
            return;
        }
        let telemetry = self
            .store
            .lap_dir(&lap_id)
            .ok()
            .and_then(|dir| fs::read(dir.join("lap.gt7lap")).ok());
        let Some(telemetry) = telemetry else {
            if let Some(flow) = self.community.publish.as_mut() {
                flow.error = Some("This lap has no telemetry to publish.".to_owned());
            }
            cx.notify();
            return;
        };
        if let Some(flow) = self.community.publish.as_mut() {
            flow.busy = true;
            flow.error = None;
        }
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread_lap = lap_id.clone();
        std::thread::spawn(move || {
            let result = api.publish_lap(&record, &key, &telemetry);
            let _ = sender.send((generation, thread_lap, result));
        });
        self.community.publish_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn request_upload_replay_selected(&mut self, cx: &mut Context<Self>) {
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                if self.section == Section::Community && self.community.tab == CommunityTab::Yours {
                    self.community
                        .yours_rows
                        .get(self.community.yours_selected)
                        .and_then(|row| self.yours_local_for(&row.id))
                        .map(|summary| summary.lap_id.clone())
                } else if self.section == Section::Library {
                    self.require_library_selected(cx).map(|lap| lap.lap_id)
                } else {
                    None
                }
            });
        let Some(lap_id) = lap_id else {
            self.set_notice("Select a published lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.start_upload_replay(&lap_id, None, cx);
    }

    pub(crate) fn start_upload_replay(
        &mut self,
        lap_id: &str,
        server_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.signed_in() {
            self.set_notice("Sign in to upload replays", NoticeKind::Error);
            cx.notify();
            return;
        }
        if self
            .community
            .upload
            .as_ref()
            .is_some_and(|job| job.running)
            || self.community.upload_task.is_some()
        {
            self.set_notice("A replay upload is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        if self.current_account_id().is_none() {
            self.ensure_account_identity(cx);
            let (message, kind) = match self.community.identity_error.clone() {
                Some(error) => (error, NoticeKind::Error),
                None => (
                    "Checking your account. Try again.".to_owned(),
                    NoticeKind::Info,
                ),
            };
            self.set_notice(message, kind);
            cx.notify();
            return;
        }
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            self.set_notice("This lap is no longer on the device", NoticeKind::Error);
            cx.notify();
            return;
        };
        if summary.origin == LapOrigin::Fetched {
            self.set_notice("Fetched laps are read-only", NoticeKind::Info);
            cx.notify();
            return;
        }
        if !summary.published_here {
            self.set_notice(
                "This lap is not published from this account",
                NoticeKind::Error,
            );
            cx.notify();
            return;
        }
        let Some(published) = summary.published.as_ref() else {
            self.set_notice(
                "Publish the lap before uploading its replay",
                NoticeKind::Error,
            );
            cx.notify();
            return;
        };
        let server_id = server_id.unwrap_or_else(|| published.id.clone());
        let Some(path) = self
            .store
            .lap_dir(lap_id)
            .ok()
            .map(|dir| dir.join("replay.mp4"))
        else {
            self.set_notice("Could not open this lap folder", NoticeKind::Error);
            cx.notify();
            return;
        };
        if !path.is_file() {
            self.community.without_clip.insert(lap_id.to_owned());
            self.set_notice("This lap has no replay to upload", NoticeKind::Error);
            cx.notify();
            return;
        }
        let previous = self
            .community
            .upload
            .as_ref()
            .filter(|job| job.lap_id == lap_id)
            .and_then(|job| job.state.clone());
        let job_state = previous.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel_flag.clone();
        let api = self.community_api.clone();
        let thread_path = path.clone();
        let thread_server = server_id.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let progress_sender = sender.clone();
        std::thread::spawn(move || {
            let cancel_api = CancelableApi {
                inner: api.as_ref(),
                cancel: thread_cancel,
            };
            let result = upload_clip_file(
                &cancel_api,
                &thread_server,
                &thread_path,
                previous,
                &mut |done, total| {
                    let _ = progress_sender.send(UploadMessage::Progress(done, total));
                },
            )
            .map(|(bytes, _)| bytes);
            let _ = sender.send(UploadMessage::Finished(result));
        });
        let total = fs::metadata(&path).map_or(0, |meta| meta.len());
        let start_done = self
            .community
            .upload
            .as_ref()
            .filter(|job| job.lap_id == lap_id)
            .and_then(|job| job.state.as_ref())
            .map_or(0, |state| state.offset);
        self.community.upload = Some(UploadJob {
            lap_id: lap_id.to_owned(),
            running: true,
            done: start_done,
            total,
            state: job_state,
            error: None,
            cancelled: false,
            uploaded: false,
            cancel_flag,
        });
        self.community.upload_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn cancel_upload_replay(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.community.upload.as_ref() {
            job.cancel_flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub(crate) fn request_unpublish_selected(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                if self.section == Section::Community && self.community.tab == CommunityTab::Yours {
                    self.community
                        .yours_rows
                        .get(self.community.yours_selected)
                        .and_then(|row| self.yours_local_for(&row.id))
                        .map(|summary| summary.lap_id.clone())
                } else if self.section == Section::Library {
                    self.require_library_selected(cx).map(|lap| lap.lap_id)
                } else {
                    None
                }
            });
        let Some(lap_id) = lap_id else {
            self.set_notice("Select a published lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.request_unpublish_lap(lap_id, window, cx);
    }

    pub(crate) fn request_unpublish_lap(
        &mut self,
        lap_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.signed_in() {
            self.set_notice("Sign in to unpublish laps", NoticeKind::Error);
            cx.notify();
            return;
        }
        if self.current_account_id().is_none() {
            self.ensure_account_identity(cx);
            self.set_notice("Checking your account. Try again.", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(summary) = self.library.iter().find(|summary| summary.lap_id == lap_id) else {
            self.set_notice("Select a published lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        if summary.origin == LapOrigin::Fetched || !summary.published_here {
            self.set_notice(
                "This lap is not published from this account",
                NoticeKind::Error,
            );
            cx.notify();
            return;
        }
        self.community.unpublish_lap = Some(lap_id);
        self.community.unpublish_running = false;
        self.community.unpublish_error = None;
        self.open_overlay(Overlay::ConfirmUnpublish, window, cx);
    }

    pub(crate) fn confirm_unpublish_lap(&mut self, cx: &mut Context<Self>) {
        if self.community.unpublish_running || self.community.unpublish_task.is_some() {
            return;
        }
        let Some(lap_id) = self.community.unpublish_lap.clone() else {
            return;
        };
        if !self.signed_in() {
            self.community.unpublish_error = Some("Sign in to unpublish laps.".to_owned());
            cx.notify();
            return;
        }
        self.community.unpublish_running = true;
        self.community.unpublish_error = None;
        let api = self.community_api.clone();
        let store = LapStore::new(self.paths.data_dir.clone());
        let generation = self.community.generation;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel_flag.clone();
        self.community.unpublish_cancel = Some(cancel_flag);
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread_lap = lap_id.clone();
        std::thread::spawn(move || {
            let cancel_api = CancelableApi {
                inner: api.as_ref(),
                cancel: thread_cancel,
            };
            let result = unpublish_lap(&cancel_api, &store, &thread_lap).map(|report| report.id);
            let _ = sender.send((generation, thread_lap, result));
        });
        self.community.unpublish_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn request_remove_fetched_lap(
        &mut self,
        lap_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            return;
        };
        if summary.origin != LapOrigin::Fetched {
            self.set_notice(
                "Only fetched laps can be removed this way",
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        self.community.remove_fetched = Some(lap_id.to_owned());
        self.open_overlay(Overlay::ConfirmRemoveFetched, window, cx);
    }

    pub(crate) fn confirm_remove_fetched_lap(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(lap_id) = self.community.remove_fetched.clone() else {
            return;
        };
        self.close_overlay(window, cx);
        self.cancel_download_for_lap(&lap_id);
        if local_remove_lap(&self.store, &lap_id) {
            if self
                .player
                .as_ref()
                .is_some_and(|player| player.lap_id == lap_id)
            {
                self.player = None;
            }
            self.refresh_library();
            self.set_community_status("Removed from this device.");
            self.set_notice("Removed from this device", NoticeKind::Success);
        } else {
            self.set_notice("Could not remove the fetched lap", NoticeKind::Error);
        }
        cx.notify();
    }

    pub(crate) fn request_remove_fetched_selected(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                if self.section == Section::Library {
                    self.require_library_selected(cx)
                        .map(|summary| summary.lap_id)
                } else {
                    None
                }
            });
        let Some(lap_id) = lap_id else {
            self.set_notice("Select a fetched lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.request_remove_fetched_lap(&lap_id, window, cx);
    }

    pub(crate) fn request_download_replay_selected(&mut self, cx: &mut Context<Self>) {
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                if self.section == Section::Library {
                    self.require_library_selected(cx)
                        .map(|summary| summary.lap_id)
                } else {
                    None
                }
            });
        let Some(lap_id) = lap_id else {
            self.set_notice("Select a fetched lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.start_download_replay(&lap_id, cx);
    }

    pub(crate) fn start_download_replay(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.set_notice("Sign in to download community replays", NoticeKind::Error);
            cx.notify();
            return;
        }
        let Some(account_id) = self.current_account_id() else {
            self.ensure_account_identity(cx);
            self.set_notice("Checking your account. Try again.", NoticeKind::Info);
            cx.notify();
            return;
        };
        if self
            .community
            .download
            .as_ref()
            .is_some_and(|job| job.running)
            || self.community.download_task.is_some()
        {
            self.set_notice("A replay download is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(record) = self.store.load(lap_id) else {
            self.set_notice("This lap is not on the device", NoticeKind::Error);
            cx.notify();
            return;
        };
        let fetched = record.origin == LapOrigin::Fetched;
        let own_published = record.origin == LapOrigin::Captured
            && record
                .published
                .as_ref()
                .is_some_and(|published| published.is_active_for(Some(&account_id)));
        if !fetched && !own_published {
            self.set_notice(
                "Only fetched laps or laps published by this account download community replays",
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        if record.published.is_none() {
            self.set_notice("This lap has no community id", NoticeKind::Error);
            cx.notify();
            return;
        }
        let resume = download_replay_staging_path(&self.store, lap_id)
            .ok()
            .is_some_and(|path| path.is_file());
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel_flag.clone();
        let api = self.community_api.clone();
        let store = LapStore::new(self.paths.data_dir.clone());
        let thread_lap = lap_id.to_owned();
        let thread_account = account_id.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let progress_sender = sender.clone();
        std::thread::spawn(move || {
            let cancel_api = CancelableApi {
                inner: api.as_ref(),
                cancel: thread_cancel,
            };
            let result = fetch_clip(
                &cancel_api,
                &store,
                &thread_lap,
                Some(&thread_account),
                resume,
                &mut |done, total| {
                    let _ = progress_sender.send(DownloadMessage::Progress(done, total));
                },
            );
            let _ = sender.send(DownloadMessage::Finished(result));
        });
        let total = 0;
        self.community.download = Some(DownloadJob {
            lap_id: lap_id.to_owned(),
            running: true,
            done: 0,
            total,
            error: None,
            cancelled: false,
            cancel_flag,
        });
        self.community.download_task = Some(receiver);
        cx.notify();
    }

    pub(crate) fn cancel_download_replay(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.community.download.as_ref() {
            job.cancel_flag.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    pub(crate) fn fetched_replay_job(&self, lap_id: &str) -> Option<&DownloadJob> {
        self.community
            .download
            .as_ref()
            .filter(|job| job.lap_id == lap_id)
    }

    pub(crate) fn fetch_replay_lock_text(&self, lap_id: &str) -> String {
        let Some(job) = self.fetched_replay_job(lap_id) else {
            return "Download it once to watch it on this device.".to_owned();
        };
        if job.running {
            let percent = progress_percent(job.done, job.total);
            return format!("Downloading replay {percent}%");
        }
        if let Some(error) = job.error.as_ref() {
            return error.clone();
        }
        if job.cancelled {
            return "Download cancelled.".to_owned();
        }
        "Download it once to watch it on this device.".to_owned()
    }

    pub(crate) fn toggle_settings_sync(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.set_notice("Sign in to sync settings", NoticeKind::Error);
            cx.notify();
            return;
        }
        self.settings.sync_settings = !self.settings.sync_settings;
        let enabled = self.settings.sync_settings;
        self.save_settings(cx);
        if enabled {
            self.start_settings_sync(true, cx);
            self.set_notice("Settings sync on", NoticeKind::Info);
        } else {
            self.settings_sync.cancel_pending();
            self.set_notice("Settings sync off", NoticeKind::Info);
        }
        cx.notify();
    }

    pub(crate) fn toggle_auto_publish(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_publish = !self.settings.auto_publish;
        self.save_settings(cx);
        self.set_notice(
            if self.settings.auto_publish {
                "Auto-publish on for laps you own"
            } else {
                "Auto-publish off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    pub(crate) fn retry_session_persistence(&mut self, cx: &mut Context<Self>) {
        let status = self.community_session.retry_persistence();
        if let Some(notice) = status.notice() {
            self.set_community_status(notice);
            self.set_notice(notice, NoticeKind::Info);
        } else if status.remembered {
            self.set_community_status("Sign-in saved securely.");
            self.set_notice("Sign-in saved securely.", NoticeKind::Success);
        } else {
            self.set_community_status("Sign in to remember this session.");
            self.set_notice("Sign in to remember this session.", NoticeKind::Info);
        }
        self.refresh_diagnostics();
        cx.notify();
    }

    pub(crate) fn resend_community_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.signed_in() {
            self.set_notice("Already signed in", NoticeKind::Info);
            cx.notify();
            return;
        }
        self.community.email_sent = false;
        self.community_code_field
            .update(cx, |field, cx| field.clear(window, cx));
        self.submit_community_email(cx);
    }

    pub(crate) fn toggle_analytics_consent(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings.analytics_enabled;
        self.analytics.set_consent(&mut self.settings, next);
        self.save_settings(cx);
        self.refresh_diagnostics();
        self.set_notice(
            if next {
                "Usage analytics on"
            } else {
                "Usage analytics off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    pub(crate) fn sync_settings_now(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.set_notice("Sign in to sync settings", NoticeKind::Error);
            cx.notify();
            return;
        }
        if !self.settings.sync_settings {
            self.set_notice("Settings sync is off", NoticeKind::Info);
            cx.notify();
            return;
        }
        self.start_settings_sync(true, cx);
    }

    fn start_settings_sync(&mut self, merge: bool, cx: &mut Context<Self>) {
        if !self.signed_in()
            || !self.settings.sync_settings
            || self.community.sync_running
            || self.community.sync_task.is_some()
        {
            return;
        }
        let api = self.community_api.clone();
        if merge {
            self.settings_sync.cancel_pending();
        }
        let mut sync = self.settings_sync.clone();
        let mut settings = self.settings.clone();
        self.community.sync_snapshot = Some(self.settings.clone());
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let report = if merge {
                sync.merge(api.as_ref(), &mut settings, true)
            } else {
                sync.sync_now(api.as_ref(), &mut settings, true)
            };
            let _ = sender.send((generation, sync, settings, report));
        });
        self.community.sync_task = Some(receiver);
        self.community.sync_running = true;
        cx.notify();
    }

    pub(crate) fn after_settings_saved(&mut self, cx: &mut Context<Self>) {
        if self.signed_in() && self.settings.sync_settings {
            self.settings_sync.record_change(Self::community_now_ms());
        } else {
            self.settings_sync.cancel_pending();
        }
        cx.notify();
    }

    pub(crate) fn maybe_flush_settings_sync(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.signed_in()
            || !self.settings.sync_settings
            || self.community.sync_running
            || self.community.sync_task.is_some()
        {
            return false;
        }
        let now = Self::community_now_ms();
        if self
            .settings_sync
            .pending_delay_ms(now)
            .is_some_and(|delay| delay == 0)
        {
            let api = self.community_api.clone();
            let mut sync = self.settings_sync.clone();
            self.settings_sync.cancel_pending();
            let mut settings = self.settings.clone();
            self.community.sync_snapshot = Some(self.settings.clone());
            let generation = self.community.generation;
            let (sender, receiver) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let report = sync.flush_if_due(api.as_ref(), &mut settings, true, now);
                let _ = sender.send((generation, sync, settings, report));
            });
            self.community.sync_task = Some(receiver);
            self.community.sync_running = true;
            cx.notify();
            return true;
        }
        false
    }

    fn finish_settings_sync(
        &mut self,
        generation: u64,
        sync: SettingsSync,
        settings: lapcraft_storage::Settings,
        report: SyncReport,
    ) -> bool {
        self.community.sync_task = None;
        self.community.sync_running = false;
        let snapshot = self.community.sync_snapshot.take();
        if generation != self.community.generation || !self.signed_in() {
            return true;
        }
        self.settings_sync.adopt_synced_state(&sync);
        let Some(snapshot) = snapshot else {
            return true;
        };
        let changed_settings = apply_syncable_fields(&mut self.settings, &snapshot, &settings);
        if changed_settings {
            let _ = self.settings.save(&self.settings_path);
            self.refresh_diagnostics();
        }
        let now = Self::community_now_ms();
        let pending_change = self.settings_sync.pending_delay_ms(now).is_some();
        if report.push_failed {
            self.settings_sync.record_change(now);
            self.set_community_status("Settings sync failed. Changes will be sent later.");
        } else if pending_change {
            self.set_community_status("Settings changed. Syncing again.");
        } else if !report.adopted.is_empty() {
            self.set_community_status("Settings updated from your account.");
        } else if !report.pushed.is_empty() || changed_settings {
            self.set_community_status("Settings synced.");
        }
        true
    }

    pub(crate) fn poll_community_tasks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = self.maybe_flush_settings_sync(cx);
        if let Some(task) = self.community.auth_request_task.as_ref() {
            match task.try_recv() {
                Ok((generation, result)) => {
                    self.community.auth_request_task = None;
                    self.community.auth_busy = false;
                    changed = true;
                    if generation == self.community.generation {
                        match result {
                            Ok(()) => {
                                self.community.email_sent = true;
                                self.community.error = None;
                                self.community.status =
                                    Some("Code sent. Check your email.".to_owned());
                                let handle = self.community_code_field.read(cx).focus_handle();
                                window.focus(&handle, cx);
                            }
                            Err(error) => {
                                let message = Self::community_error_text(&error);
                                self.set_community_error(message);
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.community.auth_request_task = None;
                    self.community.auth_busy = false;
                    self.set_community_error("Sign in stopped unexpectedly.");
                    changed = true;
                }
            }
        }
        let auth_outcome = match self.community.auth_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok((generation, result)) => Some((generation, result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.community.auth_task = None;
                    self.community.auth_busy = false;
                    self.community.error = Some("Sign in stopped unexpectedly.".to_owned());
                    changed = true;
                    None
                }
            },
            None => None,
        };
        if let Some((generation, result)) = auth_outcome {
            self.community.auth_task = None;
            self.community.auth_busy = false;
            changed = true;
            if generation == self.community.generation {
                match result {
                    Ok(token) => self.finish_sign_in(token, window, cx),
                    Err(error) => {
                        let message = Self::community_error_text(&error);
                        self.community.error = Some(message);
                    }
                }
            }
        }
        let account_outcome = match self.community.account_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok((generation, result)) => Some((generation, result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.community.account_task = None;
                    changed = true;
                    self.set_community_error("Account refresh stopped unexpectedly.");
                    None
                }
            },
            None => None,
        };
        if let Some((generation, result)) = account_outcome {
            self.community.account_task = None;
            changed = true;
            if generation != self.community.generation {
                let _ = result;
            } else {
                match result {
                    Ok(_outcome) if !self.signed_in() => {}
                    Ok(outcome) => {
                        let profile = outcome.profile;
                        self.community_session.save_account_id(&profile.id);
                        self.community.identity_error = None;
                        self.community.account_profile = Some(profile.clone());
                        if self.settings.account_email != profile.email {
                            self.settings.account_email = profile.email.clone();
                            let _ = self.settings.save(&self.settings_path);
                        }
                        if let Some(psn) = profile.psn.as_ref().filter(|psn| !psn.trim().is_empty())
                        {
                            let current_owner = self.profile_book.owner_psn.clone();
                            if current_owner
                                .as_deref()
                                .is_none_or(|owner| !owner.eq_ignore_ascii_case(psn))
                            {
                                let owner_profile =
                                    self.profile_book.profile(psn).cloned().unwrap_or(
                                        lapcraft_domain::profile::DriverProfile {
                                            psn_id: psn.clone(),
                                            nickname: psn.clone(),
                                            country_code: None,
                                            dr: None,
                                            sr: None,
                                            fetched_at_ms: None,
                                            not_found: false,
                                        },
                                    );
                                self.profile_book.set_owner(owner_profile);
                                if let Err(error) = self.save_profile_book() {
                                    self.set_notice(error, NoticeKind::Error);
                                }
                            }
                        }
                        if outcome.psn_update_failed {
                            self.set_community_status(
                                "Saved the PSN on this device. The account did not update yet.",
                            );
                        }
                        self.refresh_library();
                        if self.section == Section::Community
                            && self.community.tab == CommunityTab::Yours
                        {
                            self.start_yours_load(true, cx);
                        }
                        self.refresh_diagnostics();
                        if self.settings.sync_settings {
                            self.start_settings_sync(true, cx);
                        }
                    }
                    Err(error) => {
                        let message = Self::community_error_text(&error);
                        if self.current_account_id().is_none()
                            && !matches!(error, CommunityError::Unauthorized)
                        {
                            self.community.identity_error = Some(message);
                        }
                        self.handle_community_error(error, cx);
                    }
                }
            }
        }
        let browse_outcome = match self.community.browse_task.as_ref() {
            Some((reset, request_id, task)) => match task.try_recv() {
                Ok((generation, result_request, result)) => {
                    Some((*reset, *request_id, generation, result_request, result))
                }
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    *reset,
                    *request_id,
                    self.community.generation,
                    *request_id,
                    Err(CommunityError::Failed(
                        "The community did not answer.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((reset, request_id, generation, result_request, result)) = browse_outcome {
            if request_id != self.community.browse_request
                || result_request != self.community.browse_request
            {
                changed = true;
            } else {
                self.community.browse_task = None;
                self.community.browse_loading = false;
                self.community.browse_loading_more = false;
                changed = true;
                if generation == self.community.generation {
                    match result {
                        Ok(page) => {
                            if reset {
                                self.community.browse_laps = page.laps;
                                self.community.browse_selected = 0;
                            } else {
                                for lap in page.laps {
                                    if !self
                                        .community
                                        .browse_laps
                                        .iter()
                                        .any(|existing| existing.id == lap.id)
                                    {
                                        self.community.browse_laps.push(lap);
                                    }
                                }
                            }
                            self.community.browse_next = page.next;
                            self.community.browse_error = None;
                            self.community.error = None;
                        }
                        Err(error) => {
                            if matches!(error, CommunityError::Unauthorized) {
                                self.expire_community_session(cx);
                            } else {
                                let message = Self::community_error_text(&error);
                                self.community.browse_error = Some(message.clone());
                                self.set_community_error(message);
                            }
                        }
                    }
                }
            }
        }
        let yours_outcome = match self.community.yours_task.as_ref() {
            Some((generation, account_id, task)) => match task.try_recv() {
                Ok(result) => Some((*generation, account_id.clone(), result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    *generation,
                    account_id.clone(),
                    Err(CommunityError::Failed(
                        "The community did not answer.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((generation, account_id, result)) = yours_outcome {
            self.community.yours_task = None;
            self.community.yours_loading = false;
            changed = true;
            if generation == self.community.generation
                && self.current_account_id().as_deref() == Some(account_id.as_str())
            {
                match result {
                    Ok(rows) => {
                        let store = LapStore::new(self.paths.data_dir.clone());
                        reconcile_published_refs(&store, &account_id, &rows);
                        self.refresh_library();
                        self.community.yours_rows = rows;
                        self.community.yours_error = None;
                        let count = self.community.yours_rows.len();
                        if count == 0 {
                            self.community.yours_selected = 0;
                        } else if self.community.yours_selected >= count {
                            self.community.yours_selected = count - 1;
                        }
                    }
                    Err(error) => {
                        if matches!(error, CommunityError::Unauthorized) {
                            self.expire_community_session(cx);
                        } else {
                            let message = Self::community_error_text(&error);
                            self.community.yours_error = Some(message.clone());
                            self.set_community_status(message);
                        }
                    }
                }
            }
        }
        let restore_outcome = match self.community.restore_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    self.community.generation,
                    self.community.restore_running.clone().unwrap_or_default(),
                    Err(CommunityError::Failed(
                        "Downloading the lap did not finish.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((generation, _server_id, result)) = restore_outcome {
            self.community.restore_task = None;
            self.community.restore_running = None;
            changed = true;
            if generation == self.community.generation {
                match result {
                    Ok(local_id) => {
                        self.community.restore_error = None;
                        self.refresh_library();
                        if self.section == Section::Community
                            && self.community.tab == CommunityTab::Yours
                        {
                            self.start_yours_load(true, cx);
                        }
                        self.open_lap(&local_id, cx);
                        self.set_community_status("Lap downloaded from the community.");
                        self.set_notice("Lap downloaded", NoticeKind::Success);
                    }
                    Err(error) => {
                        if matches!(error, CommunityError::Unauthorized) {
                            self.expire_community_session(cx);
                        } else {
                            let message = Self::community_error_text(&error);
                            self.community.restore_error = Some(message.clone());
                            self.set_community_status(message);
                        }
                    }
                }
            }
        }
        let fetch_outcome = match self.community.fetch_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok((generation, result)) => Some((generation, result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    self.community.generation,
                    Err(CommunityError::Failed(
                        "Fetch stopped unexpectedly.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((generation, result)) = fetch_outcome {
            let cancelled = self
                .community
                .fetch_cancel
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::SeqCst));
            self.community.fetch_task = None;
            self.community.fetch_running = false;
            self.community.fetch_cancel = None;
            changed = true;
            if !cancelled && generation == self.community.generation {
                match result {
                    Ok(report) => {
                        let lap_id = report.id;
                        self.refresh_library();
                        self.community.fetch = None;
                        self.community.fetch_error = None;
                        self.set_community_status(
                            "Fetched lap. Replay stays locked until you download it.",
                        );
                        self.set_notice("Fetched lap", NoticeKind::Success);
                        if self.overlay == Some(Overlay::FetchLap) {
                            self.close_overlay(window, cx);
                        }
                        self.open_lap(&lap_id, cx);
                        self.analytics
                            .capture("lap_fetched", Vec::<(String, String)>::new());
                    }
                    Err(error) => {
                        if matches!(error, CommunityError::Unauthorized) {
                            self.expire_community_session(cx);
                        } else {
                            let message = Self::community_error_text(&error);
                            self.community.fetch_error = Some(message);
                        }
                    }
                }
            }
        }
        let publish_outcome = match self.community.publish_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok((generation, lap_id, result)) => Some((generation, lap_id, result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    self.community.generation,
                    self.community
                        .publish
                        .as_ref()
                        .map_or_else(String::new, |flow| flow.lap_id.clone()),
                    Err(CommunityError::Failed(
                        "Publishing did not finish.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((generation, lap_id, result)) = publish_outcome {
            self.community.publish_task = None;
            changed = true;
            if generation == self.community.generation {
                match result {
                    Ok(published) => {
                        let account_id = self
                            .community
                            .publish
                            .as_ref()
                            .map(|flow| flow.account_id.clone())
                            .or_else(|| self.community_session.account_id())
                            .unwrap_or_default();
                        let saved = self
                            .store
                            .load(&lap_id)
                            .map(|_| {
                                self.store.mark_published(
                                    &lap_id,
                                    Some(PublishedRef {
                                        id: published.id.clone(),
                                        published_at: published.published_at.clone(),
                                        account_id: Some(account_id),
                                    }),
                                )
                            })
                            .unwrap_or(Ok(None));
                        match saved {
                            Ok(_) => {
                                self.community.pending_publish_keys.remove(&lap_id);
                                let was_auto = self
                                    .community
                                    .publish
                                    .as_ref()
                                    .is_some_and(|flow| flow.auto);
                                self.community.publish = None;
                                if self.overlay == Some(Overlay::PublishLap) {
                                    self.close_overlay(window, cx);
                                }
                                self.refresh_library();
                                let has_replay = self
                                    .library
                                    .iter()
                                    .find(|summary| summary.lap_id == lap_id)
                                    .is_some_and(|summary| summary.has_replay);
                                if has_replay {
                                    self.set_community_status("Published. Uploading replay.");
                                    self.set_notice(
                                        if was_auto {
                                            "Published automatically. Uploading replay."
                                        } else {
                                            "Published. Uploading replay."
                                        },
                                        NoticeKind::Success,
                                    );
                                    self.start_upload_replay(&lap_id, Some(published.id), cx);
                                } else {
                                    self.community.without_clip.insert(lap_id.clone());
                                    self.set_community_status(
                                        "Published without a replay. Add a replay to upload it.",
                                    );
                                    self.set_notice(
                                        if was_auto {
                                            "Published automatically."
                                        } else {
                                            "Published."
                                        },
                                        NoticeKind::Success,
                                    );
                                }
                                self.analytics
                                    .capture("lap_published", Vec::<(String, String)>::new());
                            }
                            Err(error) => {
                                let message = format!(
                                    "Published, but the local lap could not be updated: {error}"
                                );
                                if let Some(flow) = self.community.publish.as_mut() {
                                    flow.busy = false;
                                    flow.error = Some(message.clone());
                                }
                                self.set_notice(message, NoticeKind::Error);
                            }
                        }
                    }
                    Err(error) => {
                        if matches!(error, CommunityError::Unauthorized) {
                            if let Some(flow) = self.community.publish.as_mut() {
                                flow.busy = false;
                            }
                            self.expire_community_session(cx);
                        } else {
                            let message = Self::community_error_text(&error);
                            let is_auto = self
                                .community
                                .publish
                                .as_ref()
                                .is_some_and(|flow| flow.auto);
                            if is_auto {
                                self.community.publish = None;
                                self.set_community_status(format!(
                                    "Auto-publish failed. {message}"
                                ));
                                self.set_notice(message, NoticeKind::Error);
                            } else if let Some(flow) = self.community.publish.as_mut() {
                                flow.busy = false;
                                flow.error = Some(message);
                            }
                        }
                    }
                }
            }
        }
        let upload_outcome = match self.community.upload_task.as_ref() {
            Some(task) => {
                let mut outcome = None;
                loop {
                    match task.try_recv() {
                        Ok(UploadMessage::Progress(done, total)) => {
                            if let Some(job) = self.community.upload.as_mut() {
                                job.done = done;
                                if total > 0 {
                                    job.total = total;
                                }
                            }
                            changed = true;
                        }
                        Ok(UploadMessage::Finished(result)) => {
                            outcome = Some(result);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            outcome = Some(Err(lapcraft_community::UploadFailure {
                                error: CommunityError::Failed(
                                    "Replay upload stopped unexpectedly.".to_owned(),
                                ),
                                state: self
                                    .community
                                    .upload
                                    .as_ref()
                                    .and_then(|job| job.state.clone().map(Box::new)),
                            }));
                            break;
                        }
                    }
                }
                outcome
            }
            None => None,
        };
        if let Some(result) = upload_outcome {
            self.community.upload_task = None;
            changed = true;
            let lap_id = self.community.upload.as_ref().map(|job| job.lap_id.clone());
            match result {
                Ok(_) => {
                    if let Some(job) = self.community.upload.as_mut() {
                        job.running = false;
                        job.uploaded = true;
                        job.done = job.total;
                        job.error = None;
                        job.cancelled = false;
                    }
                    if let Some(lap_id) = lap_id {
                        self.community.without_clip.remove(&lap_id);
                    }
                    self.set_community_status("Replay uploaded.");
                    self.set_notice("Replay uploaded", NoticeKind::Success);
                    if self.section == Section::Community
                        && self.community.tab == CommunityTab::Yours
                    {
                        self.start_yours_load(true, cx);
                    }
                    self.analytics
                        .capture("replay_uploaded", Vec::<(String, String)>::new());
                }
                Err(failure) => {
                    let cancelled = failure.error.display_message().contains("cancelled");
                    let message = failure.error.display_message();
                    if let Some(job) = self.community.upload.as_mut() {
                        job.running = false;
                        job.state = failure.state.map(|state| *state);
                        job.cancelled = cancelled;
                        job.error = Some(message.clone());
                        job.uploaded = false;
                    }
                    if let Some(lap_id) = lap_id {
                        self.community.without_clip.insert(lap_id);
                    }
                    if matches!(failure.error, CommunityError::Unauthorized) {
                        self.expire_community_session(cx);
                    } else {
                        self.set_community_status(if cancelled {
                            "Replay upload cancelled."
                        } else {
                            "Published without a replay. Retry the upload."
                        });
                        self.set_notice(message, NoticeKind::Error);
                    }
                }
            }
        }
        let download_outcome = match self.community.download_task.as_ref() {
            Some(task) => {
                let mut outcome = None;
                loop {
                    match task.try_recv() {
                        Ok(DownloadMessage::Progress(done, total)) => {
                            if let Some(job) = self.community.download.as_mut() {
                                job.done = done;
                                if total > 0 {
                                    job.total = total;
                                }
                            }
                            changed = true;
                        }
                        Ok(DownloadMessage::Finished(result)) => {
                            outcome = Some(result);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            outcome = Some(Err(CommunityError::Failed(
                                "Replay download stopped unexpectedly.".to_owned(),
                            )));
                            break;
                        }
                    }
                }
                outcome
            }
            None => None,
        };
        if let Some(result) = download_outcome {
            self.community.download_task = None;
            changed = true;
            let lap_id = self
                .community
                .download
                .as_ref()
                .map(|job| job.lap_id.clone());
            match result {
                Ok(_) => {
                    if let Some(job) = self.community.download.as_mut() {
                        job.running = false;
                        job.error = None;
                        job.cancelled = false;
                        if job.total == 0 {
                            job.total = job.done;
                        }
                    }
                    if let Some(lap_id) = lap_id {
                        if let Some(path) = self
                            .store
                            .lap_dir(&lap_id)
                            .ok()
                            .map(|dir| dir.join("replay.mp4"))
                            && let Some(player) = self.player.as_mut()
                            && player.lap_id == lap_id
                        {
                            player.attach_replay(path);
                        }
                        self.refresh_library();
                    }
                    self.set_community_status("Replay downloaded.");
                    self.set_notice("Replay downloaded", NoticeKind::Success);
                    self.analytics
                        .capture("replay_downloaded", Vec::<(String, String)>::new());
                }
                Err(error) => {
                    let cancelled = error.display_message().contains("cancelled");
                    let message = error.display_message();
                    if let Some(job) = self.community.download.as_mut() {
                        job.running = false;
                        job.cancelled = cancelled;
                        job.error = Some(message.clone());
                    }
                    if matches!(error, CommunityError::Unauthorized) {
                        self.expire_community_session(cx);
                    } else {
                        self.set_community_status(if cancelled {
                            "Replay download cancelled.".to_owned()
                        } else {
                            message.clone()
                        });
                        self.set_notice(message, NoticeKind::Error);
                    }
                }
            }
        }
        let unpublish_outcome = match self.community.unpublish_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    self.community.generation,
                    self.community.unpublish_lap.clone().unwrap_or_default(),
                    Err(CommunityError::Failed(
                        "Unpublish stopped unexpectedly.".to_owned(),
                    )),
                )),
            },
            None => None,
        };
        if let Some((generation, lap_id, result)) = unpublish_outcome {
            self.community.unpublish_task = None;
            self.community.unpublish_running = false;
            self.community.unpublish_cancel = None;
            changed = true;
            if generation == self.community.generation {
                match result {
                    Ok(_server_id) => {
                        self.community.unpublish_lap = None;
                        self.community.unpublish_error = None;
                        if self.overlay == Some(Overlay::ConfirmUnpublish) {
                            self.close_overlay(window, cx);
                        }
                        self.community.without_clip.remove(&lap_id);
                        self.refresh_library();
                        self.set_community_status("Unpublished. The lap stays on this device.");
                        self.set_notice(
                            "Unpublished. The lap stays on this device.",
                            NoticeKind::Success,
                        );
                        if self.section == Section::Community
                            && self.community.tab == CommunityTab::Yours
                        {
                            self.start_yours_load(true, cx);
                        }
                        self.analytics
                            .capture("lap_unpublished", Vec::<(String, String)>::new());
                    }
                    Err(error) => {
                        if matches!(error, CommunityError::Unauthorized) {
                            self.expire_community_session(cx);
                        } else {
                            self.community.unpublish_error =
                                Some(Self::community_error_text(&error));
                        }
                    }
                }
            }
        }
        let sync_outcome = match self.community.sync_task.as_ref() {
            Some(task) => match task.try_recv() {
                Ok(result) => Some(Ok(result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            },
            None => None,
        };
        match sync_outcome {
            Some(Ok((generation, sync, settings, report))) => {
                changed |= self.finish_settings_sync(generation, sync, settings, report);
            }
            Some(Err(())) => {
                self.community.sync_task = None;
                self.community.sync_running = false;
                self.community.sync_snapshot = None;
                self.settings_sync.record_change(Self::community_now_ms());
                self.set_community_status("Settings sync stopped unexpectedly.");
                self.set_notice("Settings sync stopped unexpectedly.", NoticeKind::Error);
                changed = true;
            }
            None => {}
        }
        if changed {
            cx.notify();
        }
        changed
    }

    pub(crate) fn render_community(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let signed_in = self.signed_in();
        let status_line = self
            .community
            .status
            .clone()
            .or_else(|| self.community_session.status().notice().map(str::to_owned));
        let error_line = self
            .community
            .error
            .clone()
            .or_else(|| self.community.browse_error.clone());
        let mut header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(30.))
                            .line_height(px(36.))
                            .text_color(rgb(theme::TEXT))
                            .child("Community"),
                    )
                    .child(
                        div()
                            .text_color(rgb(theme::MUTED))
                            .text_size(px(13.))
                            .child(if signed_in {
                                "Browse published laps and manage yours".to_owned()
                            } else {
                                "See laps other drivers have published, and share yours.".to_owned()
                            }),
                    ),
            );
        if signed_in {
            let email = self
                .community
                .account_profile
                .as_ref()
                .map(|profile| profile.email.clone())
                .unwrap_or_else(|| self.settings.account_email.clone());
            let psn = self
                .community
                .account_profile
                .as_ref()
                .and_then(|profile| profile.psn.clone())
                .or_else(|| self.profile_book.owner_psn.clone());
            let mut account_header = div().flex().items_center().gap(px(10.)).child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(13.))
                            .text_color(rgb(theme::TEXT))
                            .child(email),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED))
                            .child(format!(
                                "PSN: {}",
                                psn.unwrap_or_else(|| "Not set".to_owned())
                            )),
                    ),
            );
            if self.community_session.status().notice().is_some() {
                account_header = account_header.child(
                    action_button(
                        "community-retry-persistence",
                        "Retry saving sign-in",
                        "",
                        false,
                    )
                    .on_click(
                        cx.listener(|this, _, _window, cx| this.retry_session_persistence(cx)),
                    ),
                );
            }
            account_header = account_header.child(
                action_button("community-sign-out", "Sign out", "", false)
                    .on_click(cx.listener(|this, _, _window, cx| this.sign_out_community(cx))),
            );
            header = header.child(account_header);
        }
        let header = header.child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child("⌘2"),
        );
        let status_view = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(status_line.map(|text| {
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(text)
            }))
            .children(error_line.map(|text| {
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::RED))
                    .child(text)
            }));
        if !signed_in {
            let email_focused = self
                .community_email_field
                .read(cx)
                .focus_handle()
                .is_focused(window);
            let code_focused = self
                .community_code_field
                .read(cx)
                .focus_handle()
                .is_focused(window);
            let mut account = panel()
                .w(px(520.))
                .p(px(20.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(18.))
                        .child("Sign in to Community"),
                )
                .child(
                    div()
                        .text_color(rgb(theme::MUTED))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .child("Publishing and fetching use this account. Local laps stay on this device without signing in."),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_family(theme::MONO)
                                .text_color(rgb(if email_focused {
                                    theme::MINT
                                } else {
                                    theme::MUTED_DIM
                                }))
                                .child("EMAIL"),
                        )
                        .child(self.community_email_field.clone()),
                );
            if self.community.email_sent {
                account = account.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_family(theme::MONO)
                                .text_color(rgb(if code_focused {
                                    theme::MINT
                                } else {
                                    theme::MUTED_DIM
                                }))
                                .child("SIGN IN CODE"),
                        )
                        .child(self.community_code_field.clone()),
                );
            }
            account = account
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            action_button(
                                "community-sign-in",
                                if self.community.auth_busy {
                                    "Working…"
                                } else if self.community.email_sent {
                                    "Sign in"
                                } else {
                                    "Send code"
                                },
                                "↵",
                                true,
                            )
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.submit_auth_primary(cx)),
                            ),
                        )
                        .children(self.community.email_sent.then(|| {
                            action_button("community-resend-code", "Send a new code", "", false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.resend_community_code(window, cx);
                                }))
                        })),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED_DIM))
                        .child("We email a six-digit code. No password."),
                );
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .h_full()
                .min_h(px(0.))
                .p(px(24.))
                .gap(px(14.))
                .child(header)
                .child(status_view)
                .child(account);
        }
        let browse_selected = self.community.browse_selected;
        let yours_selected = self.community.yours_selected;
        let tab = self.community.tab;
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                segment_button(
                    "community-tab-browse",
                    "Browse",
                    tab == CommunityTab::Browse,
                )
                .on_click(cx.listener(|this, _, _window, cx| {
                    this.select_community_tab(CommunityTab::Browse, cx);
                })),
            )
            .child(
                segment_button("community-tab-yours", "Yours", tab == CommunityTab::Yours)
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.select_community_tab(CommunityTab::Yours, cx);
                    })),
            );
        let body = match tab {
            CommunityTab::Browse => self.render_community_browse(window, browse_selected, cx),
            CommunityTab::Yours => self.render_community_yours(yours_selected, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .p(px(24.))
            .gap(px(12.))
            .child(header)
            .child(tabs)
            .child(status_view)
            .child(body)
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("↑↓ select · Enter open or fetch · Enter in search to search · / search · Y browse or Yours · ⌘K commands"),
            )
    }

    fn render_community_browse(
        &self,
        window: &Window,
        selected: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let search_focused = self
            .community_search_field
            .read(cx)
            .focus_handle()
            .is_focused(window);
        let kinds = [
            ("All", None, "community-kind-all"),
            ("Daily", Some(EventKind::Daily), "community-kind-daily"),
            (
                "Time trial",
                Some(EventKind::TimeTrial),
                "community-kind-time-trial",
            ),
            (
                "World series",
                Some(EventKind::Championship),
                "community-kind-world-series",
            ),
        ];
        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .w(px(260.))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded_md()
                            .bg(rgb(theme::PANEL_RAISED))
                            .text_color(rgb(if search_focused {
                                theme::MINT
                            } else {
                                theme::MUTED_DIM
                            }))
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .child("/"),
                    )
                    .child(div().flex_1().child(self.community_search_field.clone())),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Press Enter to search"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .children(kinds.into_iter().map(|(label, kind, id)| {
                        segment_button(id, label, self.community.browse_kind == kind).on_click(
                            cx.listener(move |this, _, _window, cx| {
                                if this.community.browse_kind != kind {
                                    this.community.browse_kind = kind;
                                    this.community.browse_selected = 0;
                                    this.start_community_browse(true, cx);
                                }
                            }),
                        )
                    }))
                    .child(
                        action_button(
                            "community-sort",
                            match self.community.browse_sort {
                                BoardSort::Fastest => "Sort: Fastest",
                                BoardSort::Newest => "Sort: Newest",
                            },
                            "",
                            false,
                        )
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.cycle_community_sort(cx)),
                        ),
                    ),
            );
        let count_line = format!(
            "{} {}",
            self.community.browse_laps.len(),
            if self.community.browse_laps.len() == 1 {
                "lap"
            } else {
                "laps"
            }
        );
        let body = if self.community.browse_loading && self.community.browse_laps.is_empty() {
            div()
                .py(px(24.))
                .text_color(rgb(theme::MUTED))
                .text_size(px(13.))
                .child("Loading community laps…")
        } else if let Some(error) = self
            .community
            .browse_error
            .clone()
            .filter(|_| self.community.browse_laps.is_empty())
        {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(10.))
                .py(px(20.))
                .child(
                    div()
                        .text_color(rgb(theme::RED))
                        .text_size(px(13.))
                        .child(error),
                )
                .child(
                    action_button("community-retry", "Retry", "", false).on_click(
                        cx.listener(|this, _, _window, cx| this.retry_community_browse(cx)),
                    ),
                )
        } else if self.community.browse_laps.is_empty() {
            let query = self
                .community_search_field
                .read(cx)
                .content()
                .trim()
                .to_owned();
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(10.))
                .py(px(20.))
                .child(
                    div()
                        .text_color(rgb(theme::MUTED))
                        .text_size(px(13.))
                        .child(if query.is_empty() {
                            "No published laps yet.".to_owned()
                        } else {
                            "No laps match that search.".to_owned()
                        }),
                )
                .children((!query.is_empty()).then(|| {
                    action_button("community-clear-search", "Clear search", "", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.community_search_field
                                .update(cx, |field, cx| field.clear(window, cx));
                            this.community.browse_selected = 0;
                            this.start_community_browse(true, cx);
                        }),
                    )
                }))
        } else {
            let groups = self.community_groups();
            let mut row_index = 0usize;
            let mut children: Vec<gpui::AnyElement> = Vec::new();
            for (label, laps) in groups {
                let best = laps.iter().map(|lap| lap.lap_time_ms).min().unwrap_or(0);
                let count = laps.len();
                children.push(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(px(12.))
                        .pb(px(6.))
                        .px(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_full()
                                        .bg(rgb(theme::MINT)),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::MUTED))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family(theme::MONO)
                                        .text_color(rgb(theme::MUTED_DIM))
                                        .child(format!("best {}", format_lap_time(best))),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED_DIM))
                                .child(format!(
                                    "{count} {}",
                                    if count == 1 { "lap" } else { "laps" }
                                )),
                        )
                        .into_any_element(),
                );
                for lap in laps {
                    let index = row_index;
                    row_index += 1;
                    let is_selected = index == selected;
                    let fastest = lap.lap_time_ms == best;
                    let in_library = self.library.iter().any(|summary| summary.lap_id == lap.id);
                    let fetching = self.community.fetch_running
                        && self
                            .community
                            .fetch
                            .as_ref()
                            .is_some_and(|target| target.id == lap.id);
                    let time_text = if fetching {
                        "Fetching…".to_owned()
                    } else {
                        format_lap_time(lap.lap_time_ms)
                    };
                    let track = if lap.track_label.trim().is_empty() {
                        "Unknown track".to_owned()
                    } else {
                        lap.track_label.clone()
                    };
                    let driver = lap
                        .driver_psn_id
                        .clone()
                        .unwrap_or_else(|| "Driver not set".to_owned());
                    let date = format_date(
                        lap.published_at
                            .as_deref()
                            .unwrap_or(lap.captured_at.as_str()),
                    );
                    let mut badges = div().flex().items_center().gap(px(6.));
                    if fastest {
                        badges = badges.child(pill("Fastest", theme::AMBER, rgba(0x33fbbf24)));
                    }
                    if in_library {
                        badges = badges.child(pill(
                            "In library",
                            theme::MUTED,
                            rgb(theme::PANEL_RAISED),
                        ));
                    }
                    if lap.has_clip && !in_library {
                        badges = badges.child(pill("Replay", theme::CYAN, rgba(0x2638bdf8)));
                    }
                    if let Some(event) = lap.event.as_ref() {
                        badges = badges.child(pill(
                            &event.label,
                            theme::MUTED,
                            rgb(theme::PANEL_RAISED),
                        ));
                    }
                    let row = div()
                        .id(("community-row", index))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .h(px(60.))
                        .px(px(14.))
                        .rounded_md()
                        .border_1()
                        .border_color(if is_selected {
                            rgba(0x4034d399)
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_selected {
                            rgb(theme::PANEL_RAISED)
                        } else {
                            rgb(theme::PANEL)
                        })
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.community.browse_selected = index;
                            this.activate_browse_selected(window, cx);
                        }))
                        .child(div().w(px(4.)).h(px(36.)).rounded_md().bg(if is_selected {
                            rgb(theme::MINT)
                        } else {
                            rgba(0x00000000)
                        }))
                        .child(
                            div()
                                .w(px(132.))
                                .font_family(theme::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(20.))
                                .text_color(rgb(if fastest { theme::MINT } else { theme::TEXT }))
                                .child(time_text),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .flex_1()
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(14.))
                                        .text_color(rgb(theme::TEXT))
                                        .child(track),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::MUTED))
                                        .child(format!("{} · {driver} · {date}", lap.car_name)),
                                ),
                        )
                        .child(badges);
                    children.push(row.into_any_element());
                }
            }
            if self.community.browse_next.is_some() {
                children.push(
                    div()
                        .flex()
                        .justify_center()
                        .pt(px(12.))
                        .child(
                            action_button(
                                "community-load-more",
                                if self.community.browse_loading_more {
                                    "Loading…"
                                } else {
                                    "Load more"
                                },
                                "",
                                false,
                            )
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.load_more_community(cx)),
                            ),
                        )
                        .into_any_element(),
                );
            }
            div().flex().flex_col().flex_1().min_h(px(0.)).child(
                div()
                    .id("community-browse-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(children),
            )
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap(px(10.))
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(count_line),
                    )
                    .children(
                        self.community
                            .browse_error
                            .clone()
                            .filter(|_| !self.community.browse_laps.is_empty())
                            .map(|error| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(theme::RED))
                                            .child(error),
                                    )
                                    .child(
                                        action_button("community-retry-inline", "Retry", "", false)
                                            .on_click(cx.listener(|this, _, _window, cx| {
                                                this.retry_community_browse(cx)
                                            })),
                                    )
                            }),
                    ),
            )
            .child(body)
    }

    pub(crate) fn yours_row_status(&self, row: &BoardLap, local: Option<&LapSummary>) -> String {
        let restoring = self.community.restore_running.as_deref() == Some(row.id.as_str());
        if let Some(local) = local {
            let upload = self
                .community
                .upload
                .as_ref()
                .filter(|job| job.lap_id == local.lap_id);
            if let Some(job) = upload {
                if let Some(error) = job.error.as_ref().filter(|_| !job.running) {
                    format!("Published without a replay. {error}")
                } else if job.running {
                    "Uploading replay.".to_owned()
                } else if job.uploaded {
                    "Published with its replay.".to_owned()
                } else {
                    "Published.".to_owned()
                }
            } else if self.community.without_clip.contains(&local.lap_id) {
                "Published without a replay.".to_owned()
            } else if local.has_replay {
                "Replay not uploaded yet.".to_owned()
            } else {
                "Published without a replay.".to_owned()
            }
        } else if restoring {
            "Downloading lap…".to_owned()
        } else if row.has_clip {
            "Replay available on the community.".to_owned()
        } else {
            "Published without a replay.".to_owned()
        }
    }

    fn render_community_yours(&self, selected: usize, cx: &mut Context<Self>) -> Div {
        let error_block = self
            .community
            .identity_error
            .clone()
            .or_else(|| self.community.yours_error.clone())
            .or_else(|| self.community.restore_error.clone())
            .map(|error| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(rgb(theme::RED))
                            .child(error),
                    )
                    .child(
                        action_button("yours-retry", "Retry", "", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.retry_yours(cx))),
                    )
            });
        if self.community.yours_rows.is_empty() {
            let text = if self.community.yours_loading {
                "Loading your published laps…".to_owned()
            } else if error_block.is_some() {
                "Could not load your published laps.".to_owned()
            } else {
                "No published laps yet. Publish one from its edit sheet or the lap row menu."
                    .to_owned()
            };
            let mut empty = div()
                .flex()
                .flex_col()
                .flex_1()
                .items_start()
                .gap(px(10.))
                .py(px(20.))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(theme::MUTED))
                        .child(text),
                );
            if let Some(block) = error_block {
                empty = empty.child(block);
            }
            return empty;
        }
        let rows = &self.community.yours_rows;
        let mut list = div()
            .id("community-yours-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .gap(px(8.));
        if let Some(block) = error_block {
            list = list.child(block);
        }
        list = list.children(rows.iter().enumerate().map(|(index, row)| {
            let is_selected = index == selected;
            let local = self.yours_local_for(&row.id).cloned();
            let restoring = self.community.restore_running.as_deref() == Some(row.id.as_str());
            let upload = local.as_ref().and_then(|summary| {
                self.community
                    .upload
                    .as_ref()
                    .filter(|job| job.lap_id == summary.lap_id)
            });
            let mut actions = div().flex().items_center().gap(px(6.));
            if let Some(local) = local.as_ref() {
                let upload_id = local.lap_id.clone();
                if let Some(job) = upload {
                    if job.running {
                        let percent = progress_percent(job.done, job.total);
                        actions = actions
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::AMBER))
                                    .child(format!("Uploading replay {percent}%")),
                            )
                            .child(
                                action_button(("yours-cancel-upload", index), "Cancel", "", false)
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        this.cancel_upload_replay(cx)
                                    })),
                            );
                    } else if job.error.is_some() || job.cancelled {
                        let label = if job.cancelled {
                            "Upload replay"
                        } else {
                            "Retry upload"
                        };
                        let server_id = row.id.clone();
                        actions = actions.child(
                            action_button(("yours-upload", index), label, "", false).on_click(
                                cx.listener(move |this, _, _window, cx| {
                                    this.start_upload_replay(
                                        &upload_id,
                                        Some(server_id.clone()),
                                        cx,
                                    )
                                }),
                            ),
                        );
                    } else if job.uploaded {
                        actions = actions.child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MINT))
                                .child("Replay uploaded."),
                        );
                    } else if local.has_replay {
                        let server_id = row.id.clone();
                        actions = actions.child(
                            action_button(("yours-upload", index), "Upload replay", "", false)
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.start_upload_replay(
                                        &upload_id,
                                        Some(server_id.clone()),
                                        cx,
                                    )
                                })),
                        );
                    }
                } else if local.has_replay {
                    let server_id = row.id.clone();
                    actions = actions.child(
                        action_button(("yours-upload", index), "Upload replay", "", false)
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                this.start_upload_replay(&upload_id, Some(server_id.clone()), cx)
                            })),
                    );
                }
                let unpublish_id = local.lap_id.clone();
                actions = actions.child(
                    action_button(("yours-unpublish", index), "Unpublish", "", false).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.request_unpublish_lap(unpublish_id.clone(), window, cx)
                        }),
                    ),
                );
            } else {
                let server_id = row.id.clone();
                actions = actions.child(
                    action_button(
                        ("yours-download", index),
                        if restoring {
                            "Downloading…"
                        } else {
                            "Download"
                        },
                        "",
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.download_own_lap(&server_id, cx)
                    })),
                );
            }
            let status = self.yours_row_status(row, local.as_ref());
            let track = if row.track_label.trim().is_empty() {
                "Unknown track".to_owned()
            } else {
                row.track_label.clone()
            };
            let date = format_date(
                row.published_at
                    .as_deref()
                    .unwrap_or(row.captured_at.as_str()),
            );
            let mut badges = div().flex().items_center().gap(px(6.));
            badges = badges.child(pill("Published", theme::CYAN, rgba(0x2638bdf8)));
            if local.as_ref().is_some_and(|summary| summary.has_replay) {
                badges = badges.child(pill("Replay", theme::MINT, rgba(0x2634d399)));
            }
            if let Some(event) = row.event.as_ref() {
                badges = badges.child(pill(&event.label, theme::MUTED, rgb(theme::PANEL_RAISED)));
            }
            div()
                .id(("yours-row", index))
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .rounded_md()
                .border_1()
                .border_color(if is_selected {
                    rgba(0x4034d399)
                } else {
                    rgba(0x00000000)
                })
                .bg(if is_selected {
                    rgb(theme::PANEL_RAISED)
                } else {
                    rgb(theme::PANEL)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .w(px(132.))
                                .font_family(theme::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(20.))
                                .text_color(rgb(theme::TEXT))
                                .child(format_lap_time(row.lap_time_ms)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .flex_1()
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(14.))
                                        .child(track),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::MUTED))
                                        .child(format!(
                                            "{} · {} · {date}",
                                            row.car_name,
                                            row.driver_psn_id
                                                .as_deref()
                                                .unwrap_or("Driver not set")
                                        )),
                                ),
                        )
                        .child(badges),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED_DIM))
                                .child(status),
                        )
                        .child(actions),
                )
        }));
        div().flex().flex_col().flex_1().min_h(px(0.)).child(list)
    }

    pub(crate) fn render_settings_account(&self, cx: &mut Context<Self>) -> Div {
        let signed_in = self.signed_in();
        let email = self
            .community
            .account_profile
            .as_ref()
            .map(|profile| profile.email.clone())
            .unwrap_or_else(|| self.settings.account_email.clone());
        let psn = self
            .community
            .account_profile
            .as_ref()
            .and_then(|profile| profile.psn.clone())
            .or_else(|| self.profile_book.owner_psn.clone());
        let mut panel = settings_panel("ACCOUNT");
        if signed_in {
            let mut account_row =
                settings_row("Account", "Publishing and fetching use this account.").child(
                    div().flex().items_center().gap(px(10.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.))
                                    .child(if email.is_empty() {
                                        "Signed in".to_owned()
                                    } else {
                                        email.clone()
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED))
                                    .child(format!(
                                        "PSN: {}",
                                        psn.clone().unwrap_or_else(|| "Not set".to_owned())
                                    )),
                            ),
                    ),
                );
            if self.community_session.status().notice().is_some() {
                account_row = account_row.child(
                    action_button(
                        "settings-retry-persistence",
                        "Retry saving sign-in",
                        "",
                        false,
                    )
                    .on_click(
                        cx.listener(|this, _, _window, cx| this.retry_session_persistence(cx)),
                    ),
                );
            }
            account_row = account_row.child(
                action_button("settings-sign-out", "Sign out", "", false)
                    .on_click(cx.listener(|this, _, _window, cx| this.sign_out_community(cx))),
            );
            panel = panel.child(account_row);
            if let Some(error) = self.community.identity_error.clone() {
                panel = panel.child(
                    settings_row("Account check", error).child(
                        action_button("settings-retry-identity", "Retry", "", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.retry_identity(cx))),
                    ),
                );
            }
            panel = panel
                .child(
                    settings_row(
                        "Settings sync",
                        "Display, replay, and capture preferences follow your account. The console address, usage sharing, and API keys stay on this device.",
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                segment_button(
                                    "settings-sync-on",
                                    "On",
                                    self.settings.sync_settings,
                                )
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    if !this.settings.sync_settings {
                                        this.toggle_settings_sync(cx);
                                    }
                                })),
                            )
                            .child(
                                segment_button(
                                    "settings-sync-off",
                                    "Off",
                                    !self.settings.sync_settings,
                                )
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    if this.settings.sync_settings {
                                        this.toggle_settings_sync(cx);
                                    }
                                })),
                            ),
                    ),
                )
                .child(
                    settings_row(
                        "Auto-publish",
                        "Publish new captured laps you own automatically. Off unless you turn it on.",
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                segment_button(
                                    "settings-auto-publish-on",
                                    "On",
                                    self.settings.auto_publish,
                                )
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    if !this.settings.auto_publish {
                                        this.toggle_auto_publish(cx);
                                    }
                                })),
                            )
                            .child(
                                segment_button(
                                    "settings-auto-publish-off",
                                    "Off",
                                    !self.settings.auto_publish,
                                )
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    if this.settings.auto_publish {
                                        this.toggle_auto_publish(cx);
                                    }
                                })),
                            ),
                    ),
                );
        } else {
            let mut account_controls = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(190.)).child(self.community_email_field.clone()));
            if self.community.email_sent {
                account_controls = account_controls
                    .child(div().w(px(130.)).child(self.community_code_field.clone()));
            }
            account_controls = account_controls.child(
                action_button(
                    "settings-account-sign-in",
                    if self.community.auth_busy {
                        "Working…"
                    } else if self.community.email_sent {
                        "Sign in"
                    } else {
                        "Send code"
                    },
                    "↵",
                    true,
                )
                .on_click(cx.listener(|this, _, _window, cx| this.submit_auth_primary(cx))),
            );
            panel = panel
                .child(
                    settings_row(
                        "Account",
                        "Sign in to publish and fetch community laps. Local laps never need an account. We email a six-digit code.",
                    )
                    .child(account_controls),
                )
                .child(
                    settings_row(
                        "Settings sync",
                        "Sign in to sync display, replay, and capture preferences.",
                    )
                    .child(div().opacity(0.55).child(pill(
                        "Sign in required",
                        theme::MUTED,
                        rgb(theme::PANEL_RAISED),
                    ))),
                );
        }
        panel
    }
}

fn publish_issues(record: &LapRecord) -> Vec<String> {
    let mut issues = Vec::new();
    if record.origin == LapOrigin::Fetched {
        issues.push("Fetched laps are read-only and cannot be published.".to_owned());
    }
    if record.published.is_some() {
        issues.push("This lap is already published.".to_owned());
    }
    if record.track_id.trim().is_empty() {
        issues.push("Add a track before publishing.".to_owned());
    }
    if record
        .driver_psn_id
        .as_deref()
        .is_none_or(|psn| psn.trim().is_empty())
    {
        issues.push("Assign a driver before publishing.".to_owned());
    }
    if let Err(reason) = validate_record(record) {
        issues.push(format!("The lap data is invalid: {reason}."));
    }
    issues
}

impl AppState {
    pub(crate) fn render_publish_lap(&self, cx: &mut Context<Self>) -> Div {
        let Some(flow) = self.community.publish.as_ref() else {
            return div();
        };
        let record = self.store.load(&flow.lap_id);
        let Some(record) = record else {
            return overlay_shell("publish-overlay")
                .track_focus(&self.overlay_handle)
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(18.))
                        .child("Publish lap"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(theme::MUTED))
                        .child("This lap is no longer on the device."),
                )
                .child(div().flex().justify_end().child(
                    action_button("publish-close", "Close", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                ));
        };
        let issues = publish_issues(&record);
        let step = flow.step;
        let busy = flow.busy;
        let title = match step {
            PublishStep::Metadata => "Publish lap · Details",
            PublishStep::Telemetry => "Publish lap · Telemetry",
        };
        let mut modal = overlay_shell("publish-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .child(title),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(rgb(theme::MINT))
                            .child(format_lap_time(record.lap_time_ms)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(format!(
                        "{} · {} · {}",
                        if record.track_label.trim().is_empty() {
                            "Unknown track"
                        } else {
                            record.track_label.as_str()
                        },
                        record.car_name,
                        record.driver_psn_id.as_deref().unwrap_or("Driver not set")
                    )),
            );
        if step == PublishStep::Metadata {
            modal = modal.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(format!(
                        "Track id: {}",
                        if record.track_id.trim().is_empty() {
                            "Not set"
                        } else {
                            record.track_id.as_str()
                        }
                    ))
                    .child(format!(
                        "Driver: {}",
                        record.driver_psn_id.as_deref().unwrap_or("Not set")
                    ))
                    .child(format!(
                        "Event: {}",
                        record
                            .event
                            .as_ref()
                            .map_or("None", |event| event.label.as_str())
                    ))
                    .child(
                        "Listed laps require a track, an assigned driver, and passing validation.",
                    ),
            );
        } else {
            let telemetry_bytes = self
                .store
                .lap_dir(&flow.lap_id)
                .ok()
                .and_then(|dir| fs::metadata(dir.join("lap.gt7lap")).ok())
                .map_or(0, |meta| meta.len());
            modal = modal.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .text_size(px(12.)
                    )
                    .text_color(rgb(theme::MUTED))
                    .child(format!("Telemetry: {}", format_bytes(telemetry_bytes)))
                    .child("Publishing sends this lap and its telemetry to the community. Published laps are visible to signed-in accounts.")
                    .child("You can unpublish later. Publishing only includes the telemetry and metadata shown here."),
            );
        }
        if let Some(issues) = (!issues.is_empty()).then(|| issues.join(" ")) {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::RED))
                    .child(issues),
            );
        }
        if let Some(error) = flow.error.as_ref() {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::RED))
                    .child(error.clone()),
            );
        }
        modal = modal.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            segment_button(
                                "publish-auto-on",
                                "Auto-publish future laps I own: On",
                                self.settings.auto_publish,
                            )
                            .on_click(cx.listener(
                                |this, _, _window, cx| {
                                    if !this.settings.auto_publish {
                                        this.toggle_auto_publish(cx);
                                    }
                                },
                            )),
                        )
                        .child(
                            segment_button("publish-auto-off", "Off", !self.settings.auto_publish)
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    if this.settings.auto_publish {
                                        this.toggle_auto_publish(cx);
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(if issues_empty(&record) {
                            ""
                        } else {
                            "Resolve the checks to continue."
                        }),
                ),
        );
        let buttons = match step {
            PublishStep::Metadata => div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    action_button("publish-cancel", "Cancel", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                )
                .child(
                    action_button("publish-continue", "Continue", "Enter", true).on_click(
                        cx.listener(|this, _, _window, cx| this.publish_overlay_continue(cx)),
                    ),
                ),
            PublishStep::Telemetry => div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    action_button("publish-back", "Back", "", false).on_click(
                        cx.listener(|this, _, _window, cx| this.publish_overlay_back(cx)),
                    ),
                )
                .child(
                    action_button("publish-cancel", "Cancel", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                )
                .child(
                    action_button(
                        "publish-confirm",
                        if busy { "Publishing…" } else { "Publish lap" },
                        "Enter",
                        !busy && issues_empty(&record),
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.publish_overlay_confirm(cx))),
                ),
        };
        modal.child(buttons)
    }

    pub(crate) fn render_fetch_lap(&self, cx: &mut Context<Self>) -> Div {
        let Some(lap) = self.community.fetch.as_ref() else {
            return div();
        };
        let mut modal = overlay_shell("fetch-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::BOLD).text_size(px(18.)).child("Fetch lap"))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(rgb(theme::MINT))
                            .child(format_lap_time(lap.lap_time_ms)),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .child(format!(
                        "{} · {} · {}",
                        if lap.track_label.trim().is_empty() {
                            "Unknown track".to_owned()
                        } else {
                            lap.track_label.clone()
                        },
                        lap.car_name,
                        lap.driver_psn_id
                            .as_deref()
                            .unwrap_or("Driver not set")
                    )),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child("Fetch adds this lap to your library as a read-only lap. Its replay stays locked until you download it. Fetched laps cannot be published or included in library archives."),
            );
        if self.community.fetch_running {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::AMBER))
                    .child("Fetching…"),
            );
        }
        if let Some(error) = self.community.fetch_error.as_ref() {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::RED))
                    .child(error.clone()),
            );
        }
        modal.child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    action_button("fetch-cancel", "Cancel", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                )
                .child(
                    action_button(
                        "fetch-confirm",
                        if self.community.fetch_running {
                            "Fetching…"
                        } else if self.community.fetch_error.is_some() {
                            "Retry"
                        } else {
                            "Fetch lap"
                        },
                        "Enter",
                        !self.community.fetch_running,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.confirm_fetch_lap(cx))),
                ),
        )
    }

    pub(crate) fn render_confirm_unpublish(&self, cx: &mut Context<Self>) -> Div {
        let detail = self
            .community
            .unpublish_lap
            .as_deref()
            .and_then(|id| self.library.iter().find(|summary| summary.lap_id == id))
            .map(|summary| {
                format!(
                    "{} · {} · {}",
                    format_lap_time(summary.lap_time_ms),
                    summary.track_label,
                    summary.car_name
                )
            })
            .unwrap_or_else(|| "this lap".to_owned());
        let mut modal = overlay_shell("unpublish-overlay")
            .track_focus(&self.overlay_handle)
            .child(div().font_weight(FontWeight::BOLD).text_size(px(18.)).child("Unpublish lap?"))
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(format!(
                        "{detail}. This deletes the published lap from the community server and retires its id. The lap stays on this device."
                    )),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("To remove only the local copy, use Delete in Library instead."),
            );
        if self.community.unpublish_running {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::AMBER))
                    .child("Unpublishing…"),
            );
        }
        if let Some(error) = self.community.unpublish_error.as_ref() {
            modal = modal.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::RED))
                    .child(error.clone()),
            );
        }
        modal.child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    action_button("unpublish-cancel", "Cancel", "Esc", false).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                )
                .child(
                    action_button(
                        "unpublish-confirm",
                        if self.community.unpublish_running {
                            "Unpublishing…"
                        } else {
                            "Unpublish"
                        },
                        "Enter",
                        !self.community.unpublish_running,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.confirm_unpublish_lap(cx))),
                ),
        )
    }

    pub(crate) fn render_confirm_remove_fetched(&self, cx: &mut Context<Self>) -> Div {
        let detail = self
            .community
            .remove_fetched
            .as_deref()
            .and_then(|id| self.library.iter().find(|summary| summary.lap_id == id))
            .map(|summary| {
                format!(
                    "{} · {} · {}",
                    format_lap_time(summary.lap_time_ms),
                    summary.track_label,
                    summary.car_name
                )
            })
            .unwrap_or_else(|| "this fetched lap".to_owned());
        overlay_shell("remove-fetched-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Remove fetched lap?"),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(format!(
                        "{detail}. This removes the local copy from this device. It does not unpublish or change anything on the community server."
                    )),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(
                        action_button("remove-fetched-cancel", "Cancel", "Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlay(window, cx)
                            })),
                    )
                    .child(
                        action_button("remove-fetched-confirm", "Remove", "Enter", true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_remove_fetched_lap(window, cx)
                            })),
                    ),
            )
    }

    pub(crate) fn community_overlay_primary(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.overlay {
            Some(Overlay::PublishLap) => {
                let step = self.community.publish.as_ref().map(|flow| flow.step);
                let busy = self
                    .community
                    .publish
                    .as_ref()
                    .is_some_and(|flow| flow.busy);
                if busy {
                    return;
                }
                match step {
                    Some(PublishStep::Metadata) => self.publish_overlay_continue(cx),
                    Some(PublishStep::Telemetry) => self.publish_overlay_confirm(cx),
                    None => {}
                }
            }
            Some(Overlay::FetchLap) => self.confirm_fetch_lap(cx),
            Some(Overlay::ConfirmUnpublish) => self.confirm_unpublish_lap(cx),
            Some(Overlay::ConfirmRemoveFetched) => self.confirm_remove_fetched_lap(window, cx),
            _ => {}
        }
    }

    pub(crate) fn community_clear_overlay_state(&mut self) {
        match self.overlay {
            Some(Overlay::PublishLap) => self.community.publish = None,
            Some(Overlay::FetchLap) => self.cancel_fetch(),
            Some(Overlay::ConfirmUnpublish) => {
                self.community.unpublish_lap = None;
                self.community.unpublish_error = None;
                self.community.unpublish_running = false;
            }
            Some(Overlay::ConfirmRemoveFetched) => self.community.remove_fetched = None,
            _ => {}
        }
    }

    pub(crate) fn community_open_lap_in_browser(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Community
            && self.community.tab == CommunityTab::Browse
            && let Some(lap) = self
                .community_groups()
                .into_iter()
                .flat_map(|(_, laps)| laps)
                .nth(self.community.browse_selected)
        {
            let url = format!("{COMMUNITY_LINK_BASE}{}", lap.id);
            self.open_community_link(&url, cx);
            return;
        }
        self.set_notice("Select a community lap first", NoticeKind::Error);
        cx.notify();
    }

    pub(crate) fn community_auto_publish_saved_lap(
        &mut self,
        lap_id: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.settings.auto_publish || !self.signed_in() {
            return;
        }
        let Some(record) = self.store.load(lap_id) else {
            return;
        };
        if !auto_publish_eligible(&record, self.profile_book.owner_psn.as_deref()) {
            return;
        }
        if self.community.publish_task.is_some() {
            self.set_notice("A publish is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(account_id) = self.current_account_id() else {
            self.ensure_account_identity(cx);
            self.set_community_status("Auto-publish failed. Checking your account.");
            cx.notify();
            return;
        };
        let key = self
            .community
            .pending_publish_keys
            .entry(lap_id.to_owned())
            .or_insert_with(PublishKey::generate)
            .clone();
        let telemetry = self
            .store
            .lap_dir(lap_id)
            .ok()
            .and_then(|dir| fs::read(dir.join("lap.gt7lap")).ok());
        let Some(telemetry) = telemetry else {
            let message = "This lap has no telemetry to publish.";
            self.set_community_status(format!("Auto-publish failed. {message}"));
            self.set_notice(message, NoticeKind::Error);
            cx.notify();
            return;
        };
        self.community.publish = Some(PublishFlow {
            lap_id: lap_id.to_owned(),
            step: PublishStep::Telemetry,
            key: key.clone(),
            account_id,
            busy: true,
            auto: true,
            error: None,
        });
        let api = self.community_api.clone();
        let generation = self.community.generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread_lap = lap_id.to_owned();
        std::thread::spawn(move || {
            let result = api.publish_lap(&record, &key, &telemetry);
            let _ = sender.send((generation, thread_lap, result));
        });
        self.community.publish_task = Some(receiver);
        let _ = cx;
    }

    pub(crate) fn on_select_community(
        &mut self,
        _: &super::SelectCommunity,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_section(Section::Community, window, cx);
    }

    pub(crate) fn on_toggle_community_tab(
        &mut self,
        _: &super::ToggleCommunityTab,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_shortcuts_active() {
            self.toggle_community_tab(cx);
        }
    }

    pub(crate) fn on_cycle_community_kind(
        &mut self,
        _: &super::CycleCommunityKind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_shortcuts_active() {
            self.cycle_community_kind(cx);
        }
    }

    pub(crate) fn on_cycle_community_sort(
        &mut self,
        _: &super::CycleCommunitySort,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_shortcuts_active() {
            self.cycle_community_sort(cx);
        }
    }

    pub(crate) fn on_community_sign_in(
        &mut self,
        _: &super::CommunitySignIn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() && !self.signed_in() {
            self.open_section(Section::Community, window, cx);
            self.open_account_focus(window, cx);
        }
    }

    pub(crate) fn on_community_sign_out(
        &mut self,
        _: &super::CommunitySignOut,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.sign_out_community(cx);
        }
    }

    pub(crate) fn on_resend_community_code(
        &mut self,
        _: &super::ResendCommunityCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.resend_community_code(window, cx);
        }
    }

    pub(crate) fn on_retry_community(
        &mut self,
        _: &super::RetryCommunity,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_shortcuts_active() {
            self.retry_community_browse(cx);
        }
    }

    pub(crate) fn on_load_more_community(
        &mut self,
        _: &super::LoadMoreCommunity,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_shortcuts_active() {
            self.load_more_community(cx);
        }
    }

    pub(crate) fn on_publish_selected(
        &mut self,
        _: &super::PublishSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.request_publish_selected(window, cx);
        }
    }

    pub(crate) fn on_upload_replay_selected(
        &mut self,
        _: &super::UploadReplaySelected,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.request_upload_replay_selected(cx);
        }
    }

    pub(crate) fn on_unpublish_selected(
        &mut self,
        _: &super::UnpublishSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.request_unpublish_selected(window, cx);
        }
    }

    pub(crate) fn on_download_replay_selected(
        &mut self,
        _: &super::DownloadReplaySelected,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.request_download_replay_selected(cx);
        }
    }

    pub(crate) fn on_remove_fetched_selected(
        &mut self,
        _: &super::RemoveFetchedSelected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.request_remove_fetched_selected(window, cx);
        }
    }

    pub(crate) fn on_toggle_auto_publish(
        &mut self,
        _: &super::ToggleAutoPublish,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_action_available() {
            self.toggle_auto_publish(cx);
        }
    }

    pub(crate) fn on_cancel_upload(
        &mut self,
        _: &super::CancelUpload,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.transfer_cancel_available() {
            self.cancel_upload_replay(cx);
        }
    }

    pub(crate) fn on_cancel_download(
        &mut self,
        _: &super::CancelDownload,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.transfer_cancel_available() {
            self.cancel_download_replay(cx);
        }
    }

    pub(crate) fn on_toggle_settings_sync(
        &mut self,
        _: &super::ToggleSettingsSync,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.toggle_settings_sync(cx);
        }
    }

    pub(crate) fn on_toggle_analytics_consent(
        &mut self,
        _: &super::ToggleAnalyticsConsent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.toggle_analytics_consent(cx);
        }
    }

    pub(crate) fn on_sync_settings_now(
        &mut self,
        _: &super::SyncSettingsNow,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.sync_settings_now(cx);
        }
    }
}

fn issues_empty(record: &LapRecord) -> bool {
    publish_issues(record).is_empty()
}

fn progress_percent(done: u64, total: u64) -> u64 {
    done.saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0)
        .min(100)
}

fn auto_publish_eligible(record: &LapRecord, owner_psn: Option<&str>) -> bool {
    if record.origin == LapOrigin::Fetched
        || record.published.is_some()
        || record.track_id.trim().is_empty()
        || validate_record(record).is_err()
    {
        return false;
    }
    let Some(driver) = record
        .driver_psn_id
        .as_deref()
        .filter(|driver| !driver.trim().is_empty())
    else {
        return false;
    };
    let Some(owner) = owner_psn.filter(|owner| !owner.trim().is_empty()) else {
        return false;
    };
    driver.eq_ignore_ascii_case(owner)
}

pub(crate) fn run_community_palette(
    app: &mut AppState,
    command: PaletteCommand,
    window: &mut Window,
    cx: &mut Context<AppState>,
) -> bool {
    match command {
        PaletteCommand::GoCommunity => app.open_section(Section::Community, window, cx),
        PaletteCommand::CommunitySignIn => {
            if app.signed_in() {
                app.set_notice("Already signed in", NoticeKind::Info);
                cx.notify();
            } else {
                app.open_section(Section::Community, window, cx);
                app.open_account_focus(window, cx);
            }
        }
        PaletteCommand::CommunitySignOut => app.sign_out_community(cx),
        PaletteCommand::CommunityToggleTab => app.toggle_community_tab(cx),
        PaletteCommand::CycleCommunityKind => app.cycle_community_kind(cx),
        PaletteCommand::CycleCommunitySort => app.cycle_community_sort(cx),
        PaletteCommand::RetryCommunity => app.retry_community_browse(cx),
        PaletteCommand::LoadMoreCommunity => app.load_more_community(cx),
        PaletteCommand::PublishLap => app.request_publish_selected(window, cx),
        PaletteCommand::UploadReplay => app.request_upload_replay_selected(cx),
        PaletteCommand::UnpublishLap => app.request_unpublish_selected(window, cx),
        PaletteCommand::DownloadReplay => app.request_download_replay_selected(cx),
        PaletteCommand::RemoveFetchedLap => app.request_remove_fetched_selected(window, cx),
        PaletteCommand::ToggleAutoPublish => app.toggle_auto_publish(cx),
        PaletteCommand::RetrySessionPersistence => app.retry_session_persistence(cx),
        PaletteCommand::CancelUpload => app.cancel_upload_replay(cx),
        PaletteCommand::CancelDownload => app.cancel_download_replay(cx),
        PaletteCommand::ResendSignInCode => app.resend_community_code(window, cx),
        PaletteCommand::ToggleSettingsSync => app.toggle_settings_sync(cx),
        PaletteCommand::ToggleAnalyticsConsent => app.toggle_analytics_consent(cx),
        PaletteCommand::SyncSettingsNow => app.sync_settings_now(cx),
        PaletteCommand::OpenCommunityLapInBrowser => app.community_open_lap_in_browser(cx),
        _ => return false,
    }
    true
}
