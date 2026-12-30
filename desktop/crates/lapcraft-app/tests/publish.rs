use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lapcraft_app::secrets::{MemorySecretStore, SecretStore};
use lapcraft_app::{
    CommunitySession, PublishJob, PublishKind, PublishOrigin, PublishRuntime, PublishStage,
    PublishStatus, auto_publish_lap_eligible, auto_publish_replay_eligible,
};
use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    CommunityApi, CommunityError, LapMetadata, PublishedLap,
};
use lapcraft_domain::Sample;
use lapcraft_formats::{LapRecord, PublishedRef};
use lapcraft_storage::{AppPaths, LapStore, Settings};

static COUNTER: AtomicU32 = AtomicU32::new(0);

type Gate = (Arc<Mutex<bool>>, Arc<Condvar>);

fn gate() -> Gate {
    (Arc::new(Mutex::new(false)), Arc::new(Condvar::new()))
}

fn wait_gate(gate: &Gate) {
    let (lock, condvar) = gate;
    let mut released = lock.lock().unwrap();
    while !*released {
        released = condvar.wait(released).unwrap();
    }
}

fn release_gate(gate: &Gate) {
    let (lock, condvar) = gate;
    *lock.lock().unwrap() = true;
    condvar.notify_all();
}

fn temp_paths(name: &str) -> AppPaths {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "lapcraft-publish-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("config")).unwrap();
    fs::create_dir_all(root.join("cache")).unwrap();
    AppPaths {
        data_dir: root.join("data"),
        config_dir: root.join("config"),
        cache_dir: root.join("cache"),
    }
}

fn save_lap(
    paths: &AppPaths,
    id: &str,
    track_id: &str,
    driver: Option<&str>,
) -> (LapStore, LapRecord) {
    let store = LapStore::new(&paths.data_dir);
    let samples = vec![
        Sample::test_sample(0, 1, 0),
        Sample::test_sample(1_000_000_000, 2, 0),
    ];
    let mut record = LapRecord::new("2026-12-25T10:00:00Z", 1_000);
    record.track_id = track_id.to_owned();
    record.track_label = if track_id.is_empty() {
        "Unknown".to_owned()
    } else {
        "Suzuka Circuit".to_owned()
    };
    record.car_code = 3474;
    record.car_name = "Test Car".to_owned();
    record.driver_psn_id = driver.map(str::to_owned);
    record.start_tick_nanos = 0;
    record.end_tick_nanos = 1_000_000_000;
    store.save(id, &record).unwrap();
    store.write_samples(id, &samples).unwrap();
    (store, record)
}

fn set_published_ref(
    store: &LapStore,
    lap_id: &str,
    server_id: &str,
    account_id: Option<&str>,
    published_at: Option<&str>,
) {
    let mut record = store.load(lap_id).unwrap();
    record.published = Some(PublishedRef {
        id: server_id.to_owned(),
        published_at: published_at.map(str::to_owned),
        account_id: account_id.map(str::to_owned),
    });
    store.save(lap_id, &record).unwrap();
}

fn session(
    secrets: &Arc<MemorySecretStore>,
    token: &str,
    account_id: Option<&str>,
) -> Arc<CommunitySession> {
    secrets
        .set(lapcraft_app::ACCOUNT_SESSION_TOKEN, token)
        .unwrap();
    if let Some(account_id) = account_id {
        secrets
            .set(lapcraft_app::ACCOUNT_ID_KEY, account_id)
            .unwrap();
    } else {
        let _ = secrets.delete(lapcraft_app::ACCOUNT_ID_KEY);
    }
    Arc::new(CommunitySession::new(secrets.clone()))
}

fn wait_until(label: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !ready() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(ready(), "timed out waiting for {label}");
}

struct FakeState {
    account_id: String,
    calls: Vec<String>,
    status_state: String,
    status_published_at: Option<String>,
    telemetry_conflict: bool,
    publish_conflict: bool,
    create_conflict: bool,
    publish_fail_always: bool,
    publish_gate: Option<Gate>,
    create_gate: Option<Gate>,
    part_gate: Option<(u32, Gate)>,
    fail_part_once: Option<u32>,
    failed_part: Option<u32>,
    fail_part_always: Option<u32>,
    part_bytes: u32,
    part_calls: Vec<(u32, u64, usize)>,
    complete_calls: Vec<u64>,
}

struct FakeApi {
    state: Mutex<FakeState>,
}

impl FakeApi {
    fn new(account_id: &str) -> Self {
        Self {
            state: Mutex::new(FakeState {
                account_id: account_id.to_owned(),
                calls: Vec::new(),
                status_state: "draft".to_owned(),
                status_published_at: None,
                telemetry_conflict: false,
                publish_conflict: false,
                create_conflict: false,
                publish_fail_always: false,
                publish_gate: None,
                create_gate: None,
                part_gate: None,
                fail_part_once: None,
                failed_part: None,
                fail_part_always: None,
                part_bytes: 4,
                part_calls: Vec::new(),
                complete_calls: Vec::new(),
            }),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn part_calls(&self) -> Vec<(u32, u64, usize)> {
        self.state.lock().unwrap().part_calls.clone()
    }

    fn complete_calls(&self) -> Vec<u64> {
        self.state.lock().unwrap().complete_calls.clone()
    }

    fn set_status(&self, state: &str, published_at: Option<&str>) {
        let mut inner = self.state.lock().unwrap();
        inner.status_state = state.to_owned();
        inner.status_published_at = published_at.map(str::to_owned);
    }

    fn set_telemetry_conflict(&self) {
        self.state.lock().unwrap().telemetry_conflict = true;
    }

    fn set_publish_conflict(&self) {
        self.state.lock().unwrap().publish_conflict = true;
    }

    fn set_publish_fail_always(&self, fail: Option<CommunityError>) {
        self.state.lock().unwrap().publish_fail_always = fail.is_some();
    }

    fn set_create_conflict(&self) {
        self.state.lock().unwrap().create_conflict = true;
    }

    fn set_publish_gate(&self, gate: Option<Gate>) {
        self.state.lock().unwrap().publish_gate = gate;
    }

    fn set_create_gate(&self, gate: Option<Gate>) {
        self.state.lock().unwrap().create_gate = gate;
    }

    fn set_part_gate(&self, gate: Option<(u32, Gate)>) {
        self.state.lock().unwrap().part_gate = gate;
    }

    fn set_fail_part_once(&self, part: Option<u32>) {
        self.state.lock().unwrap().fail_part_once = part;
    }

    fn set_fail_part_always(&self, part: Option<u32>) {
        self.state.lock().unwrap().fail_part_always = part;
    }
}

impl CommunityApi for FakeApi {
    fn request_code(&self, _email: &str) -> Result<(), CommunityError> {
        Ok(())
    }

    fn sign_in(&self, _email: &str, _code: &str) -> Result<String, CommunityError> {
        Ok("token".to_owned())
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        Ok(())
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        let mut inner = self.state.lock().unwrap();
        inner.calls.push("me".to_owned());
        Ok(AccountProfile {
            id: inner.account_id.clone(),
            email: "driver@example.com".to_owned(),
            psn: Some("owner_psn".to_owned()),
        })
    }

    fn set_psn(&self, _psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        self.me()
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        Ok(BTreeMap::new())
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        Ok(values.clone())
    }

    fn browse(&self, _query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        Ok(BoardPage {
            laps: Vec::new(),
            next: None,
        })
    }

    fn own_laps(&self, _cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        Ok(BoardPage {
            laps: Vec::new(),
            next: None,
        })
    }

    fn create_draft(&self, _record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        let gate = {
            let mut inner = self.state.lock().unwrap();
            inner.calls.push(format!("draft:{server_id}"));
            if inner.create_conflict {
                return Err(CommunityError::Refused {
                    code: "conflict".to_owned(),
                    reason: None,
                });
            }
            inner.create_gate.take()
        };
        if let Some(gate) = gate {
            wait_gate(&gate);
        }
        Ok(())
    }

    fn upload_telemetry(
        &self,
        _record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        let mut inner = self.state.lock().unwrap();
        inner
            .calls
            .push(format!("telemetry:{server_id}:{}", bytes.len()));
        if inner.telemetry_conflict {
            return Err(CommunityError::Refused {
                code: "conflict".to_owned(),
                reason: None,
            });
        }
        Ok(())
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        let (gate, conflict, fail) = {
            let mut inner = self.state.lock().unwrap();
            inner.calls.push(format!("publish:{server_id}"));
            (
                inner.publish_gate.take(),
                inner.publish_conflict,
                inner.publish_fail_always,
            )
        };
        if let Some(gate) = gate {
            wait_gate(&gate);
        }
        if fail {
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        if conflict {
            return Err(CommunityError::Refused {
                code: "conflict".to_owned(),
                reason: None,
            });
        }
        Ok(PublishedLap {
            id: server_id.to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        })
    }

    fn fetch_metadata(&self, server_id: &str) -> Result<LapMetadata, CommunityError> {
        let mut inner = self.state.lock().unwrap();
        inner.calls.push(format!("status:{server_id}"));
        Ok(LapMetadata {
            id: server_id.to_owned(),
            state: inner.status_state.clone(),
            check_status: "passed".to_owned(),
            check_reason: None,
            lap_time_ms: 1_000,
            span_ms: 1_000,
            sample_rate_hz: 60,
            track_id: "suzuka".to_owned(),
            track_label: "Suzuka Circuit".to_owned(),
            car_code: 3474,
            car_name: "Test Car".to_owned(),
            driver_psn_id: Some("owner_psn".to_owned()),
            driver_country: None,
            captured_at: "2026-12-25T10:00:00Z".to_owned(),
            tyre: None,
            tcs: None,
            brake_balance: None,
            event: None,
            telemetry: None,
            published_at: inner.status_published_at.clone(),
        })
    }

    fn fetch_telemetry(&self, _server_id: &str) -> Result<Vec<u8>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn begin_clip(&self, server_id: &str, _bytes: u64) -> Result<ClipTicket, CommunityError> {
        let mut inner = self.state.lock().unwrap();
        inner.calls.push(format!("begin_clip:{server_id}"));
        Ok(ClipTicket {
            upload_id: "upload-1".to_owned(),
            part_bytes: inner.part_bytes,
            max_bytes: 1024 * 1024,
        })
    }

    fn put_clip_part(
        &self,
        _server_id: &str,
        _upload_id: &str,
        part_number: u32,
        offset: u64,
        bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        let gate = {
            let mut inner = self.state.lock().unwrap();
            inner.part_calls.push((part_number, offset, bytes.len()));
            if inner.fail_part_always == Some(part_number) {
                return Err(CommunityError::Unavailable("offline".to_owned()));
            }
            if inner.fail_part_once == Some(part_number) && inner.failed_part != Some(part_number) {
                inner.failed_part = Some(part_number);
                return Err(CommunityError::Unavailable("offline".to_owned()));
            }
            match inner.part_gate.as_ref() {
                Some((blocked, gate)) if *blocked == part_number => {
                    Some((gate.0.clone(), gate.1.clone()))
                }
                _ => None,
            }
        };
        if let Some(gate) = gate {
            wait_gate(&gate);
        }
        Ok(ClipPart {
            part_number,
            etag: format!("etag-{part_number}"),
        })
    }

    fn complete_clip(
        &self,
        _server_id: &str,
        _upload_id: &str,
        _parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError> {
        let mut inner = self.state.lock().unwrap();
        inner.complete_calls.push(bytes);
        Ok(bytes)
    }

    fn download_clip(
        &self,
        _server_id: &str,
        _offset: u64,
        _sink: &mut dyn ClipSink,
        _on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn unpublish(&self, _server_id: &str) -> Result<(), CommunityError> {
        Ok(())
    }
}

#[test]
fn jobs_persist_before_network_and_resume_with_reserved_id() {
    let paths = temp_paths("restart");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api_one = Arc::new(FakeApi::new("acct-a"));
    let publish_gate = gate();
    api_one.set_publish_gate(Some((publish_gate.0.clone(), publish_gate.1.clone())));
    let runtime_one =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api_one.clone(), session.clone(), 0);
    let job = runtime_one.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("publish call", || {
        api_one
            .calls()
            .iter()
            .any(|call| call.starts_with("publish:"))
    });
    let reserved = api_one
        .calls()
        .into_iter()
        .find_map(|call| call.strip_prefix("draft:").map(str::to_owned))
        .unwrap();
    let stored = fs::read_to_string(paths.data_dir.join("publish-jobs.json")).unwrap();
    let persisted: Vec<PublishJob> = serde_json::from_str(&stored).unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].id, job.id);
    assert_eq!(persisted[0].status, PublishStatus::Running);
    assert_eq!(persisted[0].server_id.as_deref(), Some(reserved.as_str()));
    assert_eq!(persisted[0].account_id.as_deref(), Some("acct-a"));

    let api_two = Arc::new(FakeApi::new("acct-a"));
    let runtime_two =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api_two.clone(), session.clone(), 0);
    wait_until("resumed publish", || {
        runtime_two
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(
        api_two
            .calls()
            .into_iter()
            .find_map(|call| call.strip_prefix("draft:").map(str::to_owned))
            .as_deref(),
        Some(reserved.as_str())
    );
    assert_eq!(store.load("lap-1").unwrap().published.unwrap().id, reserved);
    release_gate(&publish_gate);
    wait_until("first runtime finishes", || !runtime_one.has_active());
}

#[test]
fn publish_and_telemetry_conflicts_check_server_state_before_continuing() {
    let paths = temp_paths("telemetry-conflict");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_status("stored", None);
    api.set_telemetry_conflict();
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("telemetry conflict recovery", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let finished = runtime.job(&job.id).unwrap();
    assert_eq!(finished.status, PublishStatus::Succeeded);
    assert_eq!(
        store.load("lap-1").unwrap().published.unwrap().id,
        finished.server_id.clone().unwrap()
    );
    let calls = api.calls();
    assert_eq!(
        calls[0],
        format!("draft:{}", finished.server_id.clone().unwrap())
    );
    assert!(calls[1].starts_with(&format!(
        "telemetry:{}:",
        finished.server_id.clone().unwrap()
    )));
    assert_eq!(
        calls[2],
        format!("status:{}", finished.server_id.clone().unwrap())
    );
    assert!(calls[3].starts_with("publish:"));

    let paths = temp_paths("publish-conflict");
    let (store, _) = save_lap(&paths, "lap-2", "suzuka", Some("owner_psn"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_status("published", Some("2026-12-12T00:00:00Z"));
    api.set_publish_conflict();
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-2", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("publish conflict recovery", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let finished = runtime.job(&job.id).unwrap();
    assert_eq!(finished.status, PublishStatus::Succeeded);
    assert_eq!(
        store.load("lap-2").unwrap().published.unwrap().id,
        finished.server_id.unwrap()
    );
    let calls = api.calls();
    assert!(calls.iter().any(|call| call.starts_with("status:")));

    let paths = temp_paths("draft-conflict");
    let (store, _) = save_lap(&paths, "lap-3", "suzuka", Some("owner_psn"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_create_conflict();
    api.set_status("draft", None);
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-3", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("draft conflict recovery", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let finished = runtime.job(&job.id).unwrap();
    assert_eq!(finished.status, PublishStatus::Succeeded);
    assert_eq!(
        store.load("lap-3").unwrap().published.unwrap().id,
        finished.server_id.unwrap()
    );
    let calls = api.calls();
    assert!(calls[0].starts_with("draft:"));
    assert!(calls[1].starts_with("status:"));
    assert!(calls[2].starts_with("telemetry:"));
}

#[test]
fn queued_job_fails_when_active_account_changed() {
    let paths = temp_paths("account-switch");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let seeded = vec![PublishJob {
        id: "job-switch".to_owned(),
        lap_id: "lap-1".to_owned(),
        origin: PublishOrigin::Manual,
        kind: PublishKind::Lap,
        status: PublishStatus::Running,
        stage: Some(PublishStage::PublishingLap),
        progress: None,
        message: None,
        server_id: Some("lap-reserved".to_owned()),
        account_id: Some("acct-a".to_owned()),
        created_at: 1,
        upload_state: None,
        replay_uploaded: false,
        upload_failed: false,
        lap_published: false,
        attempt: 0,
    }];
    fs::write(
        paths.data_dir.join("publish-jobs.json"),
        serde_json::to_string(&seeded).unwrap(),
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-b"));
    let api = Arc::new(FakeApi::new("acct-b"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    wait_until("account switch failure", || {
        runtime
            .job("job-switch")
            .is_some_and(|job| job.status == PublishStatus::Failed)
    });
    let job = runtime.job("job-switch").unwrap();
    assert_eq!(
        job.message.as_deref(),
        Some("Account changed. Publish again.")
    );
    assert_eq!(job.server_id.as_deref(), Some("lap-reserved"));
    assert!(!api.calls().iter().any(|call| call.starts_with("draft:")));
    assert!(store.load("lap-1").unwrap().published.is_none());
}

#[test]
fn turning_off_auto_publish_cancels_only_automatic_jobs() {
    let paths = temp_paths("cancel-auto");
    save_lap(&paths, "lap-auto", "suzuka", Some("owner_psn"));
    save_lap(&paths, "lap-manual", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let create_gate = gate();
    api.set_create_gate(Some((create_gate.0.clone(), create_gate.1.clone())));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let auto = runtime.enqueue("lap-auto", PublishOrigin::Auto, PublishKind::Lap);
    wait_until("auto job blocked", || {
        api.calls().iter().any(|call| call.starts_with("draft:"))
    });
    let manual = runtime.enqueue("lap-manual", PublishOrigin::Manual, PublishKind::Lap);
    runtime.cancel_auto();
    assert_eq!(
        runtime.job(&auto.id).unwrap().status,
        PublishStatus::Canceled
    );
    assert_eq!(
        runtime.job(&manual.id).unwrap().status,
        PublishStatus::Queued
    );
    release_gate(&create_gate);
    wait_until("manual job finishes", || {
        runtime
            .job(&manual.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(
        runtime.job(&auto.id).unwrap().status,
        PublishStatus::Canceled
    );
    let store = LapStore::new(&paths.data_dir);
    assert!(store.load("lap-auto").unwrap().published.is_none());
    assert!(store.load("lap-manual").unwrap().published.is_some());
}

#[test]
fn upload_progress_cancel_and_retry_resume_from_recorded_part() {
    let paths = temp_paths("upload-resume");
    let (store, _) = save_lap(&paths, "lap-up", "suzuka", Some("owner_psn"));
    store
        .record_published(
            "lap-up",
            "acct-a",
            "lap-server-up",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-up/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-up", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("second part blocks", || api.part_calls().len() == 2);
    let running = runtime.job(&job.id).unwrap();
    assert_eq!(running.status, PublishStatus::Running);
    assert_eq!(running.stage, Some(PublishStage::UploadingReplay));
    assert_eq!(running.progress, Some(33));
    runtime.request_cancel(&job.id);
    release_gate(&part_gate);
    wait_until("cancel worker stops", || !runtime.is_busy());
    let canceled = runtime.job(&job.id).unwrap();
    assert_eq!(canceled.status, PublishStatus::Canceled);
    assert_eq!(
        canceled.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    api.set_part_gate(None);
    let retried = runtime.retry("lap-up", Some(PublishKind::Replay)).unwrap();
    assert_eq!(retried.id, job.id);
    wait_until("retry succeeds", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(
        api.part_calls(),
        vec![(1, 0, 4), (2, 4, 4), (2, 4, 4), (3, 8, 4)]
    );
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn failed_upload_part_retries_from_resumed_part() {
    let paths = temp_paths("upload-retry");
    let (store, _) = save_lap(&paths, "lap-retry", "suzuka", Some("owner_psn"));
    store
        .record_published("lap-retry", "acct-a", "lap-server-retry", None)
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-retry/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_fail_part_once(Some(2));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-retry", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("upload retry succeeds", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(
        api.part_calls(),
        vec![(1, 0, 4), (2, 4, 4), (2, 4, 4), (3, 8, 4)]
    );
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn auto_publish_policy_queues_new_laps_and_published_replays_only() {
    let paths = temp_paths("auto-policy");
    let (store, record) = save_lap(&paths, "lap-new", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let mut settings = Settings::default();
    assert!(!settings.auto_publish);
    assert!(!settings.auto_publish_prompt_shown);
    assert!(!settings.auto_publish_prompt_pending);
    assert!(
        runtime
            .auto_publish_lap_saved(&settings, &store, Some("owner_psn"), "lap-new")
            .is_none()
    );
    settings.auto_publish = true;
    assert!(auto_publish_lap_eligible(
        &store,
        "lap-new",
        &record,
        "acct-a",
        Some("OWNER_PSN")
    ));
    assert!(!auto_publish_lap_eligible(
        &store,
        "lap-new",
        &record,
        "acct-a",
        Some("someone_else")
    ));
    let mut wrong = record.clone();
    wrong.driver_psn_id = Some("other".to_owned());
    assert!(!auto_publish_lap_eligible(
        &store,
        "lap-new",
        &wrong,
        "acct-a",
        Some("owner_psn")
    ));
    let (_, published_record) = save_lap(&paths, "lap-published", "suzuka", Some("owner_psn"));
    store
        .record_published("lap-published", "acct-a", "lap-1", None)
        .unwrap();
    assert!(!auto_publish_lap_eligible(
        &store,
        "lap-published",
        &published_record,
        "acct-a",
        Some("owner_psn")
    ));
    assert!(!auto_publish_lap_eligible(
        &store,
        "lap-published",
        &published_record,
        "acct-b",
        Some("owner_psn")
    ));
    let replay_job = runtime.auto_publish_replay_saved(&settings, &store, "lap-new");
    assert!(replay_job.is_none());
    let lap_job = runtime
        .auto_publish_lap_saved(&settings, &store, Some("owner_psn"), "lap-new")
        .unwrap();
    assert_eq!(lap_job.origin, PublishOrigin::Auto);
    wait_until("auto lap publishes", || {
        runtime
            .job(&lap_job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    fs::write(paths.data_dir.join("laps/lap-new/replay.mp4"), b"01234567").unwrap();
    let weak = LapStore::new(&paths.data_dir).load("lap-new").unwrap();
    assert!(auto_publish_replay_eligible(
        &store, "lap-new", &weak, "acct-a"
    ));
    assert!(!auto_publish_replay_eligible(
        &store, "lap-new", &weak, "acct-b"
    ));
    let replay_job = runtime
        .auto_publish_replay_saved(&settings, &store, "lap-new")
        .unwrap();
    assert_eq!(replay_job.kind, PublishKind::Replay);
    assert_eq!(replay_job.origin, PublishOrigin::Auto);
    wait_until("auto replay uploads", || {
        runtime
            .job(&replay_job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let server_id = store.active_published_id("lap-new", "acct-a").unwrap();
    store
        .complete_unpublish("lap-new", "acct-a", &server_id)
        .unwrap();
    assert!(!auto_publish_replay_eligible(
        &store, "lap-new", &weak, "acct-a"
    ));
}

#[test]
fn successful_manual_publish_exposes_prompt_without_writing_settings() {
    let paths = temp_paths("prompt-once");
    save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api, session.clone(), 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("manual publish", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let settings_path = paths.config_dir.join("settings.json");
    assert!(!settings_path.exists());
    let saved = Settings::load(&settings_path);
    assert!(!saved.auto_publish_prompt_pending);
    assert!(runtime.auto_publish_prompt_pending());
    assert!(runtime.take_auto_publish_prompt());
    assert!(!runtime.auto_publish_prompt_pending());
    assert!(!runtime.take_auto_publish_prompt());

    save_lap(&paths, "lap-2", "suzuka", Some("owner_psn"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api, session, 0);
    let job = runtime.enqueue("lap-2", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("second manual publish", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert!(runtime.auto_publish_prompt_pending());
    assert!(!settings_path.exists());
    assert!(runtime.take_auto_publish_prompt());
}

#[test]
fn permanent_replay_upload_failure_fails_job_and_retry_succeeds() {
    let paths = temp_paths("permanent-upload-fail");
    let (store, _) = save_lap(&paths, "lap-up", "suzuka", Some("owner_psn"));
    store
        .record_published(
            "lap-up",
            "acct-a",
            "lap-server-up",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-up/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_fail_part_always(Some(1));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-up", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("permanent upload failure", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let failed = runtime.job(&job.id).unwrap();
    assert_eq!(failed.status, PublishStatus::Failed);
    assert!(failed.upload_failed);
    assert!(!failed.replay_uploaded);
    assert_eq!(
        failed.upload_state.as_ref().map(|state| state.offset),
        Some(0)
    );
    assert_eq!(api.part_calls().len(), 3);
    assert!(api.complete_calls().is_empty());
    api.set_fail_part_always(None);
    let retried = runtime.retry("lap-up", Some(PublishKind::Replay)).unwrap();
    assert_eq!(retried.id, job.id);
    assert_eq!(retried.account_id.as_deref(), Some("acct-a"));
    wait_until("retry upload succeeds", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job(&job.id).unwrap();
    assert!(finished.replay_uploaded);
    assert!(!finished.upload_failed);
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn retry_accepts_succeeded_lap_with_failed_replay_upload() {
    let paths = temp_paths("lap-upload-failed-retry");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_fail_part_always(Some(2));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("lap published without replay", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let failed = runtime.job(&job.id).unwrap();
    assert_eq!(failed.status, PublishStatus::Succeeded);
    assert!(failed.upload_failed);
    assert!(!failed.replay_uploaded);
    assert_eq!(
        failed.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    let reserved = failed.server_id.clone().unwrap();
    assert_eq!(failed.account_id.as_deref(), Some("acct-a"));
    assert_eq!(store.load("lap-1").unwrap().published.unwrap().id, reserved);
    api.set_fail_part_always(None);
    let retried = runtime.retry("lap-1", Some(PublishKind::Lap)).unwrap();
    assert_eq!(retried.id, job.id);
    assert_eq!(retried.server_id.as_deref(), Some(reserved.as_str()));
    assert_eq!(retried.account_id.as_deref(), Some("acct-a"));
    wait_until("retry uploads replay", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job(&job.id).unwrap();
    assert!(finished.replay_uploaded);
    assert!(!finished.upload_failed);
    assert_eq!(finished.server_id.as_deref(), Some(reserved.as_str()));
    assert_eq!(api.complete_calls(), vec![12]);
    let drafts = api
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("draft:"))
        .count();
    assert_eq!(drafts, 1);
}

#[test]
fn forget_server_id_clears_completed_jobs_and_stale_upload_state() {
    let paths = temp_paths("forget-republish");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_fail_part_always(Some(2));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let old = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("first publish fails upload", || {
        runtime.job(&old.id).is_some_and(|job| !job.active())
    });
    let old_server = runtime.job(&old.id).unwrap().server_id.unwrap();
    assert!(runtime.job(&old.id).unwrap().upload_state.is_some());
    let calls_before = api.part_calls().len();
    store
        .complete_unpublish("lap-1", "acct-a", &old_server)
        .unwrap();
    runtime.cancel_for_lap("lap-1");
    runtime.forget_server_id("lap-1");
    assert!(runtime.job(&old.id).is_none());
    assert!(runtime.jobs().iter().all(|job| job.lap_id != "lap-1"));
    api.set_fail_part_always(None);
    let new_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    assert_ne!(new_job.id, old.id);
    let new_server = new_job.server_id.clone().unwrap();
    assert_ne!(new_server, old_server);
    assert!(new_job.upload_state.is_none());
    assert!(!new_job.upload_failed);
    wait_until("republish uploads replay", || {
        runtime.job(&new_job.id).is_some_and(|job| !job.active())
    });
    let finished = runtime.job(&new_job.id).unwrap();
    assert_eq!(finished.status, PublishStatus::Succeeded);
    assert!(finished.replay_uploaded);
    assert_eq!(finished.server_id.as_deref(), Some(new_server.as_str()));
    assert_eq!(
        store.load("lap-1").unwrap().published.unwrap().id,
        new_server
    );
    let calls_after = api.part_calls();
    assert!(calls_after.len() > calls_before);
    assert_eq!(calls_after[calls_before], (1, 0, 4));
    assert!(api.calls().contains(&format!("begin_clip:{new_server}")));
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn legacy_published_ref_without_account_id_does_not_upload_replay() {
    let paths = temp_paths("legacy-ref-upload");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    set_published_ref(
        &store,
        "lap-1",
        "lap-server-legacy",
        None,
        Some("2026-12-12T00:00:00Z"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let replay_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("legacy replay rejection", || {
        runtime.job(&replay_job.id).is_some_and(|job| !job.active())
    });
    let failed = runtime.job(&replay_job.id).unwrap();
    assert_eq!(failed.status, PublishStatus::Failed);
    assert_eq!(
        failed.message.as_deref(),
        Some("This lap is not published from this account.")
    );
    assert!(api.part_calls().is_empty());
    assert!(api.complete_calls().is_empty());
    let lap_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("legacy lap rejection", || {
        runtime.job(&lap_job.id).is_some_and(|job| !job.active())
    });
    let failed = runtime.job(&lap_job.id).unwrap();
    assert_eq!(failed.status, PublishStatus::Failed);
    assert_eq!(
        failed.message.as_deref(),
        Some("This lap is not published from this account.")
    );
    assert!(!api.calls().iter().any(|call| call.starts_with("draft:")));
}

#[test]
fn retry_checks_stored_account_id_and_writes_missing_server_id() {
    let paths = temp_paths("retry-account");
    save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    api.set_publish_fail_always(Some(CommunityError::Unavailable("offline".to_owned())));
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("failed publish", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let old_server = runtime.job(&job.id).unwrap().server_id.unwrap();
    api.set_publish_fail_always(None);
    session.clear();
    session.remember("token-b");
    session.save_account_id("acct-b");
    let drafts_before = api
        .calls()
        .iter()
        .filter(|call| call.starts_with("draft:"))
        .count();
    assert!(runtime.retry("lap-1", Some(PublishKind::Lap)).is_none());
    let drafts_after = api
        .calls()
        .iter()
        .filter(|call| call.starts_with("draft:"))
        .count();
    assert_eq!(drafts_before, drafts_after);
    assert_eq!(runtime.job(&job.id).unwrap().status, PublishStatus::Failed);
    session.clear();
    session.remember("token");
    session.save_account_id("acct-a");
    runtime.forget_server_id("lap-1");
    assert!(runtime.job(&job.id).unwrap().server_id.is_none());
    let retried = runtime.retry("lap-1", Some(PublishKind::Lap)).unwrap();
    let new_server = retried.server_id.clone().unwrap();
    assert_ne!(new_server, old_server);
    wait_until("retried publish", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job(&job.id).unwrap();
    assert_eq!(finished.server_id.as_deref(), Some(new_server.as_str()));
    let last_draft = api
        .calls()
        .into_iter()
        .rfind(|call| call.starts_with("draft:"))
        .unwrap();
    assert_eq!(last_draft, format!("draft:{new_server}"));
}

#[test]
fn canceled_lap_replay_upload_retry_resumes_next_part() {
    let paths = temp_paths("cancel-lap-upload-retry");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("lap upload blocks on part 2", || {
        api.part_calls().len() == 2
    });
    let running = runtime.job(&job.id).unwrap();
    assert_eq!(running.stage, Some(PublishStage::UploadingReplay));
    assert_eq!(running.progress, Some(33));
    runtime.request_cancel(&job.id);
    release_gate(&part_gate);
    wait_until("canceled lap upload stops", || !runtime.is_busy());
    let canceled = runtime.job(&job.id).unwrap();
    assert_eq!(canceled.status, PublishStatus::Canceled);
    assert_eq!(
        canceled.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    assert_eq!(
        store
            .load("lap-1")
            .unwrap()
            .published
            .unwrap()
            .account_id
            .as_deref(),
        Some("acct-a")
    );
    api.set_part_gate(None);
    let retried = runtime.retry("lap-1", Some(PublishKind::Lap)).unwrap();
    assert_eq!(retried.id, job.id);
    wait_until("retried lap upload succeeds", || {
        runtime
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job(&job.id).unwrap();
    assert!(finished.replay_uploaded);
    assert!(!finished.upload_failed);
    assert_eq!(
        api.part_calls(),
        vec![(1, 0, 4), (2, 4, 4), (2, 4, 4), (3, 8, 4)]
    );
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn canceled_lap_replay_upload_state_seeds_new_replay_job() {
    let paths = temp_paths("cancel-lap-upload-replay");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let lap_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("lap upload blocks on part 2", || {
        api.part_calls().len() == 2
    });
    runtime.request_cancel(&lap_job.id);
    release_gate(&part_gate);
    wait_until("canceled lap upload stops", || !runtime.is_busy());
    let canceled = runtime.job(&lap_job.id).unwrap();
    assert_eq!(canceled.status, PublishStatus::Canceled);
    assert_eq!(
        canceled.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    assert_eq!(
        store
            .load("lap-1")
            .unwrap()
            .published
            .unwrap()
            .account_id
            .as_deref(),
        Some("acct-a")
    );
    api.set_part_gate(None);
    let replay_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    assert_eq!(replay_job.kind, PublishKind::Replay);
    assert_ne!(replay_job.id, lap_job.id);
    assert_eq!(
        replay_job.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    wait_until("replay upload resumes", || {
        runtime
            .job(&replay_job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job(&replay_job.id).unwrap();
    assert!(finished.replay_uploaded);
    assert!(!finished.upload_failed);
    assert_eq!(
        api.part_calls(),
        vec![(1, 0, 4), (2, 4, 4), (2, 4, 4), (3, 8, 4)]
    );
    assert_eq!(api.complete_calls(), vec![12]);
}

#[test]
fn canceled_forgotten_upload_state_is_not_written_back() {
    let paths = temp_paths("forgotten-stale-state");
    save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("upload blocks on part 2", || api.part_calls().len() == 2);
    assert_eq!(
        runtime
            .job(&job.id)
            .unwrap()
            .upload_state
            .as_ref()
            .map(|state| state.offset),
        Some(4)
    );
    runtime.cancel_for_lap("lap-1");
    runtime.forget_server_id("lap-1");
    let forgotten = runtime.job(&job.id).unwrap();
    assert_eq!(forgotten.status, PublishStatus::Canceled);
    assert!(forgotten.server_id.is_none());
    assert!(forgotten.upload_state.is_none());
    release_gate(&part_gate);
    wait_until("worker stops", || !runtime.is_busy());
    let after = runtime.job(&job.id).unwrap();
    assert_eq!(after.status, PublishStatus::Canceled);
    assert!(after.server_id.is_none());
    assert!(after.upload_state.is_none());
    let stored = fs::read_to_string(paths.data_dir.join("publish-jobs.json")).unwrap();
    let persisted: Vec<PublishJob> = serde_json::from_str(&stored).unwrap();
    assert!(persisted.is_empty());

    api.set_part_gate(None);
    let replay_job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    assert!(replay_job.upload_state.is_none());
    wait_until("fresh replay upload starts at part 1", || {
        runtime
            .job(&replay_job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let calls = api.part_calls();
    assert_eq!(calls[2], (1, 0, 4));
    assert_eq!(calls[3], (2, 4, 4));
    assert_eq!(calls[4], (3, 8, 4));
}

#[test]
fn resume_state_is_scoped_by_server_id_and_account() {
    let paths = temp_paths("resume-scope-server");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    store
        .record_published("lap-1", "acct-a", "server-a", None)
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session_a = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session_a.clone(), 0);
    let first = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("first upload blocks", || api.part_calls().len() == 2);
    runtime.request_cancel(&first.id);
    release_gate(&part_gate);
    wait_until("first upload stops", || !runtime.is_busy());
    assert_eq!(
        runtime
            .job(&first.id)
            .unwrap()
            .upload_state
            .as_ref()
            .map(|state| state.offset),
        Some(4)
    );

    store
        .complete_unpublish("lap-1", "acct-a", "server-a")
        .unwrap();
    store
        .record_published("lap-1", "acct-a", "server-b", None)
        .unwrap();
    let part_gate_b = gate();
    api.set_part_gate(Some((1, (part_gate_b.0.clone(), part_gate_b.1.clone()))));
    let second = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    assert!(second.upload_state.is_none());
    assert_eq!(second.server_id.as_deref(), Some("server-b"));
    wait_until("second upload begins fresh", || api.part_calls().len() == 3);
    assert_eq!(api.part_calls()[2], (1, 0, 4));
    runtime.request_cancel(&second.id);
    release_gate(&part_gate_b);
    wait_until("second upload stops", || !runtime.is_busy());

    let accounts_paths = temp_paths("resume-scope-account");
    let (accounts_store, _) = save_lap(&accounts_paths, "lap-2", "suzuka", Some("owner_psn"));
    accounts_store
        .record_published("lap-2", "acct-a", "server-shared", None)
        .unwrap();
    fs::write(
        accounts_paths.data_dir.join("laps/lap-2/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let account_api = Arc::new(FakeApi::new("acct-a"));
    let account_gate = gate();
    account_api.set_part_gate(Some((2, (account_gate.0.clone(), account_gate.1.clone()))));
    let account_runtime = PublishRuntime::with_retry_delay_ms(
        accounts_paths.clone(),
        account_api.clone(),
        session_a,
        0,
    );
    let first = account_runtime.enqueue("lap-2", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("account upload blocks", || {
        account_api.part_calls().len() == 2
    });
    account_runtime.request_cancel(&first.id);
    release_gate(&account_gate);
    wait_until("account upload stops", || !account_runtime.is_busy());
    set_published_ref(
        &accounts_store,
        "lap-2",
        "server-shared",
        Some("acct-b"),
        None,
    );
    let other_session = session(&secrets, "token", Some("acct-b"));
    let other_runtime = PublishRuntime::with_retry_delay_ms(
        accounts_paths,
        Arc::new(FakeApi::new("acct-b")),
        other_session,
        0,
    );
    let scoped = other_runtime.enqueue("lap-2", PublishOrigin::Manual, PublishKind::Replay);
    assert!(scoped.upload_state.is_none());
    assert_eq!(scoped.account_id.as_deref(), Some("acct-b"));
}

#[test]
fn resumable_canceled_and_failed_upload_state_persists_across_restart() {
    let paths = temp_paths("persist-canceled");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    store
        .record_published("lap-1", "acct-a", "server-persist", None)
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let part_gate = gate();
    api.set_part_gate(Some((2, (part_gate.0.clone(), part_gate.1.clone()))));
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("canceled upload blocks", || api.part_calls().len() == 2);
    runtime.request_cancel(&job.id);
    release_gate(&part_gate);
    wait_until("canceled upload stops", || !runtime.is_busy());
    let stored = fs::read_to_string(paths.data_dir.join("publish-jobs.json")).unwrap();
    let persisted: Vec<PublishJob> = serde_json::from_str(&stored).unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].status, PublishStatus::Canceled);
    assert_eq!(
        persisted[0].upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );

    let restarted_api = Arc::new(FakeApi::new("acct-a"));
    let restarted = PublishRuntime::with_retry_delay_ms(
        paths.clone(),
        restarted_api.clone(),
        session.clone(),
        0,
    );
    let restored = restarted.job(&job.id).unwrap();
    assert_eq!(restored.status, PublishStatus::Canceled);
    assert_eq!(
        restored.upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    assert!(!restarted.is_busy());
    restarted.retry("lap-1", Some(PublishKind::Replay)).unwrap();
    wait_until("restarted replay retry succeeds", || {
        restarted
            .job(&job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(restarted_api.part_calls(), vec![(2, 4, 4), (3, 8, 4)]);
    assert_eq!(restarted_api.complete_calls(), vec![12]);

    let failed_paths = temp_paths("persist-failed");
    let (failed_store, _) = save_lap(&failed_paths, "lap-2", "suzuka", Some("owner_psn"));
    failed_store
        .record_published("lap-2", "acct-a", "server-failed", None)
        .unwrap();
    fs::write(
        failed_paths.data_dir.join("laps/lap-2/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let failed_api = Arc::new(FakeApi::new("acct-a"));
    failed_api.set_fail_part_always(Some(2));
    let failed_runtime =
        PublishRuntime::with_retry_delay_ms(failed_paths.clone(), failed_api, session.clone(), 0);
    let failed_job = failed_runtime.enqueue("lap-2", PublishOrigin::Manual, PublishKind::Replay);
    wait_until("failed upload finishes", || {
        failed_runtime
            .job(&failed_job.id)
            .is_some_and(|job| !job.active())
    });
    let stored = fs::read_to_string(failed_paths.data_dir.join("publish-jobs.json")).unwrap();
    let persisted: Vec<PublishJob> = serde_json::from_str(&stored).unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].status, PublishStatus::Failed);
    assert!(persisted[0].upload_failed);
    assert_eq!(
        persisted[0].upload_state.as_ref().map(|state| state.offset),
        Some(4)
    );
    let failed_restarted_api = Arc::new(FakeApi::new("acct-a"));
    let failed_restarted =
        PublishRuntime::with_retry_delay_ms(failed_paths, failed_restarted_api.clone(), session, 0);
    let restored = failed_restarted.job(&failed_job.id).unwrap();
    assert_eq!(restored.status, PublishStatus::Failed);
    assert!(!failed_restarted.is_busy());
    failed_restarted
        .retry("lap-2", Some(PublishKind::Replay))
        .unwrap();
    wait_until("restarted failed retry succeeds", || {
        failed_restarted
            .job(&failed_job.id)
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    assert_eq!(
        failed_restarted_api.part_calls(),
        vec![(2, 4, 4), (3, 8, 4)]
    );
    assert_eq!(failed_restarted_api.complete_calls(), vec![12]);
}

#[test]
fn legacy_active_replay_job_backfills_server_id_and_resumes_upload() {
    let paths = temp_paths("legacy-replay-job");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    store
        .record_published(
            "lap-1",
            "acct-a",
            "server-legacy",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let seeded = vec![PublishJob {
        id: "legacy-replay".to_owned(),
        lap_id: "lap-1".to_owned(),
        origin: PublishOrigin::Manual,
        kind: PublishKind::Replay,
        status: PublishStatus::Running,
        stage: Some(PublishStage::UploadingReplay),
        progress: Some(33),
        message: None,
        server_id: None,
        account_id: Some("acct-a".to_owned()),
        created_at: 1,
        upload_state: Some(lapcraft_community::ClipUploadState {
            upload_id: "upload-1".to_owned(),
            part_bytes: 4,
            max_bytes: 1024 * 1024,
            total_bytes: 12,
            offset: 4,
            parts: vec![ClipPart {
                part_number: 1,
                etag: "etag-1".to_owned(),
            }],
        }),
        replay_uploaded: false,
        upload_failed: false,
        lap_published: false,
        attempt: 0,
    }];
    fs::write(
        paths.data_dir.join("publish-jobs.json"),
        serde_json::to_string(&seeded).unwrap(),
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    wait_until("legacy replay upload finishes", || {
        runtime
            .job("legacy-replay")
            .is_some_and(|job| job.status == PublishStatus::Succeeded)
    });
    let finished = runtime.job("legacy-replay").unwrap();
    assert_eq!(finished.server_id.as_deref(), Some("server-legacy"));
    assert!(finished.replay_uploaded);
    assert!(!finished.upload_failed);
    assert_eq!(api.part_calls(), vec![(2, 4, 4), (3, 8, 4)]);
    assert_eq!(api.complete_calls(), vec![12]);
    assert!(
        !api.calls()
            .iter()
            .any(|call| call.starts_with("begin_clip:"))
    );
}

#[test]
fn resumed_lap_job_with_retired_reserved_id_fails_without_network() {
    let paths = temp_paths("retired-reserved-id");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    fs::write(paths.data_dir.join("laps/lap-1/lap.gt7lap"), b"telemetry").unwrap();
    save_lap(&paths, "retire-holder", "suzuka", Some("owner_psn"));
    store
        .record_published("retire-holder", "acct-a", "server-retired", None)
        .unwrap();
    store
        .complete_unpublish("retire-holder", "acct-a", "server-retired")
        .unwrap();
    let seeded = vec![PublishJob {
        id: "job-retired".to_owned(),
        lap_id: "lap-1".to_owned(),
        origin: PublishOrigin::Manual,
        kind: PublishKind::Lap,
        status: PublishStatus::Running,
        stage: Some(PublishStage::PublishingLap),
        progress: None,
        message: None,
        server_id: Some("server-retired".to_owned()),
        account_id: Some("acct-a".to_owned()),
        created_at: 1,
        upload_state: None,
        replay_uploaded: false,
        upload_failed: false,
        lap_published: false,
        attempt: 0,
    }];
    fs::write(
        paths.data_dir.join("publish-jobs.json"),
        serde_json::to_string(&seeded).unwrap(),
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session, 0);
    wait_until("retired job finishes", || {
        runtime
            .job("job-retired")
            .is_some_and(|job| job.status == PublishStatus::Failed)
    });
    let finished = runtime.job("job-retired").unwrap();
    assert_eq!(
        finished.message.as_deref(),
        Some("The published lap id is retired.")
    );
    assert!(
        !api.calls().iter().any(|call| {
            call.starts_with("draft:")
                || call.starts_with("telemetry:")
                || call.starts_with("publish:")
        }),
        "unexpected calls: {:?}",
        api.calls()
    );
    assert!(store.load("lap-1").unwrap().published.is_none());
}

#[test]
fn account_switch_during_publish_does_not_record_local_ref() {
    let paths = temp_paths("publish-account-switch");
    let (store, _) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let publish_gate = gate();
    api.set_publish_gate(Some((publish_gate.0.clone(), publish_gate.1.clone())));
    let runtime =
        PublishRuntime::with_retry_delay_ms(paths.clone(), api.clone(), session.clone(), 0);
    let job = runtime.enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap);
    wait_until("publish call", || {
        api.calls().iter().any(|call| call.starts_with("publish:"))
    });
    session.clear();
    session.remember("token-b");
    session.save_account_id("acct-b");
    release_gate(&publish_gate);
    wait_until("job finishes", || {
        runtime.job(&job.id).is_some_and(|job| !job.active())
    });
    let finished = runtime.job(&job.id).unwrap();
    assert_eq!(finished.status, PublishStatus::Failed);
    assert_eq!(
        finished.message.as_deref(),
        Some("Account changed. Publish again.")
    );
    assert!(!finished.lap_published);
    assert!(store.load("lap-1").unwrap().published.is_none());
}

#[test]
fn auto_publish_replay_uses_active_account_capability() {
    let paths = temp_paths("auto-replay-capability");
    let (store, record) = save_lap(&paths, "lap-1", "suzuka", Some("owner_psn"));
    store
        .record_published("lap-1", "acct-a", "server-1", None)
        .unwrap();
    fs::write(paths.data_dir.join("laps/lap-1/replay.mp4"), b"01234567").unwrap();
    assert!(auto_publish_replay_eligible(
        &store, "lap-1", &record, "acct-a"
    ));
    assert!(!auto_publish_replay_eligible(
        &store, "lap-1", &record, "acct-b"
    ));
    assert!(!auto_publish_replay_eligible(&store, "lap-1", &record, ""));

    let (_, legacy_record) = save_lap(&paths, "lap-legacy", "suzuka", Some("owner_psn"));
    set_published_ref(&store, "lap-legacy", "server-legacy", None, None);
    fs::write(
        paths.data_dir.join("laps/lap-legacy/replay.mp4"),
        b"01234567",
    )
    .unwrap();
    assert!(!auto_publish_replay_eligible(
        &store,
        "lap-legacy",
        &legacy_record,
        "acct-a"
    ));

    let secrets = Arc::new(MemorySecretStore::new());
    let other_session = session(&secrets, "token-b", Some("acct-b"));
    let other_runtime = PublishRuntime::with_retry_delay_ms(
        paths.clone(),
        Arc::new(FakeApi::new("acct-b")),
        other_session,
        0,
    );
    let settings = Settings {
        auto_publish: true,
        ..Settings::default()
    };
    assert!(
        other_runtime
            .auto_publish_replay_saved(&settings, &store, "lap-1")
            .is_none()
    );
}

#[test]
fn restored_terminal_jobs_seed_handled_and_announced_markers() {
    let paths = temp_paths("restored-terminal-markers");
    let upload_state = || lapcraft_community::ClipUploadState {
        upload_id: "upload-1".to_owned(),
        part_bytes: 4,
        max_bytes: 1024 * 1024,
        total_bytes: 12,
        offset: 4,
        parts: vec![ClipPart {
            part_number: 1,
            etag: "etag-1".to_owned(),
        }],
    };
    let seeded = vec![
        PublishJob {
            id: "job-canceled".to_owned(),
            lap_id: "lap-1".to_owned(),
            origin: PublishOrigin::Manual,
            kind: PublishKind::Lap,
            status: PublishStatus::Canceled,
            stage: None,
            progress: None,
            message: Some("Publish cancelled.".to_owned()),
            server_id: Some("server-1".to_owned()),
            account_id: Some("acct-a".to_owned()),
            created_at: 1,
            upload_state: Some(upload_state()),
            replay_uploaded: false,
            upload_failed: false,
            lap_published: true,
            attempt: 1,
        },
        PublishJob {
            id: "job-failed-replay".to_owned(),
            lap_id: "lap-2".to_owned(),
            origin: PublishOrigin::Manual,
            kind: PublishKind::Replay,
            status: PublishStatus::Failed,
            stage: None,
            progress: None,
            message: Some("offline The lap is published without a replay.".to_owned()),
            server_id: Some("server-2".to_owned()),
            account_id: Some("acct-a".to_owned()),
            created_at: 2,
            upload_state: Some(upload_state()),
            replay_uploaded: false,
            upload_failed: true,
            lap_published: true,
            attempt: 2,
        },
    ];
    fs::write(
        paths.data_dir.join("publish-jobs.json"),
        serde_json::to_string(&seeded).unwrap(),
    )
    .unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let session = session(&secrets, "token", Some("acct-a"));
    let api = Arc::new(FakeApi::new("acct-a"));
    let runtime = PublishRuntime::with_retry_delay_ms(paths, api, session, 0);
    assert_eq!(runtime.jobs().len(), 2);
    assert!(runtime.unhandled_terminal_jobs().is_empty());
    assert!(!runtime.claim_lap_published_announcement("job-canceled"));
}
