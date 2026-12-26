use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use lapcraft_app::secrets::{
    ACCOUNT_SESSION_TOKEN, CommunitySession, MemorySecretStore, SESSION_NOT_REMEMBERED_NOTICE,
    SESSION_REMOVE_FAILED_NOTICE, SecretError, SecretStore,
};
use lapcraft_app::{
    download_fetched_replay, fetch_lap_to_library, fetched_replay_staging_path, local_remove_lap,
    unpublish_lap,
};
use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    CommunityApi, CommunityError, FetchedLap, LapMetadata, PublishedLap,
};
use lapcraft_domain::Sample;
use lapcraft_formats::{LapOrigin, LapRecord, PublishedRef, encode_telemetry};
use lapcraft_storage::{LapError, LapStore, Settings, export_archive};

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
        }),
    }
}

fn telemetry() -> Vec<u8> {
    encode_telemetry(&[Sample::test_sample(0, 1, 0)])
}

#[derive(Default)]
struct FakeState {
    fetched: Option<FetchedLap>,
    fetch_calls: Vec<String>,
    unpublish_calls: Vec<String>,
    download_calls: Vec<String>,
    fail_download: bool,
    fail_unpublish: bool,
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
        Err(CommunityError::Failed("not used".to_owned()))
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
        let mut state = self.state.lock().unwrap();
        state.fetch_calls.push(server_id.to_owned());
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
        let mut state = self.state.lock().unwrap();
        state.unpublish_calls.push(server_id.to_owned());
        if state.fail_unpublish {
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
    let written = download_fetched_replay(&api, &store, id, false, &mut |done, total| {
        progress.push((done, total));
    })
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
    let failed = download_fetched_replay(&api, &store, id, false, &mut |_, _| {}).unwrap_err();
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
    let refused =
        download_fetched_replay(&api, &store, captured, false, &mut |_, _| {}).unwrap_err();
    assert_eq!(refused.code(), Some("forbidden"));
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

    let error = download_fetched_replay(&api, &store, id, false, &mut |_, _| {}).unwrap_err();
    assert!(matches!(error, CommunityError::Unavailable(_)));
    assert!(store.has_lap(id));
    assert!(!root.join("laps/lap-fetched-1/replay.mp4").exists());
    assert!(!store.summary(id).unwrap().has_replay);
}

#[test]
fn unpublish_deletes_on_server_retires_id_and_local_remove_is_separate() {
    let root = temp_root("unpublish");
    let store = LapStore::new(&root);
    let lap_id = "lap-own";
    let server_id = "lap-server-one";
    store
        .save(lap_id, &LapRecord::new("2026-12-11T19:00:00Z", 90_000))
        .unwrap();
    store
        .mark_published(
            lap_id,
            Some(PublishedRef {
                id: server_id.to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            }),
        )
        .unwrap();
    let api = FakeApi::new(None);

    api.set_fail_unpublish(true);
    assert!(unpublish_lap(&api, &store, lap_id).is_err());
    assert_eq!(store.load(lap_id).unwrap().published.unwrap().id, server_id);
    assert!(!store.is_published_id_retired(server_id));

    api.set_fail_unpublish(false);
    let report = unpublish_lap(&api, &store, lap_id).unwrap();
    assert_eq!(report.id, server_id);
    assert_eq!(api.unpublish_calls(), vec![server_id, server_id]);
    assert!(store.load(lap_id).unwrap().published.is_none());
    assert!(store.is_published_id_retired(server_id));
    assert!(matches!(
        store.mark_published(
            lap_id,
            Some(PublishedRef {
                id: server_id.to_owned(),
                published_at: None,
            }),
        ),
        Err(LapError::PublishedIdRetired)
    ));

    let fetched_id = "lap-fetched-1";
    let fetched_api = FakeApi::new(Some(FetchedLap {
        id: fetched_id.to_owned(),
        record: fetched_record(fetched_id),
        telemetry: telemetry(),
    }));
    fetch_lap_to_library(&fetched_api, &store, fetched_id).unwrap();
    let refused = unpublish_lap(&api, &store, fetched_id).unwrap_err();
    assert_eq!(refused.code(), Some("forbidden"));
    assert_eq!(api.unpublish_calls(), vec![server_id, server_id]);

    assert!(local_remove_lap(&store, fetched_id));
    assert!(!store.has_lap(fetched_id));
    assert!(store.has_lap(lap_id));
    assert!(local_remove_lap(&store, lap_id));
    assert!(!store.has_lap(lap_id));
}
