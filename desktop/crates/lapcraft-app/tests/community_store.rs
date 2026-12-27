use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use lapcraft_app::secrets::{
    ACCOUNT_ID_KEY, ACCOUNT_SESSION_TOKEN, CommunitySession, MemorySecretStore,
    SESSION_NOT_REMEMBERED_NOTICE, SESSION_REMOVE_FAILED_NOTICE, SecretError, SecretStore,
};
use lapcraft_app::{
    AccountIdentity, fetch_clip, fetch_lap_to_library, fetched_replay_staging_path,
    local_remove_lap, reconcile_published_refs, resolve_account_id, restore_own_lap, unpublish_lap,
};
use lapcraft_community::{
    AccountProfile, BoardLap, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    CommunityApi, CommunityError, FetchedLap, LapMetadata, PublishedLap,
};
use lapcraft_domain::Sample;
use lapcraft_formats::{LapOrigin, LapRecord, PublishedRef, encode_telemetry};
use lapcraft_storage::{LapError, LapStore, PublishedDenial, Settings, export_archive};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-app-community-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn fetched_record(id: &str) -> LapRecord {
    LapRecord {
        schema_version: 3,
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        lap_time_ms: 95_842,
        lap_time_source: lapcraft_formats::LapTimeSource::Reported,
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka Circuit".to_owned(),
        car_code: 3529,
        car_name: "Dallara SF23".to_owned(),
        start_tick_nanos: 0,
        end_tick_nanos: 95_842_000_000,
        sample_rate_hz: 60,
        lead_in_ms: 0,
        driver_psn_id: Some("other_driver".to_owned()),
        driver_country: Some("JP".to_owned()),
        event: None,
        tyre: None,
        tcs: None,
        brake_balance: None,
        lap_count: 0,
        origin: LapOrigin::Fetched,
        published: Some(PublishedRef {
            id: id.to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: None,
        }),
    }
}

fn telemetry() -> Vec<u8> {
    encode_telemetry(&[Sample::test_sample(0, 1, 0)])
}

fn board_lap(id: &str, published_at: &str) -> BoardLap {
    BoardLap {
        id: id.to_owned(),
        lap_time_ms: 95_842,
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka Circuit".to_owned(),
        car_name: "Dallara SF23".to_owned(),
        driver_psn_id: Some("other_driver".to_owned()),
        driver_country: Some("JP".to_owned()),
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        published_at: Some(published_at.to_owned()),
        event: None,
        has_clip: true,
    }
}

fn signed_in_session(account_id: &str) -> Arc<CommunitySession> {
    let session = CommunitySession::new(Arc::new(MemorySecretStore::new()));
    session.remember("token");
    session.save_account_id(account_id);
    Arc::new(session)
}

fn cleared_session() -> Arc<CommunitySession> {
    Arc::new(CommunitySession::new(Arc::new(MemorySecretStore::new())))
}

type Hook = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct FakeState {
    fetched: Option<FetchedLap>,
    fetch_calls: Vec<String>,
    unpublish_calls: Vec<String>,
    download_calls: Vec<String>,
    fail_download: bool,
    fail_unpublish: bool,
    me_result: Option<Result<AccountProfile, CommunityError>>,
    me_calls: usize,
    fetch_hook: Option<Hook>,
    unpublish_hook: Option<Hook>,
}

struct FakeApi {
    state: Mutex<FakeState>,
}

impl FakeApi {
    fn new(fetched: Option<FetchedLap>) -> Self {
        Self {
            state: Mutex::new(FakeState {
                fetched,
                ..FakeState::default()
            }),
        }
    }

    fn fetch_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().fetch_calls.clone()
    }

    fn unpublish_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().unpublish_calls.clone()
    }

    fn download_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().download_calls.clone()
    }

    fn set_fail_download(&self, fail: bool) {
        self.state.lock().unwrap().fail_download = fail;
    }

    fn set_fail_unpublish(&self, fail: bool) {
        self.state.lock().unwrap().fail_unpublish = fail;
    }

    fn set_fetch_hook(&self, hook: impl FnOnce() + Send + 'static) {
        self.state.lock().unwrap().fetch_hook = Some(Box::new(hook));
    }

    fn set_unpublish_hook(&self, hook: impl FnOnce() + Send + 'static) {
        self.state.lock().unwrap().unpublish_hook = Some(Box::new(hook));
    }

    fn set_me_result(&self, result: Result<AccountProfile, CommunityError>) {
        self.state.lock().unwrap().me_result = Some(result);
    }

    fn me_calls(&self) -> usize {
        self.state.lock().unwrap().me_calls
    }
}

impl CommunityApi for FakeApi {
    fn request_code(&self, _email: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_in(&self, _email: &str, _code: &str) -> Result<String, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.me_calls += 1;
        state
            .me_result
            .clone()
            .unwrap_or_else(|| Err(CommunityError::Failed("not used".to_owned())))
    }

    fn set_psn(&self, _psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn put_settings(
        &self,
        _values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn browse(&self, _query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn create_draft(&self, _record: &LapRecord, _server_id: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn upload_telemetry(
        &self,
        _record: &LapRecord,
        _server_id: &str,
        _bytes: &[u8],
    ) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn publish(&self, _server_id: &str) -> Result<PublishedLap, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch_metadata(&self, _server_id: &str) -> Result<LapMetadata, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch_telemetry(&self, _server_id: &str) -> Result<Vec<u8>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch(&self, server_id: &str) -> Result<FetchedLap, CommunityError> {
        let hook = {
            let mut state = self.state.lock().unwrap();
            state.fetch_calls.push(server_id.to_owned());
            state.fetch_hook.take()
        };
        if let Some(hook) = hook {
            hook();
        }
        let state = self.state.lock().unwrap();
        state.fetched.clone().ok_or(CommunityError::NotFound)
    }

    fn begin_clip(&self, _server_id: &str, _bytes: u64) -> Result<ClipTicket, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn put_clip_part(
        &self,
        _server_id: &str,
        _upload_id: &str,
        _part_number: u32,
        _offset: u64,
        _bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn complete_clip(
        &self,
        _server_id: &str,
        _upload_id: &str,
        _parts: &[ClipPart],
        _bytes: u64,
    ) -> Result<u64, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn download_clip(
        &self,
        server_id: &str,
        _offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.download_calls.push(server_id.to_owned());
        if state.fail_download {
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        sink.write(b"clip").map_err(CommunityError::Failed)?;
        on_progress(4, 4);
        Ok(ClipDownload {
            written: 4,
            total_bytes: Some(4),
            resumed: false,
        })
    }

    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError> {
        let (hook, fail) = {
            let mut state = self.state.lock().unwrap();
            state.unpublish_calls.push(server_id.to_owned());
            (state.unpublish_hook.take(), state.fail_unpublish)
        };
        if let Some(hook) = hook {
            hook();
        }
        if fail {
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        Ok(())
    }
}

struct FlakySecretStore {
    values: Mutex<HashMap<String, String>>,
    fail_set: AtomicBool,
    fail_delete: AtomicBool,
}

impl FlakySecretStore {
    fn new() -> Self {
        Self {
            values: Mutex::new(HashMap::new()),
            fail_set: AtomicBool::new(false),
            fail_delete: AtomicBool::new(false),
        }
    }

    fn set_fail_set(&self, fail: bool) {
        self.fail_set.store(fail, Ordering::SeqCst);
    }

    fn set_fail_delete(&self, fail: bool) {
        self.fail_delete.store(fail, Ordering::SeqCst);
    }
}

impl SecretStore for FlakySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(SecretError::Unavailable("set failed".to_owned()));
        }
        self.values
            .lock()
            .unwrap()
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        if self.fail_delete.load(Ordering::SeqCst) {
            return Err(SecretError::Unavailable("delete failed".to_owned()));
        }
        self.values.lock().unwrap().remove(key);
        Ok(())
    }
}

#[test]
fn session_token_persists_through_secret_store_and_clears() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    assert_eq!(session.token(), None);
    assert!(!session.status().signed_in);

    let status = session.remember("token_secret_value");
    assert!(status.signed_in);
    assert!(status.remembered);
    assert!(!status.persistence_failed);
    assert!(!status.cannot_be_remembered());
    assert_eq!(status.notice(), None);
    assert_eq!(session.token().as_deref(), Some("token_secret_value"));
    assert_eq!(
        backend.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
        Some("token_secret_value")
    );

    let reopened = CommunitySession::new(backend.clone());
    assert_eq!(reopened.token().as_deref(), Some("token_secret_value"));
    assert!(reopened.status().remembered);

    let cleared = reopened.clear();
    assert!(!cleared.signed_in);
    assert!(!cleared.remembered);
    assert!(!cleared.persistence_failed);
    assert_eq!(cleared.notice(), None);
    assert_eq!(reopened.token(), None);
    assert_eq!(backend.get(ACCOUNT_SESSION_TOKEN).unwrap(), None);
}

#[test]
fn unavailable_secret_store_keeps_session_in_memory_with_notice_and_no_leak() {
    let backend = Arc::new(MemorySecretStore::failing());
    let session = CommunitySession::new(backend.clone());
    let token = "token_memory_only_12345";

    let status = session.remember(token);

    assert!(status.signed_in);
    assert!(!status.remembered);
    assert!(status.persistence_failed);
    assert!(status.cannot_be_remembered());
    assert_eq!(status.notice(), Some(SESSION_NOT_REMEMBERED_NOTICE));
    assert_eq!(session.token().as_deref(), Some(token));
    assert_eq!(backend.get(ACCOUNT_SESSION_TOKEN).unwrap(), None);
    assert!(!format!("{session:?}").contains(token));
    assert!(!format!("{status:?}").contains(token));

    let mut settings = Settings {
        account_email: "driver@example.com".to_owned(),
        ..Settings::default()
    };
    settings.analytics_prompt_shown = true;
    let root = temp_root("leak");
    let path = root.join("settings.json");
    settings.save(&path).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains(token));
    assert!(!saved.contains(ACCOUNT_SESSION_TOKEN));
}

#[test]
fn failed_delete_after_remember_surfaces_state_and_retry_removes_token() {
    let backend = Arc::new(FlakySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    let saved = session.remember("token_secret_value");
    assert!(saved.remembered);
    assert!(!saved.persistence_failed);

    backend.set_fail_delete(true);
    let cleared = session.clear();

    assert!(!cleared.signed_in);
    assert!(!cleared.remembered);
    assert!(cleared.persistence_failed);
    assert_eq!(cleared.notice(), Some(SESSION_REMOVE_FAILED_NOTICE));
    assert_eq!(
        backend.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
        Some("token_secret_value")
    );
    assert_eq!(
        CommunitySession::new(backend.clone()).token().as_deref(),
        Some("token_secret_value")
    );

    let still_failing = session.retry_persistence();
    assert!(still_failing.persistence_failed);
    assert_eq!(still_failing.notice(), Some(SESSION_REMOVE_FAILED_NOTICE));

    backend.set_fail_delete(false);
    let retried = session.retry_persistence();
    assert!(!retried.persistence_failed);
    assert_eq!(retried.notice(), None);
    assert_eq!(backend.get(ACCOUNT_SESSION_TOKEN).unwrap(), None);
    assert_eq!(CommunitySession::new(backend.clone()).token(), None);
}

#[test]
fn failed_overwrite_keeps_new_token_in_memory_and_retry_persists_it() {
    let backend = Arc::new(FlakySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    assert!(session.remember("old_token_value").remembered);

    backend.set_fail_set(true);
    let status = session.remember("new_token_value");

    assert!(status.signed_in);
    assert!(!status.remembered);
    assert!(status.persistence_failed);
    assert_eq!(status.notice(), Some(SESSION_NOT_REMEMBERED_NOTICE));
    assert_eq!(session.token().as_deref(), Some("new_token_value"));
    assert_eq!(
        backend.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
        Some("old_token_value")
    );

    let still_failing = session.retry_persistence();
    assert!(still_failing.persistence_failed);
    assert!(!still_failing.remembered);

    backend.set_fail_set(false);
    let retried = session.retry_persistence();
    assert!(retried.remembered);
    assert!(!retried.persistence_failed);
    assert_eq!(retried.notice(), None);
    assert_eq!(
        backend.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
        Some("new_token_value")
    );
    assert_eq!(
        CommunitySession::new(backend.clone()).token().as_deref(),
        Some("new_token_value")
    );
}

#[test]
fn fetched_lap_imports_read_only_and_is_excluded_from_archive() {
    let root = temp_root("fetch");
    let store = LapStore::new(&root);
    let id = "lap-fetched-1";
    let api = FakeApi::new(Some(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: telemetry(),
    }));

    let report =
        fetch_lap_to_library(&api, &store, "https://lapcraft.jlai.ca/l/lap-fetched-1").unwrap();
    assert!(!report.already_present);
    assert_eq!(report.id, id);
    assert_eq!(api.fetch_calls(), vec![id]);
    let loaded = store.load(id).unwrap();
    assert_eq!(loaded.origin, LapOrigin::Fetched);
    assert_eq!(
        loaded
            .published
            .as_ref()
            .map(|reference| reference.id.as_str()),
        Some(id)
    );
    assert!(matches!(
        store.update_metadata(id, |lap| lap.track_label = "Edited".to_owned()),
        Err(LapError::ReadOnly)
    ));

    let again = fetch_lap_to_library(&api, &store, id).unwrap();
    assert!(again.already_present);
    assert_eq!(again.record, None);
    assert_eq!(api.fetch_calls(), vec![id]);

    let invalid = fetch_lap_to_library(&api, &store, "../../etc/passwd").unwrap_err();
    assert_eq!(invalid.code(), Some("invalid_request"));
    assert_eq!(api.fetch_calls(), vec![id]);

    let (archive, export) =
        export_archive(&root, &[id.to_owned()], "2026-12-11T20:00:00Z", None).unwrap();
    assert_eq!(export.laps, 0);
    assert!(!archive.is_empty());
    assert!(!String::from_utf8_lossy(&archive).contains(id));
}

#[test]
fn fetched_lap_rejects_a_mismatched_server_id_without_writing() {
    let root = temp_root("fetch-mismatch");
    let store = LapStore::new(&root);
    let api = FakeApi::new(Some(FetchedLap {
        id: "lap-other".to_owned(),
        record: fetched_record("lap-other"),
        telemetry: telemetry(),
    }));

    let error = fetch_lap_to_library(&api, &store, "lap-fetched-1").unwrap_err();

    assert!(matches!(error, CommunityError::Failed(_)));
    assert_eq!(api.fetch_calls(), vec!["lap-fetched-1"]);
    assert!(!store.has_lap("lap-fetched-1"));
    assert!(!store.has_lap("lap-other"));
}

#[test]
fn fetched_lap_never_replaces_a_captured_or_existing_lap() {
    let root = temp_root("fetch-collision");
    let store = LapStore::new(&root);
    let id = "lap-fetched-1";
    store
        .save(id, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    let api = FakeApi::new(Some(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: telemetry(),
    }));

    let report = fetch_lap_to_library(&api, &store, id).unwrap();

    assert!(report.already_present);
    assert!(api.fetch_calls().is_empty());
    let loaded = store.load(id).unwrap();
    assert_eq!(loaded.origin, LapOrigin::Captured);
    assert_eq!(loaded.lap_time_ms, 90_000);
}

#[test]
fn fetched_replay_download_stages_atomically_and_refuses_captured_laps() {
    let root = temp_root("fetch-replay");
    let store = LapStore::new(&root);
    let id = "lap-fetched-1";
    let api = FakeApi::new(Some(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: telemetry(),
    }));
    fetch_lap_to_library(&api, &store, id).unwrap();
    assert_eq!(
        fetched_replay_staging_path(&store, id).unwrap(),
        root.join("laps/lap-fetched-1/replay.mp4.tmp")
    );

    let mut progress = Vec::new();
    let written = fetch_clip(
        &api,
        &store,
        id,
        Some("acct-a"),
        false,
        &mut |done, total| {
            progress.push((done, total));
        },
    )
    .unwrap();
    assert_eq!(written, 4);
    assert_eq!(progress, vec![(4, 4)]);
    assert_eq!(
        fs::read(root.join("laps/lap-fetched-1/replay.mp4")).unwrap(),
        b"clip"
    );
    assert!(!root.join("laps/lap-fetched-1/replay.mp4.tmp").exists());
    assert!(store.summary(id).unwrap().has_replay);

    api.set_fail_download(true);
    let failed = fetch_clip(&api, &store, id, Some("acct-a"), false, &mut |_, _| {}).unwrap_err();
    assert_eq!(failed.code(), None);
    assert!(store.has_lap(id));
    assert_eq!(
        fs::read(root.join("laps/lap-fetched-1/replay.mp4")).unwrap(),
        b"clip"
    );

    let captured = "lap-captured";
    store
        .save(captured, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    let refused = fetch_clip(
        &api,
        &store,
        captured,
        Some("acct-a"),
        false,
        &mut |_, _| {},
    )
    .unwrap_err();
    assert_eq!(refused.code(), Some("conflict"));
    assert_eq!(api.download_calls(), vec![id, id]);
}

#[test]
fn fetched_failed_download_leaves_no_replay_and_lap_locked() {
    let root = temp_root("fetch-fail");
    let store = LapStore::new(&root);
    let id = "lap-fetched-1";
    let api = FakeApi::new(Some(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: telemetry(),
    }));
    fetch_lap_to_library(&api, &store, id).unwrap();
    api.set_fail_download(true);

    let error = fetch_clip(&api, &store, id, Some("acct-a"), false, &mut |_, _| {}).unwrap_err();
    assert!(matches!(error, CommunityError::Unavailable(_)));
    assert!(store.has_lap(id));
    assert!(!root.join("laps/lap-fetched-1/replay.mp4").exists());
    assert!(!store.summary(id).unwrap().has_replay);
}

#[test]
fn unpublish_deletes_on_server_retires_id_and_local_remove_is_separate() {
    let root = temp_root("unpublish");
    let store = LapStore::new(&root);
    let session = signed_in_session("acct-a");
    let lap_id = "lap-own";
    let server_id = "lap-server-one";
    store
        .save(lap_id, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    store
        .record_published(lap_id, "acct-a", server_id, Some("2026-12-12T00:00:00Z"))
        .unwrap();
    let api = FakeApi::new(None);

    api.set_fail_unpublish(true);
    assert!(unpublish_lap(&api, &store, &session, lap_id, "acct-a").is_err());
    assert_eq!(store.load(lap_id).unwrap().published.unwrap().id, server_id);
    assert!(!store.is_published_id_retired(server_id));

    api.set_fail_unpublish(false);
    let report = unpublish_lap(&api, &store, &session, lap_id, "acct-a").unwrap();
    assert_eq!(report.id, server_id);
    assert_eq!(api.unpublish_calls(), vec![server_id, server_id]);
    assert!(store.load(lap_id).unwrap().published.is_none());
    assert!(store.is_published_id_retired(server_id));
    assert_eq!(
        store
            .record_published(lap_id, "acct-a", server_id, None)
            .unwrap_err()
            .denial(),
        Some(PublishedDenial::PublishedIdRetired)
    );

    let fetched_id = "lap-fetched-1";
    let fetched_api = FakeApi::new(Some(FetchedLap {
        id: fetched_id.to_owned(),
        record: fetched_record(fetched_id),
        telemetry: telemetry(),
    }));
    fetch_lap_to_library(&fetched_api, &store, fetched_id).unwrap();
    let refused = unpublish_lap(&api, &store, &session, fetched_id, "acct-a").unwrap_err();
    assert_eq!(refused.code(), Some("forbidden"));
    assert_eq!(api.unpublish_calls(), vec![server_id, server_id]);

    assert!(local_remove_lap(&store, fetched_id));
    assert!(!store.has_lap(fetched_id));
    assert!(store.has_lap(lap_id));
    assert!(local_remove_lap(&store, lap_id));
    assert!(!store.has_lap(lap_id));
}

#[test]
fn session_stores_account_id_beside_token_and_clears_both() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    assert_eq!(session.account_id(), None);
    session.remember("token_secret_value");
    session.save_account_id("account-1");
    assert_eq!(session.account_id().as_deref(), Some("account-1"));
    assert_eq!(
        backend.get(ACCOUNT_ID_KEY).unwrap().as_deref(),
        Some("account-1")
    );

    let reopened = CommunitySession::new(backend.clone());
    assert_eq!(reopened.token().as_deref(), Some("token_secret_value"));
    assert_eq!(reopened.account_id().as_deref(), Some("account-1"));

    reopened.remember("token_two");
    assert_eq!(reopened.account_id(), None);
    assert_eq!(backend.get(ACCOUNT_ID_KEY).unwrap(), None);

    reopened.save_account_id("account-2");
    reopened.clear();
    assert_eq!(reopened.account_id(), None);
    assert_eq!(backend.get(ACCOUNT_ID_KEY).unwrap(), None);
}

#[test]
fn resolve_account_id_returns_stored_id_without_calling_me() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend);
    session.remember("token");
    session.save_account_id("account-1");
    let api = FakeApi::new(None);

    assert_eq!(
        resolve_account_id(&api, &session),
        AccountIdentity::Resolved("account-1".to_owned())
    );
    assert_eq!(api.me_calls(), 0);
}

#[test]
fn resolve_account_id_backfills_missing_id_and_persists_it() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    session.remember("token");
    let api = FakeApi::new(None);
    api.set_me_result(Ok(AccountProfile {
        id: "account-1".to_owned(),
        email: "driver@example.com".to_owned(),
        psn: None,
    }));

    assert_eq!(
        resolve_account_id(&api, &session),
        AccountIdentity::Resolved("account-1".to_owned())
    );
    assert_eq!(session.account_id().as_deref(), Some("account-1"));
    assert_eq!(
        backend.get(ACCOUNT_ID_KEY).unwrap().as_deref(),
        Some("account-1")
    );
    assert_eq!(api.me_calls(), 1);
}

#[test]
fn resolve_account_id_clears_unauthorized_and_surfaces_unavailable() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    session.remember("token");
    let api = FakeApi::new(None);
    api.set_me_result(Err(CommunityError::Unauthorized));
    assert_eq!(
        resolve_account_id(&api, &session),
        AccountIdentity::SignedOut
    );
    assert_eq!(session.token(), None);
    assert_eq!(session.account_id(), None);

    let session = CommunitySession::new(backend.clone());
    session.remember("token");
    api.set_me_result(Err(CommunityError::Unavailable(
        "Could not reach the community.".to_owned(),
    )));
    assert_eq!(
        resolve_account_id(&api, &session),
        AccountIdentity::Unavailable("Could not reach the community.".to_owned())
    );
    assert_eq!(session.token().as_deref(), Some("token"));
    assert_eq!(session.account_id(), None);
}

#[test]
fn resolve_account_id_is_signed_out_without_a_token() {
    let backend = Arc::new(MemorySecretStore::new());
    let session = CommunitySession::new(backend);
    let api = FakeApi::new(None);
    assert_eq!(
        resolve_account_id(&api, &session),
        AccountIdentity::SignedOut
    );
    assert_eq!(api.me_calls(), 0);
}

#[test]
fn reconcile_updates_active_refs_and_binds_legacy_refs_only_from_own_list() {
    let root = temp_root("reconcile");
    let store = LapStore::new(&root);
    let make = |id: &str, published: PublishedRef, origin: LapOrigin| {
        let mut record = LapRecord::new("2026-12-11T20:00:00Z", 90_000);
        record.origin = origin;
        record.published = Some(published);
        store.save(id, &record).unwrap();
    };
    make(
        "active",
        PublishedRef {
            id: "server-active".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        },
        LapOrigin::Captured,
    );
    make(
        "missing",
        PublishedRef {
            id: "server-missing".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        },
        LapOrigin::Captured,
    );
    make(
        "legacy",
        PublishedRef {
            id: "server-legacy".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: None,
        },
        LapOrigin::Captured,
    );
    make(
        "legacy-absent",
        PublishedRef {
            id: "server-absent".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: None,
        },
        LapOrigin::Captured,
    );
    make(
        "other",
        PublishedRef {
            id: "server-other".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: Some("acct-b".to_owned()),
        },
        LapOrigin::Captured,
    );
    make(
        "fetched",
        PublishedRef {
            id: "server-fetched".to_owned(),
            published_at: Some("2026-12-11T20:00:00Z".to_owned()),
            account_id: None,
        },
        LapOrigin::Fetched,
    );

    let rows = vec![
        board_lap("server-active", "2026-12-11T21:00:00Z"),
        board_lap("server-legacy", "2026-12-11T21:00:00Z"),
        board_lap("server-other", "2026-12-11T21:00:00Z"),
        board_lap("server-fetched", "2026-12-11T21:00:00Z"),
    ];
    reconcile_published_refs(&store, "acct-a", &rows);

    let active = store.load("active").unwrap().published.unwrap();
    assert_eq!(active.published_at.as_deref(), Some("2026-12-11T21:00:00Z"));
    assert_eq!(active.account_id.as_deref(), Some("acct-a"));
    assert_eq!(
        store
            .load("missing")
            .unwrap()
            .published
            .unwrap()
            .published_at
            .as_deref(),
        Some("2026-12-11T20:00:00Z")
    );
    let legacy = store.load("legacy").unwrap().published.unwrap();
    assert_eq!(legacy.account_id.as_deref(), Some("acct-a"));
    assert_eq!(legacy.published_at.as_deref(), Some("2026-12-11T21:00:00Z"));
    assert_eq!(
        store
            .load("legacy-absent")
            .unwrap()
            .published
            .unwrap()
            .account_id,
        None
    );
    assert_eq!(
        store
            .load("other")
            .unwrap()
            .published
            .unwrap()
            .account_id
            .as_deref(),
        Some("acct-b")
    );
    assert_eq!(
        store
            .load("other")
            .unwrap()
            .published
            .unwrap()
            .published_at
            .as_deref(),
        Some("2026-12-11T20:00:00Z")
    );
    assert_eq!(
        store.load("fetched").unwrap().published.unwrap().account_id,
        None
    );
}

#[test]
fn restore_own_lap_writes_captured_lap_and_is_idempotent() {
    let root = temp_root("restore");
    let store = LapStore::new(&root);
    let session = signed_in_session("acct-a");
    let api = FakeApi::new(Some(FetchedLap {
        id: "server-1".to_owned(),
        record: fetched_record("server-1"),
        telemetry: telemetry(),
    }));

    let local = restore_own_lap(&api, &store, &session, "server-1", "acct-a").unwrap();
    assert_eq!(local, "server-1");
    assert_eq!(api.fetch_calls(), vec!["server-1"]);
    let record = store.load("server-1").unwrap();
    assert_eq!(record.origin, LapOrigin::Captured);
    assert_eq!(record.schema_version, 4);
    assert_eq!(
        record.published.as_ref().unwrap().account_id.as_deref(),
        Some("acct-a")
    );
    assert_eq!(
        record.published.as_ref().unwrap().published_at.as_deref(),
        Some("2026-12-12T00:00:00Z")
    );
    assert!(store.read_samples("server-1").is_ok());
    let summary = store.summaries(Some("acct-a")).single_one();
    assert!(summary.published_state.is_published_here());

    let mut edited = store.load("server-1").unwrap();
    edited.track_label = "Edited locally".to_owned();
    store.save("server-1", &edited).unwrap();
    let again = restore_own_lap(&api, &store, &session, "server-1", "acct-a").unwrap();
    assert_eq!(again, "server-1");
    assert_eq!(api.fetch_calls(), vec!["server-1"]);
    assert_eq!(
        store.load("server-1").unwrap().track_label,
        "Edited locally"
    );
}

#[test]
fn restore_own_lap_opens_existing_local_copy_without_fetching() {
    let root = temp_root("restore-local");
    let store = LapStore::new(&root);
    let session = signed_in_session("acct-a");
    let mut record = LapRecord::new("2026-12-11T20:00:00Z", 90_000);
    record.published = Some(PublishedRef {
        id: "server-1".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        account_id: Some("acct-a".to_owned()),
    });
    store.save("local-9", &record).unwrap();
    let api = FakeApi::new(Some(FetchedLap {
        id: "server-1".to_owned(),
        record: fetched_record("server-1"),
        telemetry: telemetry(),
    }));

    let local = restore_own_lap(&api, &store, &session, "server-1", "acct-a").unwrap();
    assert_eq!(local, "local-9");
    assert!(api.fetch_calls().is_empty());
    assert!(!store.has_lap("server-1"));
}

#[test]
fn restore_own_lap_rechecks_local_copy_created_during_fetch() {
    let root = temp_root("restore-race");
    let store = LapStore::new(&root);
    let session = signed_in_session("acct-a");
    let mut record = LapRecord::new("2026-12-11T20:00:00Z", 90_000);
    record.published = Some(PublishedRef {
        id: "server-1".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        account_id: Some("acct-a".to_owned()),
    });
    let hook_root = root.clone();
    let api = FakeApi::new(Some(FetchedLap {
        id: "server-1".to_owned(),
        record: fetched_record("server-1"),
        telemetry: telemetry(),
    }));
    api.set_fetch_hook(move || {
        LapStore::new(&hook_root)
            .save("local-race", &record)
            .unwrap();
    });

    let local = restore_own_lap(&api, &store, &session, "server-1", "acct-a").unwrap();
    assert_eq!(local, "local-race");
    assert_eq!(api.fetch_calls(), vec!["server-1"]);
    assert!(store.has_lap("local-race"));
    assert!(!store.has_lap("server-1"));
}

#[test]
fn restore_own_lap_refused_fetch_writes_nothing() {
    let root = temp_root("restore-refused");
    let store = LapStore::new(&root);
    let session = signed_in_session("acct-a");
    let api = FakeApi::new(None);
    let error = restore_own_lap(&api, &store, &session, "server-1", "acct-a").unwrap_err();
    assert_eq!(error, CommunityError::NotFound);
    assert!(store.summaries(None).is_empty());
}

#[test]
fn fetch_clip_requires_published_capability() {
    let root = temp_root("fetch-clip");
    let store = LapStore::new(&root);
    let api = FakeApi::new(None);
    store
        .fetch_lap("fetched-1", &fetched_record("fetched-1"), &telemetry())
        .unwrap();
    let mut own = LapRecord::new("2026-12-11T20:00:00Z", 90_000);
    own.published = Some(PublishedRef {
        id: "server-7".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        account_id: Some("acct-a".to_owned()),
    });
    store.save("own-1", &own).unwrap();
    let mut other = own.clone();
    other.published = Some(PublishedRef {
        id: "server-8".to_owned(),
        published_at: None,
        account_id: Some("acct-b".to_owned()),
    });
    store.save("other-1", &other).unwrap();
    let mut legacy = own.clone();
    legacy.published = Some(PublishedRef {
        id: "server-9".to_owned(),
        published_at: None,
        account_id: None,
    });
    store.save("legacy-1", &legacy).unwrap();
    store
        .save(
            "unpublished-1",
            &LapRecord::new("2026-12-11T20:00:00Z", 90_000),
        )
        .unwrap();

    assert_eq!(
        fetch_clip(
            &api,
            &store,
            "fetched-1",
            Some("acct-a"),
            false,
            &mut |_, _| {}
        )
        .unwrap(),
        4
    );
    assert_eq!(
        fetch_clip(&api, &store, "own-1", Some("acct-a"), false, &mut |_, _| {}).unwrap(),
        4
    );
    assert!(store.lap_dir("own-1").unwrap().join("replay.mp4").is_file());
    assert_eq!(
        api.download_calls(),
        vec!["fetched-1".to_owned(), "server-7".to_owned()]
    );
    for (id, account) in [
        ("other-1", Some("acct-a")),
        ("legacy-1", Some("acct-a")),
        ("own-1", Some("acct-b")),
        ("own-1", None),
        ("fetched-1", None),
    ] {
        let error = fetch_clip(&api, &store, id, account, false, &mut |_, _| {})
            .err()
            .unwrap();
        assert_eq!(error.code(), Some("forbidden"));
    }
    let unpublished = fetch_clip(
        &api,
        &store,
        "unpublished-1",
        Some("acct-a"),
        false,
        &mut |_, _| {},
    )
    .unwrap_err();
    assert_eq!(unpublished.code(), Some("conflict"));
}

#[test]
fn restore_and_unpublish_require_matching_account_and_active_session() {
    let root = temp_root("session-check");
    let store = LapStore::new(&root);
    let lap_id = "lap-own";
    let server_id = "server-own";
    store
        .save(lap_id, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    store
        .record_published(lap_id, "acct-a", server_id, Some("2026-12-12T00:00:00Z"))
        .unwrap();
    let api = FakeApi::new(Some(FetchedLap {
        id: "server-1".to_owned(),
        record: fetched_record("server-1"),
        telemetry: telemetry(),
    }));
    let cleared = cleared_session();
    let other = signed_in_session("acct-b");

    for session in [&cleared, &other] {
        let error = unpublish_lap(&api, &store, session, lap_id, "acct-a").unwrap_err();
        assert_eq!(error.code(), Some("forbidden"));
        assert_eq!(store.load(lap_id).unwrap().published.unwrap().id, server_id);
        let error = restore_own_lap(&api, &store, session, "server-1", "acct-a").unwrap_err();
        assert_eq!(error.code(), Some("forbidden"));
    }
    assert!(api.unpublish_calls().is_empty());
    assert!(api.fetch_calls().is_empty());
    assert!(!store.has_lap("server-1"));

    let owner = signed_in_session("acct-a");
    let fetched_id = "lap-fetched-1";
    store
        .fetch_lap(fetched_id, &fetched_record(fetched_id), &telemetry())
        .unwrap();
    let refused = unpublish_lap(&api, &store, &owner, fetched_id, "acct-a").unwrap_err();
    assert_eq!(refused.code(), Some("forbidden"));
    let other_lap = "lap-other";
    store
        .save(other_lap, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    store
        .record_published(other_lap, "acct-b", "server-other", None)
        .unwrap();
    let refused = unpublish_lap(&api, &store, &owner, other_lap, "acct-a").unwrap_err();
    assert_eq!(refused.code(), Some("forbidden"));
    assert!(api.unpublish_calls().is_empty());
}

#[test]
fn account_switch_during_unpublish_and_restore_leaves_local_state_untouched() {
    let root = temp_root("switch-in-flight");
    let store = LapStore::new(&root);
    let lap_id = "lap-own";
    let server_id = "server-own";
    store
        .save(lap_id, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    store
        .record_published(lap_id, "acct-a", server_id, Some("2026-12-12T00:00:00Z"))
        .unwrap();
    let api = FakeApi::new(Some(FetchedLap {
        id: "server-1".to_owned(),
        record: fetched_record("server-1"),
        telemetry: telemetry(),
    }));
    let session = signed_in_session("acct-a");
    let switch_session = session.clone();
    api.set_unpublish_hook(move || {
        switch_session.clear();
        switch_session.remember("token-b");
        switch_session.save_account_id("acct-b");
    });
    let error = unpublish_lap(&api, &store, &session, lap_id, "acct-a").unwrap_err();
    assert_eq!(error.code(), Some("forbidden"));
    assert_eq!(api.unpublish_calls(), vec![server_id]);
    assert_eq!(store.load(lap_id).unwrap().published.unwrap().id, server_id);
    assert!(!store.is_published_id_retired(server_id));

    let restore_session = signed_in_session("acct-a");
    let switch_restore = restore_session.clone();
    api.set_fetch_hook(move || {
        switch_restore.clear();
    });
    let error = restore_own_lap(&api, &store, &restore_session, "server-1", "acct-a").unwrap_err();
    assert_eq!(error.code(), Some("forbidden"));
    assert_eq!(api.fetch_calls(), vec!["server-1"]);
    assert!(!store.has_lap("server-1"));
}

trait SingleOne<T> {
    fn single_one(self) -> T;
}

impl<T> SingleOne<T> for Vec<T> {
    fn single_one(mut self) -> T {
        assert_eq!(self.len(), 1);
        self.remove(0)
    }
}

#[test]
fn remember_marks_failed_account_id_delete_and_invalidates_stale_key() {
    let backend = Arc::new(FlakySecretStore::new());
    let session = CommunitySession::new(backend.clone());
    assert!(session.remember("old_token").remembered);
    session.save_account_id("account-old");
    assert_eq!(
        backend.get(ACCOUNT_ID_KEY).unwrap().as_deref(),
        Some("account-old")
    );

    backend.set_fail_delete(true);
    let status = session.remember("new_token");
    assert!(status.signed_in);
    assert!(!status.remembered);
    assert!(status.persistence_failed);
    assert_eq!(status.notice(), Some(SESSION_NOT_REMEMBERED_NOTICE));
    assert_eq!(session.token().as_deref(), Some("new_token"));
    assert_eq!(session.account_id(), None);
    let stored = backend.get(ACCOUNT_ID_KEY).unwrap();
    assert!(stored.as_deref().is_none_or(str::is_empty));
    let reopened = CommunitySession::new(backend.clone());
    assert_eq!(reopened.account_id(), None);

    backend.set_fail_delete(false);
    let retried = session.retry_persistence();
    assert!(retried.remembered);
    assert!(!retried.persistence_failed);
    assert_eq!(backend.get(ACCOUNT_ID_KEY).unwrap(), None);
}
