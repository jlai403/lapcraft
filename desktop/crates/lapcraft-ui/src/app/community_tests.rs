use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gpui::{Entity, TestAppContext, VisualTestContext};
use lapcraft_app::analytics::{AnalyticsEvent, AnalyticsSender};
use lapcraft_app::secrets::{ACCOUNT_SESSION_TOKEN, MemorySecretStore, SecretStore};
use lapcraft_app::{PublishKind, PublishOrigin, PublishStage, PublishStatus};
use lapcraft_community::{
    AccountProfile, BoardLap, BoardPage, BoardSort, BrowseQuery, ClipDownload, ClipPart, ClipSink,
    ClipTicket, CommunityApi, CommunityError, FetchedLap, LapMetadata, PublishedLap,
};
use lapcraft_domain::Sample;
use lapcraft_formats::{EventKind, EventTag, LapOrigin, LapRecord, PublishedRef, encode_telemetry};
use lapcraft_storage::{LapStore, PublishedAction, PublishedStatus};

use super::community_ui::CommunityTab;
use super::*;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_paths(name: &str) -> AppPaths {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("lapcraft-ui-{name}-{}-{id}", std::process::id()));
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

fn sample_at(ms: i64, speed: f32) -> Sample {
    let mut sample = Sample::test_sample(ms * 1_000_000, 1, 0);
    sample.speed_mps = speed;
    sample.throttle = 200;
    sample
}

fn save_lap(paths: &AppPaths, id: &str, track: &str, track_id: &str, driver: Option<&str>) {
    let store = LapStore::new(&paths.data_dir);
    let samples = vec![sample_at(0, 10.0), sample_at(1000, 20.0)];
    let mut record = LapRecord::new("2026-12-11T20:00:00Z", 1_000);
    record.track_label = track.to_owned();
    record.track_id = track_id.to_owned();
    record.car_code = 3474;
    record.car_name = "Test Car".to_owned();
    record.driver_psn_id = driver.map(str::to_owned);
    record.start_tick_nanos = 0;
    record.end_tick_nanos = 1_000_000_000;
    store.save(id, &record).unwrap();
    store.write_samples(id, &samples).unwrap();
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

fn board_lap(id: &str, track: &str, time: i32) -> BoardLap {
    BoardLap {
        id: id.to_owned(),
        lap_time_ms: time,
        track_id: "suzuka".to_owned(),
        track_label: track.to_owned(),
        car_name: "Test Car".to_owned(),
        driver_psn_id: Some("other_driver".to_owned()),
        driver_country: Some("JP".to_owned()),
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        event: Some(EventTag {
            id: "daily-1".to_owned(),
            kind: EventKind::Daily,
            label: "Daily Race A".to_owned(),
            series: None,
            round: None,
            car_class: None,
            auto: false,
            start_ms: None,
            end_ms: None,
        }),
        has_clip: true,
    }
}

#[derive(Default)]
struct RecordingAnalytics {
    events: Mutex<Vec<AnalyticsEvent>>,
    internal: Mutex<Vec<bool>>,
    opt_ins: AtomicU32,
    opt_outs: AtomicU32,
}

impl RecordingAnalytics {
    fn events(&self) -> Vec<AnalyticsEvent> {
        self.events.lock().unwrap().clone()
    }

    fn opt_ins(&self) -> u32 {
        self.opt_ins.load(Ordering::SeqCst)
    }

    fn opt_outs(&self) -> u32 {
        self.opt_outs.load(Ordering::SeqCst)
    }
}

impl AnalyticsSender for RecordingAnalytics {
    fn send(&self, event: &AnalyticsEvent) {
        self.events.lock().unwrap().push(event.clone());
    }

    fn opt_in(&self) {
        self.opt_ins.fetch_add(1, Ordering::SeqCst);
    }

    fn opt_out(&self) {
        self.opt_outs.fetch_add(1, Ordering::SeqCst);
    }

    fn set_internal(&self, internal: bool) {
        self.internal.lock().unwrap().push(internal);
    }
}

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    sign_in_token: String,
    profile: Option<AccountProfile>,
    me_fail: Option<CommunityError>,
    request_code_fail: Option<CommunityError>,
    sign_in_fail: Option<CommunityError>,
    set_psn_fail: Option<CommunityError>,
    browse_pages: VecDeque<Result<BoardPage, CommunityError>>,
    browse_queries: Vec<BrowseQuery>,
    own_pages: VecDeque<Result<BoardPage, CommunityError>>,
    own_cursors: Vec<Option<String>>,
    browse_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    fetched: Option<FetchedLap>,
    fetch_fail: Option<CommunityError>,
    publish_fail_once: Option<CommunityError>,
    publish_fail_always: Option<CommunityError>,
    published_id: String,
    part_bytes: u32,
    fail_part_once: bool,
    part_failed: bool,
    fail_upload_always: bool,
    upload_gate_part: u32,
    upload_part_calls: Vec<(u32, u64, usize)>,
    complete_calls: Vec<u64>,
    download_fail_once: Option<CommunityError>,
    download_calls: Vec<String>,
    download_bytes: Vec<u8>,
    download_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    upload_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    fetch_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    unpublish_fail_once: Option<CommunityError>,
    unpublish_calls: Vec<String>,
    remote_settings: BTreeMap<String, String>,
    settings_gets: usize,
    settings_puts: Vec<BTreeMap<String, String>>,
    settings_put_attempts: usize,
    settings_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    publish_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    create_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    unpublish_gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>,
    panic_settings_once: bool,
    fail_put_once: bool,
    sign_out_calls: usize,
    captured_sign_out_token: Option<String>,
}

struct FakeApi {
    state: Mutex<FakeState>,
}

impl FakeApi {
    fn new() -> Self {
        Self {
            state: Mutex::new(FakeState {
                sign_in_token: "token_test_value".to_owned(),
                profile: Some(AccountProfile {
                    id: "account-1".to_owned(),
                    email: "driver@example.com".to_owned(),
                    psn: Some("owner_psn".to_owned()),
                }),
                published_id: "lap-server-1234".to_owned(),
                part_bytes: 4,
                ..FakeState::default()
            }),
        }
    }

    fn with_profile(email: &str, psn: Option<&str>) -> Self {
        let api = Self::new();
        {
            let mut state = api.state.lock().unwrap();
            state.profile = Some(AccountProfile {
                id: "account-1".to_owned(),
                email: email.to_owned(),
                psn: psn.map(str::to_owned),
            });
        }
        api
    }

    fn set_browse(&self, pages: impl IntoIterator<Item = Result<BoardPage, CommunityError>>) {
        self.state.lock().unwrap().browse_pages = pages.into_iter().collect();
    }

    fn set_own_pages(&self, pages: impl IntoIterator<Item = Result<BoardPage, CommunityError>>) {
        self.state.lock().unwrap().own_pages = pages.into_iter().collect();
    }

    fn own_cursors(&self) -> Vec<Option<String>> {
        self.state.lock().unwrap().own_cursors.clone()
    }

    fn set_fetched(&self, fetched: FetchedLap) {
        self.state.lock().unwrap().fetched = Some(fetched);
    }

    fn set_download_bytes(&self, bytes: Vec<u8>) {
        self.state.lock().unwrap().download_bytes = bytes;
    }

    fn set_download_fail_once(&self, error: Option<CommunityError>) {
        self.state.lock().unwrap().download_fail_once = error;
    }

    fn set_publish_fail_once(&self, error: Option<CommunityError>) {
        self.state.lock().unwrap().publish_fail_once = error;
    }

    fn set_publish_fail_always(&self, error: Option<CommunityError>) {
        self.state.lock().unwrap().publish_fail_always = error;
    }

    fn set_unpublish_fail_once(&self, error: Option<CommunityError>) {
        self.state.lock().unwrap().unpublish_fail_once = error;
    }

    fn set_fail_part_once(&self, fail: bool) {
        self.state.lock().unwrap().fail_part_once = fail;
    }

    fn set_fail_upload_always(&self, fail: bool) {
        self.state.lock().unwrap().fail_upload_always = fail;
    }

    fn set_upload_gate_part(&self, part: u32) {
        self.state.lock().unwrap().upload_gate_part = part;
    }

    fn set_browse_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().browse_gate = gate;
    }

    fn set_fetch_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().fetch_gate = gate;
    }

    fn set_download_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().download_gate = gate;
    }

    fn set_upload_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().upload_gate = gate;
    }

    fn set_settings_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().settings_gate = gate;
    }

    fn set_publish_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().publish_gate = gate;
    }

    fn set_create_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().create_gate = gate;
    }

    fn set_unpublish_gate(&self, gate: Option<(Arc<Mutex<bool>>, Arc<std::sync::Condvar>)>) {
        self.state.lock().unwrap().unpublish_gate = gate;
    }

    fn set_panic_settings_once(&self) {
        self.state.lock().unwrap().panic_settings_once = true;
    }

    fn set_fail_put_once(&self) {
        self.state.lock().unwrap().fail_put_once = true;
    }

    fn set_me_fail(&self, error: Option<CommunityError>) {
        self.state.lock().unwrap().me_fail = error;
    }

    fn set_profile_id(&self, id: &str) {
        let mut state = self.state.lock().unwrap();
        let profile = state.profile.get_or_insert_with(|| AccountProfile {
            id: id.to_owned(),
            email: "driver@example.com".to_owned(),
            psn: None,
        });
        profile.id = id.to_owned();
    }

    fn set_remote_settings(&self, settings: BTreeMap<String, String>) {
        self.state.lock().unwrap().remote_settings = settings;
    }

    fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn browse_queries(&self) -> Vec<BrowseQuery> {
        self.state.lock().unwrap().browse_queries.clone()
    }

    fn upload_part_calls(&self) -> Vec<(u32, u64, usize)> {
        self.state.lock().unwrap().upload_part_calls.clone()
    }

    fn complete_calls(&self) -> Vec<u64> {
        self.state.lock().unwrap().complete_calls.clone()
    }

    fn settings_puts(&self) -> Vec<BTreeMap<String, String>> {
        self.state.lock().unwrap().settings_puts.clone()
    }

    fn settings_gets(&self) -> usize {
        self.state.lock().unwrap().settings_gets
    }

    fn download_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().download_calls.clone()
    }

    fn unpublish_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().unpublish_calls.clone()
    }

    fn sign_out_calls(&self) -> usize {
        self.state.lock().unwrap().sign_out_calls
    }

    fn captured_sign_out_token(&self) -> Option<String> {
        self.state.lock().unwrap().captured_sign_out_token.clone()
    }

    fn settings_put_attempts(&self) -> usize {
        self.state.lock().unwrap().settings_put_attempts
    }
}

impl CommunityApi for FakeApi {
    fn request_code(&self, email: &str) -> Result<(), CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("request_code:{email}"));
        if let Some(error) = state.request_code_fail.clone() {
            return Err(error);
        }
        Ok(())
    }

    fn sign_in(&self, email: &str, code: &str) -> Result<String, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("sign_in:{email}:{code}"));
        if let Some(error) = state.sign_in_fail.clone() {
            return Err(error);
        }
        Ok(state.sign_in_token.clone())
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.sign_out_calls += 1;
        state.calls.push("sign_out".to_owned());
        Ok(())
    }

    fn sign_out_with_token(&self, token: &str) -> Result<(), CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.sign_out_calls += 1;
        state.captured_sign_out_token = Some(token.to_owned());
        state.calls.push("sign_out_with_token".to_owned());
        Ok(())
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("me".to_owned());
        if let Some(error) = state.me_fail.clone() {
            return Err(error);
        }
        Ok(state.profile.clone().unwrap_or(AccountProfile {
            id: "account-1".to_owned(),
            email: String::new(),
            psn: None,
        }))
    }

    fn set_psn(&self, psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("set_psn".to_owned());
        if let Some(error) = state.set_psn_fail.clone() {
            return Err(error);
        }
        let mut profile = state.profile.clone().unwrap_or(AccountProfile {
            id: "account-1".to_owned(),
            email: String::new(),
            psn: None,
        });
        profile.psn = psn.map(str::to_owned);
        state.profile = Some(profile.clone());
        Ok(profile)
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.calls.push("settings".to_owned());
            state.settings_gets += 1;
            if state.panic_settings_once {
                state.panic_settings_once = false;
                drop(state);
                panic!("settings test panic");
            }
            state.settings_gate.clone()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        Ok(self.state.lock().unwrap().remote_settings.clone())
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("put_settings".to_owned());
        state.settings_put_attempts += 1;
        if state.fail_put_once {
            state.fail_put_once = false;
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        state.settings_puts.push(values.clone());
        for (key, value) in values {
            state.remote_settings.insert(key.clone(), value.clone());
        }
        Ok(state.remote_settings.clone())
    }

    fn browse(&self, query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(format!("browse:{}", query.q));
            state.browse_queries.push(query.clone());
            state.browse_gate.take()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        let mut state = self.state.lock().unwrap();
        state.browse_pages.pop_front().unwrap_or_else(|| {
            Ok(BoardPage {
                laps: Vec::new(),
                next: None,
            })
        })
    }

    fn own_laps(&self, cursor: Option<&str>) -> Result<BoardPage, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("own_laps:{cursor:?}"));
        state.own_cursors.push(cursor.map(str::to_owned));
        state.own_pages.pop_front().unwrap_or_else(|| {
            Ok(BoardPage {
                laps: Vec::new(),
                next: None,
            })
        })
    }

    fn create_draft(&self, _record: &LapRecord, server_id: &str) -> Result<(), CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(format!("draft:{server_id}"));
            state.create_gate.take()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        Ok(())
    }

    fn upload_telemetry(
        &self,
        _record: &LapRecord,
        server_id: &str,
        bytes: &[u8],
    ) -> Result<(), CommunityError> {
        self.state
            .lock()
            .unwrap()
            .calls
            .push(format!("telemetry:{server_id}:{}", bytes.len()));
        Ok(())
    }

    fn publish(&self, server_id: &str) -> Result<PublishedLap, CommunityError> {
        let (gate, published_id) = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(format!("publish:{server_id}"));
            if let Some(error) = state.publish_fail_always.clone() {
                return Err(error);
            }
            if let Some(error) = state.publish_fail_once.take() {
                return Err(error);
            }
            (state.publish_gate.clone(), state.published_id.clone())
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        Ok(PublishedLap {
            id: published_id,
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        })
    }

    fn fetch_metadata(&self, _server_id: &str) -> Result<LapMetadata, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch_telemetry(&self, _server_id: &str) -> Result<Vec<u8>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch(&self, server_id: &str) -> Result<FetchedLap, CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(format!("fetch:{server_id}"));
            if let Some(error) = state.fetch_fail.clone() {
                return Err(error);
            }
            state.fetch_gate.clone()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        let state = self.state.lock().unwrap();
        state.fetched.clone().ok_or(CommunityError::NotFound)
    }

    fn begin_clip(&self, server_id: &str, _bytes: u64) -> Result<ClipTicket, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("begin_clip:{server_id}"));
        Ok(ClipTicket {
            upload_id: "upload-1".to_owned(),
            part_bytes: state.part_bytes,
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
            let mut state = self.state.lock().unwrap();
            state
                .upload_part_calls
                .push((part_number, offset, bytes.len()));
            if state.fail_upload_always {
                return Err(CommunityError::Unavailable("offline".to_owned()));
            }
            if state.fail_part_once && !state.part_failed && part_number == 2 {
                state.part_failed = true;
                return Err(CommunityError::Unavailable("offline".to_owned()));
            }
            let gate_part = if state.upload_gate_part == 0 {
                1
            } else {
                state.upload_gate_part
            };
            if part_number == gate_part {
                state.upload_gate.clone()
            } else {
                None
            }
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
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
        let mut state = self.state.lock().unwrap();
        state.complete_calls.push(bytes);
        Ok(bytes)
    }

    fn download_clip(
        &self,
        server_id: &str,
        _offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.calls.push(format!("download:{server_id}"));
            state.download_calls.push(server_id.to_owned());
            if let Some(error) = state.download_fail_once.take() {
                return Err(error);
            }
            state.download_gate.clone()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        let bytes = self.state.lock().unwrap().download_bytes.clone();
        sink.write(&bytes).map_err(CommunityError::Failed)?;
        on_progress(bytes.len() as u64, bytes.len() as u64);
        Ok(ClipDownload {
            written: bytes.len() as u64,
            total_bytes: Some(bytes.len() as u64),
            resumed: false,
        })
    }

    fn unpublish(&self, server_id: &str) -> Result<(), CommunityError> {
        let gate = {
            let mut state = self.state.lock().unwrap();
            state.unpublish_calls.push(server_id.to_owned());
            state.calls.push(format!("unpublish:{server_id}"));
            if let Some(error) = state.unpublish_fail_once.take() {
                return Err(error);
            }
            state.unpublish_gate.clone()
        };
        if let Some((lock, condvar)) = gate {
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
        }
        Ok(())
    }
}

fn with_community_app(
    paths: AppPaths,
    secrets: Arc<dyn SecretStore>,
    api: Arc<FakeApi>,
    analytics: Arc<RecordingAnalytics>,
    test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
) {
    let mut app = TestAppContext::single();
    app.update(bind_keys);
    let (entity, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_community(
            paths,
            secrets,
            Arc::new(UreqTransport::new()),
            api,
            analytics,
            window,
            cx,
        )
    });
    test(entity, cx);
}

fn drive(entity: &Entity<AppState>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        entity.update(cx, |app, cx| app.drive_tasks(window, cx));
    });
}

fn store_token(secrets: &MemorySecretStore) {
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    secrets
        .set(lapcraft_app::ACCOUNT_ID_KEY, "account-1")
        .unwrap();
}

fn set_field(
    entity: &Entity<AppState>,
    cx: &mut VisualTestContext,
    field: fn(&mut AppState) -> &mut Entity<TextField>,
    value: &str,
) {
    cx.update(|window, cx| {
        entity.update(cx, |app, cx| {
            field(app).update(cx, |field, cx| field.set_text(value, window, cx));
        });
    });
}

fn sign_in_via_code(
    entity: &Entity<AppState>,
    cx: &mut VisualTestContext,
    email: &str,
    code: &str,
) {
    set_field(entity, cx, |app| &mut app.community_email_field, email);
    cx.update(|_window, cx| {
        entity.update(cx, |app, cx| app.submit_community_email(cx));
    });
    drive(entity, cx);
    set_field(entity, cx, |app| &mut app.community_code_field, code);
    cx.update(|_window, cx| {
        entity.update(cx, |app, cx| app.submit_community_code(cx));
    });
    drive(entity, cx);
}

fn fixture_clip() -> Vec<u8> {
    fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4"),
    )
    .unwrap()
}

#[test]
fn first_run_intro_never_signs_in_or_enables_analytics() {
    let paths = temp_paths("community-first-run");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let analytics = Arc::new(RecordingAnalytics::default());
    let secrets = Arc::new(MemorySecretStore::new());
    with_community_app(
        paths,
        secrets,
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert!(app.first_run_active());
                assert!(!app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert!(app.settings.account_email.is_empty());
                assert!(!app.community_signed_in());
                assert_eq!(app.settings.ps5_ip, "");
                assert!(analytics.events().is_empty());
            });
            assert!(api.calls().is_empty());

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.open_first_run_record(window, cx));
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert!(app.settings.account_email.is_empty());
                assert!(!app.community_signed_in());
                assert_eq!(app.settings.ps5_ip, "");
                assert!(analytics.events().is_empty());
            });
            assert!(api.calls().is_empty());

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.open_first_run_import(window, cx));
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert!(!app.settings.analytics_enabled);
                assert!(app.settings.account_email.is_empty());
                assert!(!app.community_signed_in());
                assert!(analytics.events().is_empty());
            });
            assert!(api.calls().is_empty());
        },
    );
}

#[test]
fn first_run_community_sign_in_routes_complete_intro_without_requests() {
    let paths = temp_paths("community-first-run-shortcut");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let analytics = Arc::new(RecordingAnalytics::default());
    let secrets = Arc::new(MemorySecretStore::new());
    let settings_path = paths.config_dir.join("settings.json");
    with_community_app(
        paths,
        secrets.clone(),
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            cx.simulate_keystrokes("secondary-shift-i");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Community);
                assert!(app.settings.first_run_complete);
                assert!(!app.community_signed_in());
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(app.settings.account_email.is_empty());
                assert!(analytics.events().is_empty());
            });
            assert!(api.calls().is_empty());
            assert!(
                fs::read_to_string(&settings_path)
                    .unwrap()
                    .contains("\"first_run_complete\": true")
            );
        },
    );

    let paths = temp_paths("community-first-run-palette");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let analytics = Arc::new(RecordingAnalytics::default());
    let secrets = Arc::new(MemorySecretStore::new());
    let settings_path = paths.config_dir.join("settings.json");
    with_community_app(
        paths,
        secrets.clone(),
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            cx.simulate_keystrokes("secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("sign in to community", window, cx)
                    });
                });
            });
            cx.simulate_keystrokes("enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Community);
                assert!(app.settings.first_run_complete);
                assert!(!app.community_signed_in());
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(app.settings.account_email.is_empty());
                assert!(analytics.events().is_empty());
            });
            assert!(api.calls().is_empty());
            assert!(
                fs::read_to_string(&settings_path)
                    .unwrap()
                    .contains("\"first_run_complete\": true")
            );
        },
    );
}

#[test]
fn signed_out_community_makes_no_requests_until_sign_in() {
    let paths = temp_paths("community-signed-out");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let analytics = Arc::new(RecordingAnalytics::default());
    let secrets = Arc::new(MemorySecretStore::new());
    let config_path = paths.config_dir.join("settings.json");
    with_community_app(
        paths,
        secrets.clone(),
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            cx.simulate_keystrokes("secondary-2");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Community);
                assert!(!app.community_signed_in());
            });
            assert!(api.calls().is_empty());
            assert!(analytics.events().is_empty());

            sign_in_via_code(&entity, cx, "driver@example.com", "123456");
            entity.read_with(cx, |app, _| {
                assert!(app.community_signed_in());
                assert_eq!(app.settings.account_email, "driver@example.com");
                assert_eq!(
                    app.community
                        .account_profile
                        .as_ref()
                        .unwrap()
                        .psn
                        .as_deref(),
                    Some("owner_psn")
                );
                assert_eq!(app.profile_book.owner_psn.as_deref(), Some("owner_psn"));
                assert_eq!(app.community.browse_laps.len(), 0);
                assert_eq!(
                    app.community_session.account_id().as_deref(),
                    Some("account-1")
                );
            });
            assert_eq!(
                secrets.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
                Some("token_test_value")
            );
            assert_eq!(
                secrets
                    .get(lapcraft_app::ACCOUNT_ID_KEY)
                    .unwrap()
                    .as_deref(),
                Some("account-1")
            );
            let saved = fs::read_to_string(&config_path).unwrap();
            assert!(!saved.contains("token_test_value"));
            assert!(!saved.contains("account-session-token"));
            assert!(analytics.events().is_empty());
            assert!(
                api.calls()
                    .iter()
                    .any(|call| call == "request_code:driver@example.com")
            );
            assert!(
                api.calls()
                    .iter()
                    .any(|call| call == "sign_in:driver@example.com:123456")
            );
            assert!(api.calls().iter().any(|call| call == "me"));
            entity.update(cx, |app, cx| app.sign_out_community(cx));
            entity.read_with(cx, |app, _| {
                assert!(!app.community_signed_in());
                assert!(app.settings.account_email.is_empty());
            });
            let deadline = Instant::now() + Duration::from_secs(2);
            while api.sign_out_calls() == 0 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(api.sign_out_calls(), 1);
            assert_eq!(
                api.captured_sign_out_token().as_deref(),
                Some("token_test_value")
            );
            assert_eq!(secrets.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(), None);
            assert_eq!(
                secrets
                    .get(lapcraft_app::ACCOUNT_ID_KEY)
                    .unwrap()
                    .as_deref(),
                None
            );
        },
    );
}

#[test]
fn secure_storage_failure_keeps_session_in_memory_with_notice() {
    let paths = temp_paths("community-memory-session");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let analytics = Arc::new(RecordingAnalytics::default());
    let secrets = Arc::new(MemorySecretStore::failing());
    let config_path = paths.config_dir.join("settings.json");
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        sign_in_via_code(&entity, cx, "driver@example.com", "123456");
        entity.read_with(cx, |app, _| {
            assert!(app.community_signed_in());
            assert!(!app.community_session.status().remembered);
            assert_eq!(
                app.community_session.status().notice(),
                Some(lapcraft_app::SESSION_NOT_REMEMBERED_NOTICE)
            );
            assert!(
                app.notice_text()
                    .unwrap_or_default()
                    .contains("cannot be remembered")
            );
        });
        let saved = fs::read_to_string(&config_path).unwrap();
        assert!(!saved.contains("token_test_value"));
    });
}

#[test]
fn browse_searches_filters_sorts_paginates_and_retries() {
    let paths = temp_paths("community-browse");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_browse([
        Ok(BoardPage {
            laps: vec![
                board_lap("lap-1", "Suzuka Circuit", 90_000),
                board_lap("lap-2", "Monza", 91_000),
            ],
            next: Some("cursor-2".to_owned()),
        }),
        Ok(BoardPage {
            laps: vec![board_lap("lap-3", "Spa", 92_000)],
            next: None,
        }),
        Ok(BoardPage {
            laps: vec![board_lap("lap-4", "Suzuka Circuit", 89_000)],
            next: None,
        }),
        Err(CommunityError::Unavailable("offline".to_owned())),
        Ok(BoardPage {
            laps: vec![board_lap("lap-5", "Suzuka Circuit", 88_000)],
            next: None,
        }),
    ]);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_laps.len(), 2);
            assert_eq!(app.community.browse_next.as_deref(), Some("cursor-2"));
        });
        let first = api.browse_queries().remove(0);
        assert_eq!(first.q, "");
        assert_eq!(first.kind, None);
        assert_eq!(first.sort, BoardSort::Fastest);

        cx.simulate_keystrokes("down");
        entity.read_with(cx, |app, _| assert_eq!(app.community.browse_selected, 1));

        entity.update(cx, |app, cx| app.load_more_community(cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_laps.len(), 3);
            assert_eq!(app.community.browse_next, None);
        });
        let more = api.browse_queries().last().cloned().unwrap();
        assert_eq!(more.cursor.as_deref(), Some("cursor-2"));

        cx.simulate_keystrokes("secondary-shift-k");
        drive(&entity, cx);
        assert_eq!(api.browse_queries().last().unwrap().sort, BoardSort::Newest);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_sort, BoardSort::Newest)
        });

        set_field(&entity, cx, |app| &mut app.community_search_field, "suzuka");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.start_community_browse(true, cx));
            let _ = window;
        });
        drive(&entity, cx);
        assert_eq!(api.browse_queries().last().unwrap().q, "suzuka");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_error.as_deref(), Some("offline"));
            assert_eq!(app.community.browse_laps.len(), 1);
        });

        cx.simulate_keystrokes("secondary-shift-r");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_error, None);
            assert_eq!(app.community.browse_laps.len(), 1);
        });
        cx.simulate_keystrokes("secondary-shift-f");
        drive(&entity, cx);
        assert_eq!(
            api.browse_queries().last().unwrap().kind,
            Some(EventKind::Daily)
        );
    });
}

#[test]
fn fetch_adds_read_only_lap_with_locked_replay_and_local_remove_keeps_server() {
    let paths = temp_paths("community-fetch");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_fetched(FetchedLap {
        id: "lap-fetched-1".to_owned(),
        record: fetched_record("lap-fetched-1"),
        telemetry: encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    });
    api.set_download_bytes(fixture_clip());
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_fetch_board_lap(
                    board_lap("lap-fetched-1", "Suzuka Circuit", 95_842),
                    window,
                    cx,
                );
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::FetchLap));
        });
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.store.has_lap("lap-fetched-1"));
            let record = app.store.load("lap-fetched-1").unwrap();
            assert_eq!(record.origin, LapOrigin::Fetched);
            let player = app.player.as_ref().expect("fetched lap opens");
            assert_eq!(player.lap_id, "lap-fetched-1");
            assert!(!player.has_replay);
            assert!(
                app.fetch_replay_lock_text("lap-fetched-1")
                    .contains("Download")
            );
            assert!(
                app.library
                    .iter()
                    .any(|summary| summary.lap_id == "lap-fetched-1"
                        && summary.origin == LapOrigin::Fetched)
            );
        });
        cx.simulate_keystrokes("e");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.notice_text().unwrap_or_default().contains("read-only"));
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_remove_fetched_lap("lap-fetched-1", window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::ConfirmRemoveFetched));
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| {
            assert!(!app.store.has_lap("lap-fetched-1"));
        });
        assert!(api.unpublish_calls().is_empty());
        assert!(api.download_calls().is_empty());
    });
}

#[test]
fn fetched_replay_download_failure_then_retry_and_cancel() {
    let paths = temp_paths("community-download");
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-1",
            &fetched_record("lap-fetched-1"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_download_bytes(fixture_clip());
    api.set_download_fail_once(Some(CommunityError::Unavailable("offline".to_owned())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths.clone(),
        secrets,
        api.clone(),
        analytics,
        |entity, cx| {
            entity.update(cx, |app, cx| app.open_lap("lap-fetched-1", cx));
            entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-1", cx));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.store.has_lap("lap-fetched-1"));
                assert!(!app.store.summary("lap-fetched-1").unwrap().has_replay);
                let job = app.fetched_replay_job("lap-fetched-1").unwrap();
                assert!(!job.running);
                assert!(job.error.is_some());
                assert!(app.player.as_ref().unwrap().replay.is_none());
            });
            entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-1", cx));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.store.summary("lap-fetched-1").unwrap().has_replay);
                assert!(app.player.as_ref().unwrap().has_replay);
                let job = app.fetched_replay_job("lap-fetched-1").unwrap();
                assert!(!job.running);
                assert_eq!(job.error, None);
            });
            assert_eq!(api.download_calls().len(), 2);
            assert!(
                paths
                    .data_dir
                    .join("laps/lap-fetched-1/replay.mp4")
                    .is_file()
            );
        },
    );

    let paths = temp_paths("community-download-cancel");
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-2",
            &fetched_record("lap-fetched-2"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_download_bytes(fixture_clip());
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_download_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths.clone(),
        secrets,
        api.clone(),
        analytics,
        |entity, cx| {
            entity.update(cx, |app, cx| app.open_lap("lap-fetched-2", cx));
            entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-2", cx));
            let deadline = Instant::now() + Duration::from_secs(2);
            while api.download_calls().is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            entity.update(cx, |app, cx| app.cancel_download_replay(cx));
            *lock.lock().unwrap() = true;
            condvar.notify_all();
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.store.has_lap("lap-fetched-2"));
                assert!(!app.store.summary("lap-fetched-2").unwrap().has_replay);
                let job = app.fetched_replay_job("lap-fetched-2").unwrap();
                assert!(job.cancelled);
                assert!(!job.running);
            });
        },
    );
}

#[test]
fn publish_two_step_retries_resumes_upload_and_handles_published_without_clip() {
    let paths = temp_paths("community-publish");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("driver_one"),
    );
    let lap_dir = paths.data_dir.join("laps/lap-1");
    fs::write(lap_dir.join("replay.mp4"), b"clip-bytes!!").unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_publish_fail_once(Some(CommunityError::Unavailable("offline".to_owned())));
    api.set_fail_part_once(true);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-1", window, cx));
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::PublishLap));
            assert_eq!(
                app.community.publish.as_ref().unwrap().step,
                community_ui::PublishStep::Metadata
            );
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.community.publish.as_ref().unwrap().step,
                community_ui::PublishStep::Telemetry
            );
        });
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::AutoPublishPrompt));
            let record = app.store.load("lap-1").unwrap();
            assert_eq!(record.published.as_ref().unwrap().id, "lap-server-1234");
            assert_eq!(
                record.published.as_ref().unwrap().account_id.as_deref(),
                Some("account-1")
            );
            assert!(!app.community.without_clip.contains("lap-1"));
            let jobs = app.publish_runtime.jobs();
            let job = jobs
                .iter()
                .find(|job| job.lap_id == "lap-1" && job.kind == PublishKind::Lap)
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert_eq!(job.message.as_deref(), Some("Published with its replay."));
            assert_eq!(job.stage, None);
            assert!(!job.active());
            assert!(!app.publish_runtime.has_active());
        });
        let drafts: Vec<String> = api
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("draft:"))
            .collect();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0], drafts[1]);
        let parts = api.upload_part_calls();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0].0, 1);
        assert_eq!(parts[1].0, 2);
        assert_eq!(parts[2].0, 2);
        assert_eq!(parts[2].1, 4);
        assert_eq!(parts[3].0, 3);
        assert_eq!(api.complete_calls(), vec![12]);
    });

    let paths = temp_paths("community-publish-noclip");
    save_lap(
        &paths,
        "lap-2",
        "Suzuka Circuit",
        "suzuka",
        Some("driver_one"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-2", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.store.load("lap-2").unwrap().published.is_some());
            assert!(app.community.without_clip.contains("lap-2"));
            let job = app
                .publish_runtime
                .jobs()
                .into_iter()
                .find(|job| job.lap_id == "lap-2")
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert_eq!(job.message.as_deref(), Some("Published."));
        });
        assert!(
            !api.calls()
                .iter()
                .any(|call| call.starts_with("begin_clip"))
        );
    });

    let paths = temp_paths("community-publish-gates");
    save_lap(
        &paths,
        "lap-no-track",
        "Suzuka Circuit",
        "",
        Some("driver_one"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-gate",
            &fetched_record("lap-fetched-gate"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-no-track", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| {
            let flow = app.community.publish.as_ref().unwrap();
            assert_eq!(flow.step, community_ui::PublishStep::Metadata);
            assert!(flow.error.as_ref().unwrap().contains("track"));
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-fetched-gate", window, cx)
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.notice_text().unwrap_or_default().contains("read-only"));
        });
        assert!(api.calls().is_empty());
    });
}

#[test]
fn unpublish_confirms_server_deletion_and_keeps_local_lap() {
    let paths = temp_paths("community-unpublish");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-own",
            Some(PublishedRef {
                id: "lap-server-one".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_unpublish_fail_once(Some(CommunityError::Unavailable("offline".to_owned())));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, _| {
            app.community.without_clip.insert("lap-own".to_owned());
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_unpublish_lap("lap-own".to_owned(), window, cx)
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::ConfirmUnpublish));
        });
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::ConfirmUnpublish));
            assert!(app.community.unpublish_error.is_some());
            assert!(app.store.load("lap-own").unwrap().published.is_some());
        });
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.store.load("lap-own").unwrap().published.is_none());
            assert!(app.store.has_lap("lap-own"));
            assert!(app.store.is_published_id_retired("lap-server-one"));
            assert!(!app.community.without_clip.contains("lap-own"));
        });
        assert_eq!(
            api.unpublish_calls(),
            vec!["lap-server-one".to_owned(), "lap-server-one".to_owned()]
        );
    });
}

#[test]
fn expired_suspended_and_unavailable_errors_keep_local_laps() {
    let paths = temp_paths("community-errors-expired");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_browse([Err(CommunityError::Unauthorized)]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(!app.community_signed_in());
            assert!(app.settings.account_email.is_empty());
            assert!(app.store.has_lap("lap-local"));
            assert!(app.notice_text().unwrap_or_default().contains("Sign in"));
        });
    });

    let paths = temp_paths("community-errors-suspended");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_me_fail(Some(CommunityError::AccountSuspended));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.notice_text().unwrap_or_default().contains("suspended"));
            assert!(app.store.has_lap("lap-local"));
        });
    });

    let paths = temp_paths("community-errors-unavailable");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_browse([Err(CommunityError::Unavailable("offline".to_owned()))]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.community_signed_in());
            assert_eq!(app.community.browse_error.as_deref(), Some("offline"));
            assert!(app.store.has_lap("lap-local"));
        });
    });
}

#[test]
fn settings_sync_excludes_local_keys_and_analytics_requires_consent() {
    let paths = temp_paths("community-settings");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_remote_settings(BTreeMap::from([
        ("imperial_units".to_owned(), "true".to_owned()),
        ("telemetry_hud".to_owned(), "false".to_owned()),
        ("account_email".to_owned(), "evil@example.com".to_owned()),
        ("ps5_ip".to_owned(), "10.0.0.1".to_owned()),
        ("analytics_enabled".to_owned(), "true".to_owned()),
        ("gridstats_api_key".to_owned(), "secret".to_owned()),
        ("auto_publish".to_owned(), "true".to_owned()),
        ("auto_publish_prompt_shown".to_owned(), "true".to_owned()),
        ("auto_publish_prompt_pending".to_owned(), "true".to_owned()),
    ]));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let config_path = paths.config_dir.join("settings.json");
    with_community_app(
        paths,
        secrets.clone(),
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            cx.simulate_keystrokes("secondary-4");
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.settings.imperial_units);
                assert!(!app.settings.telemetry_hud);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(!app.settings.analytics_enabled);
                assert!(!app.settings.auto_publish);
                assert!(!app.settings.auto_publish_prompt_shown);
                assert!(!app.settings.auto_publish_prompt_pending);
                assert_eq!(app.settings.account_email, "driver@example.com");
            });
            let saved = fs::read_to_string(&config_path).unwrap();
            assert!(!saved.contains("token_test_value"));
            assert!(api.settings_gets() >= 1);

            entity.update(cx, |app, cx| app.toggle_units(cx));
            cx.simulate_keystrokes("secondary-shift-n");
            drive(&entity, cx);
            let puts = api.settings_puts();
            assert!(!puts.is_empty());
            let last = puts.last().unwrap();
            assert!(last.contains_key("imperial_units"));
            assert!(!last.contains_key("account_email"));
            assert!(!last.contains_key("ps5_ip"));
            assert!(!last.contains_key("analytics_enabled"));
            assert!(!last.contains_key("gridstats_api_key"));
            assert!(!last.contains_key("auto_publish"));
            assert!(!last.contains_key("auto_publish_prompt_shown"));
            assert!(!last.contains_key("auto_publish_prompt_pending"));
            let allowed = lapcraft_app::sync_allowlist();
            assert!(last.keys().all(|key| allowed.contains(key.as_str())));

            entity.update(cx, |app, cx| app.toggle_settings_sync(cx));
            entity.read_with(cx, |app, _| assert!(!app.settings.sync_settings));
            let puts_before = api.settings_puts().len();
            entity.update(cx, |app, cx| app.toggle_units(cx));
            entity.update(cx, |app, cx| app.sync_settings_now(cx));
            drive(&entity, cx);
            assert_eq!(api.settings_puts().len(), puts_before);

            entity.read_with(cx, |app, _| {
                assert!(!app.settings.analytics_enabled);
            });
            assert!(analytics.events().is_empty());
            assert!(analytics.opt_outs() >= 1);

            cx.simulate_keystrokes("secondary-shift-g");
            entity.read_with(cx, |app, _| assert!(app.settings.analytics_enabled));
            assert_eq!(analytics.opt_ins(), 1);
            assert!(analytics.events().is_empty());
            cx.simulate_keystrokes("secondary-1");
            entity.read_with(cx, |_app, _| {
                let events = analytics.events();
                assert_eq!(events.len(), 1);
                assert_eq!(events[0].name, "screen_viewed");
            });
            cx.simulate_keystrokes("secondary-4");
            cx.simulate_keystrokes("secondary-shift-g");
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.analytics_enabled);
                assert_eq!(analytics.events().len(), 2);
            });
            cx.simulate_keystrokes("secondary-shift-g");
            entity.update(cx, |app, cx| {
                app.settings.developer_tools = true;
                app.toggle_analytics_internal(cx);
            });
            cx.simulate_keystrokes("secondary-1");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.analytics_internal, Some(true));
                assert_eq!(analytics.events().len(), 2);
            });
            entity.update(cx, |app, cx| app.toggle_analytics_internal(cx));
            cx.simulate_keystrokes("secondary-4");
            entity.update(cx, |app, cx| app.copy_diagnostics(cx));
            let clipboard = cx.update(|_, cx| {
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default()
            });
            assert!(clipboard.contains("Account: signed in"));
            assert!(clipboard.contains("Settings sync:"));
            assert!(clipboard.contains("Usage analytics:"));
            assert!(clipboard.contains("Analytics internal:"));
            assert!(!clipboard.contains("token_test_value"));
        },
    );
}

#[test]
fn community_links_open_in_browser_without_anonymous_fetch() {
    let paths = temp_paths("community-links");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        let url = "https://lapcraft.jlai.ca/l/lap-1234abcd-0000";
        entity.update(cx, |app, cx| {
            assert!(app.open_community_link(url, cx));
        });
        assert_eq!(cx.opened_url().as_deref(), Some(url));
        assert!(api.calls().is_empty());
        entity.update(cx, |app, cx| {
            assert!(!app.open_community_link("https://example.com/l/lap-1234abcd-0000", cx));
        });
        assert_eq!(cx.opened_url().as_deref(), Some(url));
        entity.read_with(cx, |app, _| {
            assert!(
                app.notice_text()
                    .unwrap_or_default()
                    .contains("not a supported")
            );
        });
        entity.update(cx, |app, cx| {
            assert!(!app.open_community_link("https://lapcraft.jlai.ca/other/lap-1234", cx));
        });
        assert!(api.calls().is_empty());
    });
}

#[test]
fn community_keyboard_shortcuts_and_palette_commands_work_with_field_isolation() {
    let paths = temp_paths("community-keyboard");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        let search_focus = entity.read_with(cx, |app, cx| {
            app.community_search_field.read(cx).focus_handle()
        });
        cx.update(|window, cx| window.focus(&search_focus, cx));
        cx.simulate_keystrokes("y");
        entity.read_with(cx, |app, app_cx| {
            assert_eq!(app.community.tab, CommunityTab::Browse);
            assert_eq!(app.community_search_field.read(app_cx).content(), "y");
        });
        let root_focus = entity.read_with(cx, |app, _| app.focus_handle.clone());
        cx.update(|window, cx| window.focus(&root_focus, cx));
        cx.simulate_keystrokes("y");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.tab, CommunityTab::Yours)
        });

        let labels = filter_palette("");
        for command in [
            PaletteCommand::GoCommunity,
            PaletteCommand::CommunitySignIn,
            PaletteCommand::CommunitySignOut,
            PaletteCommand::CommunityToggleTab,
            PaletteCommand::CycleCommunityKind,
            PaletteCommand::CycleCommunitySort,
            PaletteCommand::RetryCommunity,
            PaletteCommand::LoadMoreCommunity,
            PaletteCommand::PublishLap,
            PaletteCommand::UploadReplay,
            PaletteCommand::UnpublishLap,
            PaletteCommand::DownloadReplay,
            PaletteCommand::RemoveFetchedLap,
            PaletteCommand::ToggleSettingsSync,
            PaletteCommand::ToggleAnalyticsConsent,
            PaletteCommand::ToggleAutoPublish,
            PaletteCommand::RetrySessionPersistence,
            PaletteCommand::CancelUpload,
            PaletteCommand::CancelDownload,
            PaletteCommand::ResendSignInCode,
            PaletteCommand::SyncSettingsNow,
            PaletteCommand::OpenCommunityLapInBrowser,
        ] {
            assert!(
                labels.contains(&command),
                "missing palette command: {command:?}"
            );
        }
        cx.simulate_keystrokes("secondary-k");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.palette_field.update(cx, |field, cx| {
                    field.set_text("toggle usage analytics", window, cx)
                });
            });
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| assert!(app.settings.analytics_enabled));
    });
}

#[test]
fn auto_publish_queues_only_owned_captured_laps_and_retries() {
    let paths = temp_paths("community-auto-publish");
    save_lap(
        &paths,
        "lap-auto",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-other",
        "Suzuka Circuit",
        "suzuka",
        Some("other_driver"),
    );
    save_lap(
        &paths,
        "lap-no-track",
        "Suzuka Circuit",
        "",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, _| {
            app.settings.auto_publish = true;
        });
        entity.update(cx, |app, cx| {
            app.auto_publish_saved_lap("lap-other", cx);
            app.auto_publish_saved_lap("lap-no-track", cx);
        });
        drive(&entity, cx);
        assert!(!app_has_job(&entity, cx, "lap-other"));
        assert!(!app_has_job(&entity, cx, "lap-no-track"));
        assert!(!api.calls().iter().any(|call| call.starts_with("draft:")));
        api.set_publish_fail_once(Some(CommunityError::Unavailable("offline".to_owned())));
        entity.update(cx, |app, cx| {
            app.auto_publish_saved_lap("lap-auto", cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.store.load("lap-auto").unwrap().published.unwrap().id,
                "lap-server-1234"
            );
            assert!(app.community.without_clip.contains("lap-auto"));
            let job = app
                .publish_runtime
                .jobs()
                .into_iter()
                .find(|job| job.lap_id == "lap-auto")
                .unwrap();
            assert_eq!(job.origin, PublishOrigin::Auto);
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert_eq!(job.message.as_deref(), Some("Published."));
            assert_eq!(app.notice_text(), Some("Published automatically."));
            assert_eq!(app.community.status.as_deref(), Some("Published."));
        });
    });
}

fn app_has_job(entity: &Entity<AppState>, cx: &mut VisualTestContext, lap_id: &str) -> bool {
    entity.read_with(cx, |app, _| {
        app.publish_runtime
            .jobs()
            .iter()
            .any(|job| job.lap_id == lap_id)
    })
}

#[test]
fn upload_cancel_resumes_from_recorded_part_via_shortcut() {
    let paths = temp_paths("community-upload-cancel");
    save_lap(
        &paths,
        "lap-up",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let lap_dir = paths.data_dir.join("laps/lap-up");
    fs::write(lap_dir.join("replay.mp4"), b"clip-bytes!!").unwrap();
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-up",
            Some(PublishedRef {
                id: "lap-server-up".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_upload_gate(Some((lock.clone(), condvar.clone())));
        entity.update(cx, |app, cx| {
            app.start_upload_replay("lap-up", None, cx);
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.upload_part_calls().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(api.upload_part_calls().len(), 1);
        entity.read_with(cx, |app, _| {
            let job = app
                .publish_runtime
                .jobs()
                .into_iter()
                .find(|job| job.lap_id == "lap-up")
                .unwrap();
            assert_eq!(job.status, PublishStatus::Running);
            assert_eq!(job.stage, Some(PublishStage::UploadingReplay));
        });
        cx.simulate_keystrokes("secondary-shift-z");
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-up", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Canceled);
            assert!(job.message.as_deref().unwrap().contains("cancelled"));
            assert!(job.upload_state.is_some());
            assert!(app.community.without_clip.contains("lap-up"));
        });
        api.set_upload_gate(None);
        entity.update(cx, |app, cx| {
            app.start_upload_replay("lap-up", None, cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-up", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert_eq!(job.message.as_deref(), Some("Published with its replay."));
            assert!(!app.community.without_clip.contains("lap-up"));
        });
        let parts = api.upload_part_calls();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], (1, 0, 4));
        assert_eq!(parts[1], (1, 0, 4));
        assert_eq!(parts[2], (2, 4, 4));
        assert_eq!(parts[3], (3, 8, 4));
    });
}

#[test]
fn removing_fetched_lap_cancels_in_flight_download() {
    let paths = temp_paths("community-remove-downloading");
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-3",
            &fetched_record("lap-fetched-3"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_download_bytes(fixture_clip());
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_download_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths.clone(),
        secrets,
        api.clone(),
        analytics,
        |entity, cx| {
            entity.update(cx, |app, cx| app.open_lap("lap-fetched-3", cx));
            entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-3", cx));
            let deadline = Instant::now() + Duration::from_secs(2);
            while api.download_calls().is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.request_remove_fetched_lap("lap-fetched-3", window, cx)
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ConfirmRemoveFetched));
            });
            cx.simulate_keystrokes("enter");
            entity.read_with(cx, |app, _| {
                assert!(!app.store.has_lap("lap-fetched-3"));
                assert!(app.community.download.is_none());
                assert!(app.community.download_task.is_none());
                assert!(app.player.is_none());
            });
            *lock.lock().unwrap() = true;
            condvar.notify_all();
            std::thread::sleep(Duration::from_millis(20));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(!app.store.has_lap("lap-fetched-3"));
                assert!(app.community.download.is_none());
                assert!(app.community.download_task.is_none());
            });
            assert!(
                !paths
                    .data_dir
                    .join("laps/lap-fetched-3/replay.mp4")
                    .exists()
            );
        },
    );
}

#[test]
fn sign_out_cancels_in_flight_download_and_restores_signed_out_state() {
    let paths = temp_paths("community-signout-download");
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-4",
            &fetched_record("lap-fetched-4"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_download_bytes(fixture_clip());
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_download_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        entity.update(cx, |app, cx| app.open_lap("lap-fetched-4", cx));
        entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-4", cx));
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.download_calls().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.update(cx, |app, cx| app.sign_out_community(cx));
        entity.read_with(cx, |app, _| {
            assert!(!app.community_signed_in());
            assert!(app.community.download.is_none());
            assert!(app.community.download_task.is_none());
            assert!(app.community.status.as_deref() == Some("Signed out."));
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.sign_out_calls() == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            api.captured_sign_out_token().as_deref(),
            Some("token_test_value")
        );
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        std::thread::sleep(Duration::from_millis(20));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.store.has_lap("lap-fetched-4"));
            assert!(!app.store.summary("lap-fetched-4").unwrap().has_replay);
            assert!(app.community.download.is_none());
            assert_eq!(app.community.status.as_deref(), Some("Signed out."));
        });
    });
}

#[test]
fn failed_settings_push_schedules_dirty_retry() {
    let paths = temp_paths("community-settings-retry");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-4");
        drive(&entity, cx);
        api.set_fail_put_once();
        entity.update(cx, |app, cx| app.toggle_units(cx));
        entity.update(cx, |app, cx| app.sync_settings_now(cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.settings.imperial_units);
            assert!(
                app.community
                    .status
                    .as_deref()
                    .is_some_and(|status| status.contains("failed"))
            );
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_some());
        });
        assert_eq!(api.settings_put_attempts(), 1);
        assert!(api.settings_puts().is_empty());
        std::thread::sleep(Duration::from_millis(900));
        drive(&entity, cx);
        assert_eq!(api.settings_put_attempts(), 2);
        let puts = api.settings_puts();
        assert_eq!(puts.len(), 1);
        assert_eq!(
            puts[0].get("imperial_units").map(String::as_str),
            Some("true")
        );
        entity.read_with(cx, |app, _| {
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_none());
        });
    });
}

#[test]
fn settings_changes_during_in_flight_sync_are_preserved_and_resynced() {
    let paths = temp_paths("community-settings-inflight");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_remote_settings(BTreeMap::from([(
        "default_playback_speed".to_owned(),
        "2.0".to_owned(),
    )]));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        entity.update(cx, |app, _| {
            app.community.account_profile = Some(AccountProfile {
                id: "account-1".to_owned(),
                email: "driver@example.com".to_owned(),
                psn: Some("owner_psn".to_owned()),
            });
        });
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_settings_gate(Some((lock.clone(), condvar.clone())));
        entity.update(cx, |app, cx| app.sync_settings_now(cx));
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.settings_gets() == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(api.settings_gets(), 1);
        entity.update(cx, |app, cx| app.set_default_speed(1.5, cx));
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.settings.default_playback_speed, 1.5);
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_some());
            assert!(
                app.community
                    .status
                    .as_deref()
                    .is_some_and(|status| status.contains("Syncing again"))
            );
        });
        api.set_settings_gate(None);
        std::thread::sleep(Duration::from_millis(900));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.settings.default_playback_speed, 1.5);
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_none());
        });
        let puts = api.settings_puts();
        assert_eq!(puts.len(), 1);
        assert_eq!(
            puts[0].get("default_playback_speed").map(String::as_str),
            Some("1.5")
        );
    });
}

#[test]
fn settings_sync_disconnect_clears_task_state_and_restores_sync() {
    let paths = temp_paths("community-settings-disconnect");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        entity.update(cx, |app, _| {
            app.community.account_profile = Some(AccountProfile {
                id: "account-1".to_owned(),
                email: "driver@example.com".to_owned(),
                psn: Some("owner_psn".to_owned()),
            });
        });
        api.set_panic_settings_once();
        entity.update(cx, |app, cx| app.sync_settings_now(cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.community.sync_task.is_none());
            assert!(!app.community.sync_running);
            assert!(app.community.sync_snapshot.is_none());
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_some());
            assert!(
                app.community
                    .status
                    .as_deref()
                    .is_some_and(|status| status.contains("stopped unexpectedly"))
            );
        });
        assert_eq!(api.settings_gets(), 1);
        std::thread::sleep(Duration::from_millis(900));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.community.sync_task.is_none());
            assert!(!app.community.sync_running);
            assert!(app.settings_sync.pending_delay_ms(u64::MAX).is_none());
        });
        assert_eq!(api.settings_gets(), 2);
    });
}

#[test]
fn analytics_consent_toggle_in_ui_revokes_and_resumes() {
    let paths = temp_paths("community-analytics-ui");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api, analytics.clone(), |entity, cx| {
        cx.simulate_keystrokes("secondary-4");
        assert!(analytics.events().is_empty());
        cx.simulate_keystrokes("secondary-shift-g");
        entity.read_with(cx, |app, _| assert!(app.settings.analytics_enabled));
        assert_eq!(analytics.opt_ins(), 1);
        assert!(analytics.events().is_empty());
        cx.simulate_keystrokes("secondary-1");
        assert_eq!(analytics.events().len(), 1);
        cx.simulate_keystrokes("secondary-4");
        assert_eq!(analytics.events().len(), 2);
        cx.simulate_keystrokes("secondary-shift-g");
        entity.read_with(cx, |app, _| assert!(!app.settings.analytics_enabled));
        cx.simulate_keystrokes("secondary-1");
        assert_eq!(analytics.events().len(), 2);
        cx.simulate_keystrokes("secondary-k");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.palette_field.update(cx, |field, cx| {
                    field.set_text("toggle usage analytics", window, cx)
                });
            });
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| assert!(app.settings.analytics_enabled));
        assert_eq!(analytics.opt_ins(), 2);
        cx.simulate_keystrokes("secondary-1");
        assert_eq!(analytics.events().len(), 3);
        entity.update(cx, |app, cx| {
            app.settings.developer_tools = true;
            app.toggle_analytics_internal(cx);
        });
        cx.simulate_keystrokes("secondary-4");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.settings.analytics_internal, Some(true));
        });
        assert_eq!(analytics.events().len(), 3);
    });
}

#[test]
fn community_shortcuts_guard_overlay_and_player_and_toggle_auto_publish() {
    let paths = temp_paths("community-shortcut-guards");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        let requests_before = api.browse_queries().len();
        cx.simulate_keystrokes("f1");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::Help));
        });
        cx.simulate_keystrokes("secondary-shift-h");
        cx.simulate_keystrokes("secondary-shift-f");
        cx.simulate_keystrokes("secondary-shift-r");
        entity.read_with(cx, |app, _| {
            assert!(!app.settings.auto_publish);
            assert_eq!(app.community.browse_kind, None);
            assert_eq!(api.browse_queries().len(), requests_before);
        });
        cx.simulate_keystrokes("escape");
        entity.update(cx, |app, cx| app.open_lap("lap-local", cx));
        entity.read_with(cx, |app, _| {
            assert!(app.player.is_some());
        });
        cx.simulate_keystrokes("secondary-shift-h");
        cx.simulate_keystrokes("secondary-shift-f");
        cx.simulate_keystrokes("secondary-shift-r");
        entity.read_with(cx, |app, _| {
            assert!(!app.settings.auto_publish);
            assert_eq!(app.community.browse_kind, None);
            assert_eq!(api.browse_queries().len(), requests_before);
        });
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("secondary-shift-h");
        entity.read_with(cx, |app, _| assert!(app.settings.auto_publish));
    });
}

#[test]
fn resend_code_shortcut_clears_code_and_requests_new_code() {
    let paths = temp_paths("community-resend-code");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        set_field(
            &entity,
            cx,
            |app| &mut app.community_email_field,
            "driver@example.com",
        );
        cx.update(|_window, cx| {
            entity.update(cx, |app, cx| app.submit_community_email(cx));
        });
        drive(&entity, cx);
        set_field(&entity, cx, |app| &mut app.community_code_field, "123456");
        cx.simulate_keystrokes("secondary-shift-2");
        drive(&entity, cx);
        entity.read_with(cx, |app, cx| {
            assert!(app.community.email_sent);
            assert_eq!(app.community_code_field.read(cx).content(), "");
        });
        let code_requests = api
            .calls()
            .iter()
            .filter(|call| call.starts_with("request_code:"))
            .count();
        assert_eq!(code_requests, 2);
    });
}

#[test]
fn in_flight_unpublish_after_sign_out_keeps_local_ref() {
    let paths = temp_paths("community-unpublish-cancel");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-own",
            Some(PublishedRef {
                id: "lap-server-cancel".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_unpublish_gate(Some((lock.clone(), condvar.clone())));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_unpublish_lap("lap-own".to_owned(), window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.unpublish_calls().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(api.unpublish_calls().len(), 1);
        entity.update(cx, |app, cx| app.sign_out_community(cx));
        entity.read_with(cx, |app, _| {
            assert!(!app.community_signed_in());
            assert!(app.store.load("lap-own").unwrap().published.is_some());
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        std::thread::sleep(Duration::from_millis(50));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let record = app.store.load("lap-own").unwrap();
            assert_eq!(record.published.as_ref().unwrap().id, "lap-server-cancel");
            assert!(app.store.has_lap("lap-own"));
            assert!(!app.store.is_published_id_retired("lap-server-cancel"));
            assert_eq!(
                app.library[0].published_state.status(),
                PublishedStatus::PublishedSignedOut
            );
            assert_eq!(app.notice_text(), Some("Signed out."));
        });
    });
}

#[test]
fn cancel_download_shortcut_works_while_player_is_open() {
    let paths = temp_paths("community-download-cancel-player");
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            "lap-fetched-5",
            &fetched_record("lap-fetched-5"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    api.set_download_bytes(fixture_clip());
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_download_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        entity.update(cx, |app, cx| app.open_lap("lap-fetched-5", cx));
        entity.update(cx, |app, cx| app.start_download_replay("lap-fetched-5", cx));
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.download_calls().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(entity.read_with(cx, |app, _| app.player.is_some()));
        cx.simulate_keystrokes("secondary-shift-q");
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app.fetched_replay_job("lap-fetched-5").unwrap();
            assert!(job.cancelled);
            assert!(!job.running);
            assert!(app.store.has_lap("lap-fetched-5"));
            assert!(!app.store.summary("lap-fetched-5").unwrap().has_replay);
            assert!(!app.player.as_ref().unwrap().has_replay);
        });
    });
}

#[test]
fn in_flight_publish_after_sign_out_rejects_stale_completion() {
    let paths = temp_paths("community-publish-signout");
    save_lap(
        &paths,
        "lap-pub",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_publish_gate(Some((lock.clone(), condvar.clone())));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-pub", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !api.calls().iter().any(|call| call.starts_with("publish:"))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-pub", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Running);
            assert_eq!(job.account_id.as_deref(), Some("account-1"));
            assert!(job.server_id.as_deref().unwrap().starts_with("lap-"));
        });
        entity.update(cx, |app, cx| app.sign_out_community(cx));
        entity.read_with(cx, |app, _| {
            assert!(!app.community_signed_in());
            assert!(app.publish_runtime.has_active());
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let finished = entity.read_with(cx, |app, _| {
                app.latest_job_for_lap("lap-pub", Some(PublishKind::Lap))
                    .is_some_and(|job| job.status == PublishStatus::Failed)
            });
            if finished || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let record = app.store.load("lap-pub").unwrap();
            assert!(record.published.is_none());
            let job = app
                .latest_job_for_lap("lap-pub", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Failed);
            assert_eq!(
                job.message.as_deref(),
                Some("Account changed. Publish again.")
            );
            assert_eq!(job.account_id.as_deref(), Some("account-1"));
            assert_eq!(app.notice_text(), Some("Account changed. Publish again."));
        });
        assert!(
            !api.calls()
                .iter()
                .any(|call| call.starts_with("begin_clip") || call.starts_with("complete_clip"))
        );
    });
}

#[test]
fn publish_failure_retries_reuses_reserved_id_and_retry_job() {
    let paths = temp_paths("community-publish-retry-id");
    save_lap(
        &paths,
        "lap-retry",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_publish_fail_always(Some(CommunityError::Unavailable("offline".to_owned())));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-retry", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        let (job_id, reserved) = entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-retry", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Failed);
            assert_eq!(job.message.as_deref(), Some("offline"));
            assert!(app.notice_text().unwrap_or_default().contains("offline"));
            (job.id, job.server_id.unwrap())
        });
        let drafts: Vec<String> = api
            .calls()
            .into_iter()
            .filter_map(|call| call.strip_prefix("draft:").map(str::to_owned))
            .collect();
        assert_eq!(
            drafts,
            vec![reserved.clone(), reserved.clone(), reserved.clone()]
        );
        api.set_publish_fail_always(None);
        entity.update(cx, |app, cx| {
            app.retry_publish_job("lap-retry", Some(PublishKind::Lap), cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app.publish_runtime.job(&job_id).unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert_eq!(job.server_id.as_deref(), Some(reserved.as_str()));
            assert_eq!(
                app.store.load("lap-retry").unwrap().published.unwrap().id,
                "lap-server-1234"
            );
        });
        let drafts: Vec<String> = api
            .calls()
            .into_iter()
            .filter_map(|call| call.strip_prefix("draft:").map(str::to_owned))
            .collect();
        assert_eq!(drafts.len(), 4);
        assert!(drafts.iter().all(|draft| draft == &reserved));
    });
}

#[test]
fn auto_publish_skips_missing_telemetry_and_dedupes_active_job() {
    let paths = temp_paths("community-auto-notices");
    save_lap(
        &paths,
        "lap-auto-wait",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-no-telemetry",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::remove_file(paths.data_dir.join("laps/lap-no-telemetry/lap.gt7lap")).unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, _| {
            app.settings.auto_publish = true;
        });
        entity.update(cx, |app, cx| {
            app.auto_publish_saved_lap("lap-no-telemetry", cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(
                !app.publish_runtime
                    .jobs()
                    .iter()
                    .any(|job| job.lap_id == "lap-no-telemetry")
            );
        });
        assert!(!api.calls().iter().any(|call| call.starts_with("draft:")));
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_publish_gate(Some((lock.clone(), condvar.clone())));
        entity.update(cx, |app, cx| {
            app.auto_publish_saved_lap("lap-auto-wait", cx);
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while !api.calls().iter().any(|call| call.starts_with("publish:"))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        let first_id = entity.read_with(cx, |app, _| {
            app.latest_job_for_lap("lap-auto-wait", Some(PublishKind::Lap))
                .unwrap()
                .id
        });
        entity.update(cx, |app, cx| {
            app.auto_publish_saved_lap("lap-auto-wait", cx);
        });
        entity.read_with(cx, |app, _| {
            let jobs: Vec<_> = app
                .publish_runtime
                .jobs()
                .into_iter()
                .filter(|job| job.lap_id == "lap-auto-wait")
                .collect();
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0].id, first_id);
        });
        assert_eq!(
            api.calls()
                .iter()
                .filter(|call| call.starts_with("draft:"))
                .count(),
            1
        );
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.store.load("lap-auto-wait").unwrap().published.is_some());
        });
    });
}

#[test]
fn cancel_fetch_while_in_flight_clears_task_and_ignores_completion() {
    let paths = temp_paths("community-fetch-cancel");
    let id = "lap-fetched-cancel";
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_fetched(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    });
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_fetch_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths,
        secrets,
        api.clone(),
        analytics.clone(),
        |entity, cx| {
            cx.simulate_keystrokes("secondary-2");
            drive(&entity, cx);
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.request_fetch_board_lap(
                        board_lap(id, "Suzuka Circuit", 95_842),
                        window,
                        cx,
                    );
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::FetchLap))
            });
            cx.simulate_keystrokes("enter");
            let deadline = Instant::now() + Duration::from_secs(2);
            while !api.calls().iter().any(|call| call.starts_with("fetch:"))
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(2));
            }
            entity.read_with(cx, |app, _| {
                assert!(app.community.fetch_running);
                assert!(app.community.fetch_task.is_some());
                assert!(app.community.fetch_cancel.is_some());
            });
            cx.simulate_keystrokes("escape");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert!(!app.community.fetch_running);
                assert!(app.community.fetch_task.is_none());
                assert!(app.community.fetch_cancel.is_none());
                assert!(app.community.fetch.is_none());
            });
            *lock.lock().unwrap() = true;
            condvar.notify_all();
            std::thread::sleep(Duration::from_millis(20));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(!app.store.has_lap(id));
                assert!(app.player.is_none());
                assert_eq!(app.overlay, None);
                assert!(app.community.fetch_task.is_none());
                assert!(app.community.fetch.is_none());
                assert!(
                    !analytics
                        .events()
                        .iter()
                        .any(|event| event.name == "lap_fetched")
                );
            });
        },
    );
}

#[test]
fn switching_section_cancels_in_flight_fetch() {
    let paths = temp_paths("community-fetch-section-cancel");
    let id = "lap-fetched-section-cancel";
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_fetched(FetchedLap {
        id: id.to_owned(),
        record: fetched_record(id),
        telemetry: encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    });
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_fetch_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_fetch_board_lap(board_lap(id, "Suzuka Circuit", 95_842), window, cx);
            });
        });
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !api.calls().iter().any(|call| call.starts_with("fetch:"))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        cx.simulate_keystrokes("secondary-1");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.section, Section::Library);
            assert_eq!(app.overlay, None);
            assert!(!app.community.fetch_running);
            assert!(app.community.fetch_task.is_none());
            assert!(app.community.fetch_cancel.is_none());
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        std::thread::sleep(Duration::from_millis(20));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(!app.store.has_lap(id));
            assert!(app.player.is_none());
            assert!(app.community.fetch.is_none());
        });
    });
}

#[test]
fn changing_browse_filter_while_request_in_flight_uses_latest_query_result() {
    let paths = temp_paths("community-browse-race");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_browse([
        Ok(BoardPage {
            laps: vec![board_lap("lap-current", "Suzuka Circuit", 90_000)],
            next: None,
        }),
        Ok(BoardPage {
            laps: vec![board_lap("lap-stale", "Suzuka Circuit", 91_000)],
            next: None,
        }),
    ]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_browse_gate(Some((lock.clone(), condvar.clone())));
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.browse_queries().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(api.browse_queries()[0].sort, BoardSort::Fastest);
        cx.simulate_keystrokes("secondary-shift-k");
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.browse_queries().len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.browse_sort, BoardSort::Newest);
            assert!(app.community.browse_task.is_none());
            assert!(!app.community.browse_loading);
            let ids: Vec<&str> = app
                .community
                .browse_laps
                .iter()
                .map(|lap| lap.id.as_str())
                .collect();
            assert_eq!(ids, vec!["lap-current"]);
        });
        let queries = api.browse_queries();
        assert_eq!(queries.len(), 2);
        assert_eq!(queries[1].sort, BoardSort::Newest);
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        std::thread::sleep(Duration::from_millis(20));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let ids: Vec<&str> = app
                .community
                .browse_laps
                .iter()
                .map(|lap| lap.id.as_str())
                .collect();
            assert_eq!(ids, vec!["lap-current"]);
        });
    });
}

#[test]
fn fetched_lap_ui_blocks_replay_import_replace_and_remove() {
    let paths = temp_paths("community-fetched-replay-guard");
    let id = "lap-fetched-guard";
    let store = LapStore::new(&paths.data_dir);
    store
        .write_fetched(
            id,
            &fetched_record(id),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let dir = paths.data_dir.join("laps").join(id);
    fs::write(dir.join("replay.mp4"), b"downloaded-clip").unwrap();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths.clone(), secrets, api, analytics, |entity, cx| {
        entity.update(cx, |app, cx| app.open_lap(id, cx));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                assert!(matches!(app.replay_target_lap(cx), Err(())));
                assert!(app.notice_text().unwrap_or_default().contains("read-only"));
                app.start_replay_import_with_screen(id, source.clone(), cx);
                assert!(app.replay_job.is_none());
                assert!(app.replay_screen.is_none());
                app.open_paths(std::slice::from_ref(&source), window, cx);
                assert!(app.replay_job.is_none());
                assert!(app.overlay.is_none());
                app.palette_remove_replay(window, cx);
                app.remove_replay_for_lap(id, cx);
                assert!(app.replay_screen.is_none());
            });
        });
        cx.simulate_keystrokes("r");
        entity.read_with(cx, |app, _| {
            assert!(app.replay_job.is_none());
            assert!(app.replay_screen.is_none());
            assert!(app.notice_text().unwrap_or_default().contains("read-only"));
        });
        assert_eq!(
            fs::read(dir.join("replay.mp4")).unwrap(),
            b"downloaded-clip"
        );
        assert!(!dir.join("source.mp4").exists());
    });
}

#[test]
fn retry_persistence_palette_saves_session_after_storage_recovers() {
    let paths = temp_paths("community-retry-persistence");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::failing());
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets.clone(), api, analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        sign_in_via_code(&entity, cx, "driver@example.com", "123456");
        entity.read_with(cx, |app, _| {
            assert!(app.community_signed_in());
            assert!(app.community_session.status().cannot_be_remembered());
        });
        assert_eq!(secrets.get(ACCOUNT_SESSION_TOKEN).unwrap(), None);
        secrets.set_failing(false);
        let focus = entity.read_with(cx, |app, _| app.focus_handle.clone());
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.simulate_keystrokes("secondary-k");
        entity.read_with(cx, |app, _| assert_eq!(app.overlay, Some(Overlay::Palette)));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.palette_field.update(cx, |field, cx| {
                    field.set_text("retry saving sign-in", window, cx)
                });
            });
        });
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| {
            assert!(app.community_session.status().remembered);
            assert_eq!(app.notice_text(), Some("Sign-in saved securely."));
        });
        assert_eq!(
            secrets.get(ACCOUNT_SESSION_TOKEN).unwrap().as_deref(),
            Some("token_test_value")
        );
    });
}

#[test]
fn delete_confirmation_copy_mentions_published_server_copy() {
    let published = delete_confirmation_text("1:30.000 · Suzuka Circuit · Test Car", true);
    assert!(published.contains("It stays in the community until you unpublish it."));
    assert_eq!(published.matches("unpublish").count(), 1);
    assert!(!published.contains("The published copy stays on the community server"));
    let elsewhere =
        delete_confirmation_text_for("1:30.000 · Suzuka Circuit · Test Car", false, true, true);
    assert!(elsewhere.contains("It stays in the community under the account that published it."));
    let signed_out =
        delete_confirmation_text_for("1:30.000 · Suzuka Circuit · Test Car", false, false, true);
    assert!(signed_out.contains("It stays in the community under the account that published it."));
    let local = delete_confirmation_text("1:30.000 · Suzuka Circuit · Test Car", false);
    assert!(!local.contains("community server"));
}

#[test]
fn auto_publish_defaults_off_and_settings_toggle_persists() {
    let paths = temp_paths("community-auto-settings");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let settings_path = paths.config_dir.join("settings.json");
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-4");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| assert!(!app.settings.auto_publish));
        entity.update(cx, |app, cx| app.toggle_auto_publish(cx));
        entity.read_with(cx, |app, _| assert!(app.settings.auto_publish));
        assert!(
            fs::read_to_string(&settings_path)
                .unwrap()
                .contains("\"auto_publish\": true")
        );
        entity.update(cx, |app, cx| app.toggle_auto_publish(cx));
        entity.read_with(cx, |app, _| assert!(!app.settings.auto_publish));
    });
}

#[test]
fn account_identity_backfills_missing_id_and_surfaces_unavailable_retry() {
    let paths = temp_paths("identity-retry");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-own",
            Some(PublishedRef {
                id: "lap-server-1".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_me_fail(Some(CommunityError::Unavailable("offline".to_owned())));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths,
        secrets.clone(),
        api.clone(),
        analytics,
        |entity, cx| {
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.community_signed_in());
                assert_eq!(app.community_session.account_id(), None);
                assert_eq!(app.community.identity_error.as_deref(), Some("offline"));
                assert!(!app.library[0].published_here);
            });
            api.set_me_fail(None);
            entity.update(cx, |app, cx| app.retry_identity(cx));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.community_session.account_id().as_deref(),
                    Some("account-1")
                );
                assert_eq!(app.community.identity_error, None);
                assert!(app.library[0].published_here);
                assert!(!app.library[0].published_elsewhere);
            });
            assert_eq!(
                secrets
                    .get(lapcraft_app::ACCOUNT_ID_KEY)
                    .unwrap()
                    .as_deref(),
                Some("account-1")
            );
        },
    );
}

#[test]
fn account_identity_unauthorized_clears_token_and_keeps_local_library() {
    let paths = temp_paths("identity-unauthorized");
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_me_fail(Some(CommunityError::Unauthorized));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(!app.community_signed_in());
            assert_eq!(app.community_session.token(), None);
            assert_eq!(app.community_session.account_id(), None);
            assert!(app.store.has_lap("lap-local"));
            assert!(
                app.library
                    .iter()
                    .any(|summary| summary.lap_id == "lap-local")
            );
        });
    });
}

#[test]
fn yours_loads_every_page_and_binds_legacy_ref_from_the_own_list() {
    let paths = temp_paths("yours-pages");
    save_lap(
        &paths,
        "local-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "local-1",
            Some(PublishedRef {
                id: "lap-1".to_owned(),
                published_at: Some("2026-12-11T20:00:00Z".to_owned()),
                account_id: None,
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_own_pages([
        Ok(BoardPage {
            laps: vec![board_lap("lap-1", "Suzuka Circuit", 95_842)],
            next: Some("cursor-1".to_owned()),
        }),
        Ok(BoardPage {
            laps: vec![board_lap("lap-2", "Monza", 96_000)],
            next: None,
        }),
    ]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.select_community_tab(CommunityTab::Yours, cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.yours_rows.len(), 2);
            assert_eq!(app.community.yours_rows[0].id, "lap-1");
            assert_eq!(app.community.yours_rows[1].id, "lap-2");
            assert_eq!(
                app.yours_local_for("lap-1")
                    .map(|summary| summary.lap_id.as_str()),
                Some("local-1")
            );
            assert!(app.yours_local_for("lap-2").is_none());
            let record = app.store.load("local-1").unwrap();
            let published = record.published.unwrap();
            assert_eq!(published.account_id.as_deref(), Some("account-1"));
            assert_eq!(
                published.published_at.as_deref(),
                Some("2026-12-12T00:00:00Z")
            );
            let summary = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "local-1")
                .unwrap();
            assert!(summary.published_here);
            assert!(!summary.published_elsewhere);
        });
        assert_eq!(api.own_cursors(), vec![None, Some("cursor-1".to_owned())]);
    });
}

#[test]
fn yours_download_restores_own_lap_as_captured_and_opens_it() {
    let paths = temp_paths("yours-download");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_own_pages([Ok(BoardPage {
        laps: vec![board_lap("lap-1", "Suzuka Circuit", 95_842)],
        next: None,
    })]);
    api.set_fetched(FetchedLap {
        id: "lap-1".to_owned(),
        record: fetched_record("lap-1"),
        telemetry: encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    });
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.select_community_tab(CommunityTab::Yours, cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.community.yours_rows.len(), 1);
            assert!(app.yours_local_for("lap-1").is_none());
        });
        entity.update(cx, |app, cx| app.download_own_lap("lap-1", cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let record = app.store.load("lap-1").unwrap();
            assert_eq!(record.origin, LapOrigin::Captured);
            assert_eq!(record.schema_version, 4);
            assert_eq!(
                record.published.as_ref().unwrap().account_id.as_deref(),
                Some("account-1")
            );
            assert_eq!(
                record.published.as_ref().unwrap().published_at.as_deref(),
                Some("2026-12-12T00:00:00Z")
            );
            assert_eq!(
                app.player.as_ref().map(|player| player.lap_id.as_str()),
                Some("lap-1")
            );
            assert!(
                app.library
                    .iter()
                    .any(|summary| summary.lap_id == "lap-1" && summary.published_here)
            );
        });
    });
}

#[test]
fn yours_unpublish_clears_local_ref_and_reloads_server_list() {
    let paths = temp_paths("yours-unpublish");
    save_lap(
        &paths,
        "local-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "local-1",
            Some(PublishedRef {
                id: "lap-1".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_own_pages([Ok(BoardPage {
        laps: vec![board_lap("lap-1", "Suzuka Circuit", 95_842)],
        next: None,
    })]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.select_community_tab(CommunityTab::Yours, cx);
        });
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_unpublish_selected(window, cx));
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::ConfirmUnpublish));
        });
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.store.load("local-1").unwrap().published.is_none());
            assert!(!app.library[0].published_here);
        });
        assert_eq!(api.unpublish_calls(), vec!["lap-1".to_owned()]);
        assert!(api.own_cursors().len() >= 2);
    });
}

#[test]
fn library_survives_sign_out_and_account_switch_including_fetched_laps() {
    let paths = temp_paths("library-account-switch");
    save_lap(
        &paths,
        "lap-a",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-a",
            Some(PublishedRef {
                id: "server-a".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("acct-a".to_owned()),
            }),
        )
        .unwrap();
    store
        .write_fetched(
            "lap-fetched",
            &fetched_record("lap-fetched"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    secrets.set(lapcraft_app::ACCOUNT_ID_KEY, "acct-b").unwrap();
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths.clone(),
        secrets,
        api.clone(),
        analytics,
        |entity, cx| {
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.library.len(), 2);
                let captured = app
                    .library
                    .iter()
                    .find(|summary| summary.lap_id == "lap-a")
                    .unwrap();
                assert!(!captured.published_here);
                assert!(captured.published_elsewhere);
                let fetched = app
                    .library
                    .iter()
                    .find(|summary| summary.lap_id == "lap-fetched")
                    .unwrap();
                assert_eq!(fetched.origin, LapOrigin::Fetched);
                assert!(!fetched.published_here);
                assert!(!fetched.published_elsewhere);
            });
            entity.update(cx, |app, cx| app.sign_out_community(cx));
            entity.read_with(cx, |app, _| {
                assert_eq!(app.library.len(), 2);
                assert!(app.store.has_lap("lap-a"));
                assert!(app.store.has_lap("lap-fetched"));
                assert!(
                    app.library
                        .iter()
                        .all(|summary| !summary.published_here && !summary.published_elsewhere)
                );
            });
            api.set_profile_id("acct-a");
            sign_in_via_code(&entity, cx, "driver@example.com", "123456");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.library.len(), 2);
                let captured = app
                    .library
                    .iter()
                    .find(|summary| summary.lap_id == "lap-a")
                    .unwrap();
                assert!(captured.published_here);
                assert!(!captured.published_elsewhere);
                assert!(app.library.iter().any(|summary| {
                    summary.lap_id == "lap-fetched" && summary.origin == LapOrigin::Fetched
                }));
            });
        },
    );
}

#[test]
fn published_by_another_account_has_no_publish_unpublish_or_upload_actions() {
    let paths = temp_paths("other-account-actions");
    save_lap(
        &paths,
        "lap-a",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-a",
            Some(PublishedRef {
                id: "server-a".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("acct-a".to_owned()),
            }),
        )
        .unwrap();
    fs::write(paths.data_dir.join("laps/lap-a/replay.mp4"), b"clip").unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    secrets.set(lapcraft_app::ACCOUNT_ID_KEY, "acct-b").unwrap();
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-a", window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(
                app.notice_text()
                    .unwrap_or_default()
                    .contains("another account")
            );
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_unpublish_lap("lap-a".to_owned(), window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(
                app.notice_text()
                    .unwrap_or_default()
                    .contains("not published from this account")
            );
        });
        entity.update(cx, |app, cx| app.start_upload_replay("lap-a", None, cx));
        entity.read_with(cx, |app, _| {
            assert!(
                app.notice_text()
                    .unwrap_or_default()
                    .contains("not published from this account")
            );
            assert!(!app.publish_runtime.has_active());
        });
        assert!(api.calls().is_empty());
    });
}

#[test]
fn own_published_lap_without_replay_downloads_but_unpublished_captured_does_not() {
    let paths = temp_paths("own-replay-download");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(&paths, "lap-local", "Monza", "monza", Some("owner_psn"));
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-own",
            Some(PublishedRef {
                id: "server-7".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_download_bytes(fixture_clip());
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(
        paths.clone(),
        secrets,
        api.clone(),
        analytics,
        |entity, cx| {
            drive(&entity, cx);
            entity.update(cx, |app, cx| app.open_lap("lap-local", cx));
            entity.update(cx, |app, cx| app.start_download_replay("lap-local", cx));
            entity.read_with(cx, |app, _| {
                assert!(
                    app.notice_text()
                        .unwrap_or_default()
                        .contains("published by this account")
                );
            });
            entity.update(cx, |app, cx| app.open_lap("lap-own", cx));
            entity.update(cx, |app, cx| app.start_download_replay("lap-own", cx));
            drive(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(
                    app.store
                        .summary_with_account("lap-own", Some("account-1"))
                        .unwrap()
                        .has_replay
                );
                assert!(app.player.as_ref().unwrap().has_replay);
            });
            assert_eq!(api.download_calls(), vec!["server-7".to_owned()]);
            assert!(paths.data_dir.join("laps/lap-own/replay.mp4").is_file());
        },
    );
}

#[test]
fn upload_replay_checks_account_identity_before_owner_gate_and_retries() {
    let paths = temp_paths("upload-identity");
    save_lap(
        &paths,
        "lap-up",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-up/replay.mp4"),
        b"clip-bytes!!",
    )
    .unwrap();
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-up",
            Some(PublishedRef {
                id: "lap-server-up".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_me_fail(Some(CommunityError::Unavailable("offline".to_owned())));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(ACCOUNT_SESSION_TOKEN, "token_test_value")
        .unwrap();
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        entity.update(cx, |app, cx| app.start_upload_replay("lap-up", None, cx));
        entity.read_with(cx, |app, _| {
            assert_eq!(app.notice_text(), Some("Checking your account. Try again."));
            assert!(!app.publish_runtime.has_active());
            assert_eq!(app.community_session.account_id(), None);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(!app.publish_runtime.has_active());
            assert_eq!(app.community.identity_error.as_deref(), Some("offline"));
            assert!(!app.library[0].published_here);
        });
        assert!(
            !api.calls()
                .iter()
                .any(|call| call.starts_with("begin_clip"))
        );
        api.set_me_fail(None);
        entity.update(cx, |app, cx| app.retry_identity(cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.community_session.account_id().as_deref(),
                Some("account-1")
            );
            assert!(app.library[0].published_here);
        });
        entity.update(cx, |app, cx| app.start_upload_replay("lap-up", None, cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-up", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
        });
        assert!(
            api.calls()
                .iter()
                .any(|call| call.starts_with("begin_clip"))
        );
    });
}

#[test]
fn yours_status_uses_server_row_replay_flag_for_missing_local_copy() {
    let paths = temp_paths("yours-status");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let mut without_clip = board_lap("lap-2", "Monza", 96_000);
    without_clip.has_clip = false;
    api.set_own_pages([Ok(BoardPage {
        laps: vec![board_lap("lap-1", "Suzuka Circuit", 95_842), without_clip],
        next: None,
    })]);
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.select_community_tab(CommunityTab::Yours, cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let rows = &app.community.yours_rows;
            assert_eq!(rows.len(), 2);
            assert_eq!(
                app.yours_row_status(&rows[0], None),
                "Replay available on the community."
            );
            assert_eq!(
                app.yours_row_status(&rows[1], None),
                "Published without a replay."
            );
        });
    });
}

#[test]
fn auto_publish_prompt_appears_once_after_manual_publish_and_enter_turns_on() {
    let paths = temp_paths("auto-prompt-accept");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-2",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let settings_path = paths.config_dir.join("settings.json");
    let app_paths = paths.clone();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-1", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::AutoPublishPrompt));
            assert!(!app.settings.auto_publish);
            assert!(app.settings.auto_publish_prompt_pending);
            assert!(!app.settings.auto_publish_prompt_shown);
        });
        let saved = fs::read_to_string(&settings_path).unwrap();
        assert!(saved.contains("\"auto_publish_prompt_pending\": true"));
        assert!(!saved.contains("\"auto_publish\": true"));
        cx.simulate_keystrokes("enter");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.settings.auto_publish);
            assert!(app.settings.auto_publish_prompt_shown);
            assert!(!app.settings.auto_publish_prompt_pending);
        });
        let saved = fs::read_to_string(&settings_path).unwrap();
        assert!(saved.contains("\"auto_publish\": true"));
        save_lap(
            &app_paths,
            "lap-3",
            "Suzuka Circuit",
            "suzuka",
            Some("owner_psn"),
        );
        entity.update(cx, |app, _| app.refresh_library());
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-3", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.settings.auto_publish);
            assert!(!app.settings.auto_publish_prompt_pending);
            assert_eq!(
                app.publish_runtime
                    .jobs()
                    .iter()
                    .filter(|job| job.status == PublishStatus::Succeeded)
                    .count(),
                2
            );
        });
    });
}

#[test]
fn auto_publish_prompt_escape_dismisses_and_never_asks_again() {
    let paths = temp_paths("auto-prompt-dismiss");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-2",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let settings_path = paths.config_dir.join("settings.json");
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-1", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::AutoPublishPrompt));
        });
        cx.simulate_keystrokes("escape");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(!app.settings.auto_publish);
            assert!(app.settings.auto_publish_prompt_shown);
            assert!(!app.settings.auto_publish_prompt_pending);
        });
        let saved = fs::read_to_string(&settings_path).unwrap();
        assert!(saved.contains("\"auto_publish_prompt_shown\": true"));
        assert!(!saved.contains("\"auto_publish\": true"));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-2", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(!app.settings.auto_publish);
            assert!(!app.settings.auto_publish_prompt_pending);
        });
    });
}

#[test]
fn auto_publish_replay_saved_uploads_only_active_account_published_captured_lap() {
    let paths = temp_paths("auto-replay");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-other",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-draft",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-own",
            Some(PublishedRef {
                id: "server-own".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    store
        .mark_published(
            "lap-other",
            Some(PublishedRef {
                id: "server-other".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("other-account".to_owned()),
            }),
        )
        .unwrap();
    for lap in ["lap-own", "lap-other", "lap-draft"] {
        fs::write(
            paths.data_dir.join(format!("laps/{lap}/replay.mp4")),
            b"0123456789ab",
        )
        .unwrap();
    }
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.settings.auto_publish = true;
            app.auto_publish_saved_replay("lap-own", cx);
            app.auto_publish_saved_replay("lap-other", cx);
            app.auto_publish_saved_replay("lap-draft", cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let jobs = app.publish_runtime.jobs();
            assert_eq!(
                jobs.iter()
                    .filter(|job| job.lap_id == "lap-own" && job.kind == PublishKind::Replay)
                    .count(),
                1
            );
            let job = jobs.iter().find(|job| job.lap_id == "lap-own").unwrap();
            assert_eq!(job.origin, PublishOrigin::Auto);
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(jobs.iter().all(|job| job.lap_id != "lap-other"));
            assert!(jobs.iter().all(|job| job.lap_id != "lap-draft"));
        });
        let calls = api.calls();
        assert!(calls.contains(&"begin_clip:server-own".to_owned()));
        assert!(!calls.iter().any(|call| call.contains("server-other")));
    });
}

#[test]
fn enabling_auto_publish_and_saving_edits_never_queues_existing_laps() {
    let paths = temp_paths("auto-existing");
    save_lap(
        &paths,
        "lap-existing",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.settings.auto_publish = true;
            app.save_settings(cx);
        });
        drive(&entity, cx);
        assert!(!app_has_job(&entity, cx, "lap-existing"));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.open_edit_lap("lap-existing", window, cx);
                app.edit_event_field
                    .update(cx, |field, cx| field.set_text("Edited", window, cx));
                app.commit_edit_lap(cx);
            });
        });
        drive(&entity, cx);
        assert!(!app_has_job(&entity, cx, "lap-existing"));
        assert!(!api.calls().iter().any(|call| call.starts_with("draft:")));
    });
}

#[test]
fn publish_job_survives_leaving_screen_and_turning_off_auto_cancels_only_auto() {
    let paths = temp_paths("auto-cancel-ui");
    save_lap(
        &paths,
        "lap-auto",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-manual",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_create_gate(Some((lock.clone(), condvar.clone())));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| {
            app.settings.auto_publish = true;
            app.auto_publish_saved_lap("lap-auto", cx);
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while !api.calls().iter().any(|call| call.starts_with("draft:"))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.update(cx, |app, _cx| {
            app.publish_runtime
                .enqueue("lap-manual", PublishOrigin::Manual, PublishKind::Lap);
        });
        entity.update(cx, |app, cx| {
            app.toggle_auto_publish(cx);
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.open_section(Section::Settings, window, cx)
            });
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(!app.settings.auto_publish);
            let auto = app
                .latest_job_for_lap("lap-auto", Some(PublishKind::Lap))
                .unwrap();
            let manual = app
                .latest_job_for_lap("lap-manual", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(auto.status, PublishStatus::Canceled);
            assert_eq!(manual.status, PublishStatus::Succeeded);
            assert!(app.store.load("lap-auto").unwrap().published.is_none());
            assert!(app.store.load("lap-manual").unwrap().published.is_some());
        });
    });
}

#[test]
fn replay_upload_failure_reports_failure_without_analytics_and_retry_succeeds() {
    let paths = temp_paths("replay-upload-failure");
    save_lap(
        &paths,
        "lap-up",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-up/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-up",
            Some(PublishedRef {
                id: "server-up".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let analytics_check = analytics.clone();
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        drive(&entity, cx);
        entity.update(cx, |app, cx| app.toggle_analytics_consent(cx));
        api.set_fail_upload_always(true);
        entity.update(cx, |app, cx| app.start_upload_replay("lap-up", None, cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-up", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Failed);
            assert!(job.upload_failed);
            assert!(!job.replay_uploaded);
            assert!(app.community.without_clip.contains("lap-up"));
            assert!(app.notice_text().unwrap_or_default().contains("offline"));
            assert!(
                !app.notice_text()
                    .unwrap_or_default()
                    .contains("Replay uploaded")
            );
            assert!(
                !app.community
                    .status
                    .as_deref()
                    .unwrap_or_default()
                    .contains("Replay uploaded")
            );
        });
        assert!(
            !analytics_check
                .events()
                .iter()
                .any(|event| event.name == "replay_uploaded")
        );
        api.set_fail_upload_always(false);
        entity.update(cx, |app, cx| {
            app.retry_publish_job("lap-up", Some(PublishKind::Replay), cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-up", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(job.replay_uploaded);
            assert!(!job.upload_failed);
            assert!(!app.community.without_clip.contains("lap-up"));
            assert_eq!(app.notice_text(), Some("Replay uploaded."));
        });
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "replay_uploaded")
                .count(),
            1
        );
    });
}

#[test]
fn yours_retry_upload_accepts_succeeded_lap_with_failed_replay_upload() {
    let paths = temp_paths("yours-lap-upload-failed");
    save_lap(
        &paths,
        "lap-yours",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-yours/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let analytics_check = analytics.clone();
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| app.toggle_analytics_consent(cx));
        api.set_fail_upload_always(true);
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-yours", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::AutoPublishPrompt));
        });
        cx.simulate_keystrokes("escape");
        let (job_id, reserved) = entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-yours", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(job.upload_failed);
            assert!(!job.replay_uploaded);
            let local = app
                .store
                .summary_with_account("lap-yours", Some("account-1"))
                .unwrap();
            assert!(local.published_here);
            let row = board_lap(&job.server_id.clone().unwrap(), "Suzuka Circuit", 1000);
            let status = app.yours_row_status(&row, Some(&local));
            assert!(status.contains("offline"));
            assert_ne!(status, "Published with its replay.");
            let replay_job = app.yours_replay_job("lap-yours").unwrap();
            assert_eq!(replay_job.kind, PublishKind::Lap);
            assert_eq!(replay_job.id, job.id);
            (job.id, job.server_id.unwrap())
        });
        assert!(
            !analytics_check
                .events()
                .iter()
                .any(|event| event.name == "replay_uploaded")
        );
        api.set_fail_upload_always(false);
        entity.update(cx, |app, cx| {
            app.retry_publish_job("lap-yours", Some(PublishKind::Lap), cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app.publish_runtime.job(&job_id).unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(job.replay_uploaded);
            assert!(!job.upload_failed);
            assert_eq!(job.server_id.as_deref(), Some(reserved.as_str()));
            assert_eq!(job.account_id.as_deref(), Some("account-1"));
            let local = app
                .store
                .summary_with_account("lap-yours", Some("account-1"))
                .unwrap();
            let row = board_lap(&reserved, "Suzuka Circuit", 1000);
            assert_eq!(
                app.yours_row_status(&row, Some(&local)),
                "Published with its replay."
            );
            assert_eq!(
                app.yours_replay_job("lap-yours").unwrap().status,
                PublishStatus::Succeeded
            );
            assert!(!app.community.without_clip.contains("lap-yours"));
        });
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "replay_uploaded")
                .count(),
            1
        );
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "lap_published")
                .count(),
            1
        );
    });
}

#[test]
fn yours_lap_upload_progress_uses_lap_job_and_dedupes_upload() {
    let paths = temp_paths("yours-lap-upload-progress");
    save_lap(
        &paths,
        "lap-prog",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-prog/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_upload_gate_part(2);
        api.set_upload_gate(Some((lock.clone(), condvar.clone())));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-prog", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.upload_part_calls().len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.update(cx, |app, _cx| {
            app.refresh_library();
        });
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-prog", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Running);
            assert_eq!(job.stage, Some(PublishStage::UploadingReplay));
            assert_eq!(job.progress, Some(33));
            assert!(!job.replay_uploaded);
            assert!(!job.upload_failed);
            let local = app
                .store
                .summary_with_account("lap-prog", Some("account-1"))
                .unwrap();
            let row = board_lap(&job.server_id.clone().unwrap(), "Suzuka Circuit", 1000);
            assert_eq!(
                app.yours_row_status(&row, Some(&local)),
                "Uploading replay 33%"
            );
            assert_eq!(app.yours_replay_job("lap-prog").unwrap().id, job.id);
        });
        let begin_before = api
            .calls()
            .iter()
            .filter(|call| call.starts_with("begin_clip:"))
            .count();
        entity.update(cx, |app, cx| {
            app.start_upload_replay("lap-prog", None, cx);
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.notice_text(),
                Some("A replay upload is already running")
            );
            let jobs = app
                .publish_runtime
                .jobs()
                .into_iter()
                .filter(|job| job.lap_id == "lap-prog")
                .count();
            assert_eq!(jobs, 1);
        });
        assert_eq!(
            api.calls()
                .iter()
                .filter(|call| call.starts_with("begin_clip:"))
                .count(),
            begin_before
        );
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-prog", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(job.replay_uploaded);
            assert!(!job.upload_failed);
            let local = app
                .store
                .summary_with_account("lap-prog", Some("account-1"))
                .unwrap();
            let row = board_lap(&job.server_id.clone().unwrap(), "Suzuka Circuit", 1000);
            assert_eq!(
                app.yours_row_status(&row, Some(&local)),
                "Published with its replay."
            );
        });
    });
}

#[test]
fn cancelled_job_poll_preserves_action_feedback_and_refreshes_library() {
    let paths = temp_paths("cancel-feedback");
    save_lap(
        &paths,
        "lap-cancel",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_publish_gate(Some((lock.clone(), condvar.clone())));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-cancel", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !api.calls().iter().any(|call| call.starts_with("publish:"))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.update(cx, |app, cx| {
            let job = app
                .latest_job_for_lap("lap-cancel", Some(PublishKind::Lap))
                .unwrap();
            app.cancel_publish_job(&job.id, cx);
            app.store
                .mark_published(
                    "lap-cancel",
                    Some(PublishedRef {
                        id: job.server_id.unwrap(),
                        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                        account_id: Some("account-1".to_owned()),
                    }),
                )
                .unwrap();
            app.set_notice("Custom action", NoticeKind::Success);
            app.community.status = Some("Custom status".to_owned());
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.notice_text(), Some("Custom action"));
            assert_eq!(app.community.status.as_deref(), Some("Custom status"));
            let summary = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-cancel")
                .unwrap();
            assert!(summary.published_here);
        });
    });
}

#[test]
fn yours_canceled_lap_replay_upload_is_retryable_and_resumes_next_part() {
    let paths = temp_paths("yours-canceled-lap-upload");
    save_lap(
        &paths,
        "lap-cancel-up",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-cancel-up/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let analytics_check = analytics.clone();
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        cx.simulate_keystrokes("secondary-2");
        drive(&entity, cx);
        entity.update(cx, |app, cx| app.toggle_analytics_consent(cx));
        let lock = Arc::new(Mutex::new(false));
        let condvar = Arc::new(std::sync::Condvar::new());
        api.set_upload_gate_part(2);
        api.set_upload_gate(Some((lock.clone(), condvar.clone())));
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-cancel-up", window, cx)
            });
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        let deadline = Instant::now() + Duration::from_secs(2);
        while api.upload_part_calls().len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.update(cx, |app, cx| {
            let job = app
                .latest_job_for_lap("lap-cancel-up", Some(PublishKind::Lap))
                .unwrap();
            app.cancel_publish_job(&job.id, cx);
        });
        *lock.lock().unwrap() = true;
        condvar.notify_all();
        drive(&entity, cx);
        let (job_id, reserved) = entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-cancel-up", Some(PublishKind::Lap))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Canceled);
            assert_eq!(job.upload_state.as_ref().map(|state| state.offset), Some(4));
            let replay_job = app.yours_replay_job("lap-cancel-up").unwrap();
            assert_eq!(replay_job.kind, PublishKind::Lap);
            assert_eq!(replay_job.id, job.id);
            let local = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-cancel-up")
                .unwrap();
            assert!(local.published_here);
            assert!(app.community.without_clip.contains("lap-cancel-up"));
            assert!(job.lap_published);
            (job.id, job.server_id.unwrap())
        });
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "lap_published")
                .count(),
            1
        );
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "replay_uploaded")
                .count(),
            0
        );
        entity.update(cx, |app, cx| {
            app.retry_publish_job("lap-cancel-up", Some(PublishKind::Lap), cx);
        });
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app.publish_runtime.job(&job_id).unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
            assert!(job.replay_uploaded);
            assert!(!job.upload_failed);
            assert!(job.lap_published);
            assert_eq!(job.server_id.as_deref(), Some(reserved.as_str()));
            assert!(!app.community.without_clip.contains("lap-cancel-up"));
        });
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "lap_published")
                .count(),
            1
        );
        assert_eq!(
            analytics_check
                .events()
                .iter()
                .filter(|event| event.name == "replay_uploaded")
                .count(),
            1
        );
        assert_eq!(
            api.upload_part_calls(),
            vec![(1, 0, 4), (2, 4, 4), (2, 4, 4), (3, 8, 4)]
        );
        assert_eq!(api.complete_calls(), vec![12]);
    });
}

#[test]
fn reopening_window_seeds_terminal_publish_jobs_without_duplicate_events() {
    let paths = temp_paths("reopen-publish");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let settings = Settings {
        analytics_enabled: true,
        auto_publish_prompt_shown: true,
        ..Default::default()
    };
    settings
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let services = Arc::new(AppServices::new(
        paths.clone(),
        secrets,
        Arc::new(CaptureRuntime::new()),
        ActivationConfig::noop(),
        Arc::new(NoopStatusItem),
    ));
    let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new());
    let mut app = TestAppContext::single();
    app.update(bind_keys);
    let (entity, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services.clone(),
            transport.clone(),
            None,
            Some(api.clone() as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    let job = entity.update(cx, |app, _| {
        app.publish_runtime
            .enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap)
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let finished = entity.read_with(cx, |app, _| {
            app.publish_runtime
                .job(&job.id)
                .is_some_and(|job| job.status == PublishStatus::Succeeded)
        });
        if finished {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    drive(&entity, cx);
    entity.read_with(cx, |app, _| {
        assert_eq!(app.notice_text(), Some("Published."));
        assert_eq!(
            app.publish_runtime.job(&job.id).unwrap().status,
            PublishStatus::Succeeded
        );
    });
    let published_events = || {
        analytics
            .events()
            .iter()
            .filter(|event| event.name == "lap_published")
            .count()
    };
    assert_eq!(published_events(), 1);
    cx.update(|window, _| window.remove_window());
    drop(entity);
    app.run_until_parked();
    assert_eq!(app.update(|cx| cx.windows().len()), 0);

    let (reopened, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services,
            transport,
            None,
            Some(api as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    drive(&reopened, cx);
    reopened.read_with(cx, |app, _| {
        assert_eq!(app.notice_text(), None);
        assert_eq!(
            app.publish_runtime.job(&job.id).unwrap().status,
            PublishStatus::Succeeded
        );
    });
    assert_eq!(published_events(), 1);
}

#[test]
fn auto_publish_prompt_is_skipped_when_auto_publish_is_already_on() {
    let paths = temp_paths("auto-prompt-off");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let settings = Settings {
        auto_publish: true,
        ..Default::default()
    };
    settings
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api, analytics, |entity, cx| {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.request_publish_lap("lap-1", window, cx));
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("enter");
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert!(app.settings.auto_publish);
            assert!(!app.settings.auto_publish_prompt_pending);
            assert!(!app.settings.auto_publish_prompt_shown);
        });
    });
}

#[test]
fn background_completion_while_window_closed_is_handled_once_on_reopen() {
    let paths = temp_paths("closed-publish");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let settings = Settings {
        analytics_enabled: true,
        auto_publish_prompt_shown: true,
        ..Default::default()
    };
    settings
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let services = Arc::new(AppServices::new(
        paths.clone(),
        secrets,
        Arc::new(CaptureRuntime::new()),
        ActivationConfig::noop(),
        Arc::new(NoopStatusItem),
    ));
    let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new());
    let mut app = TestAppContext::single();
    app.update(bind_keys);
    let (entity, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services.clone(),
            transport.clone(),
            None,
            Some(api.clone() as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    let lock = Arc::new(Mutex::new(false));
    let condvar = Arc::new(std::sync::Condvar::new());
    api.set_publish_gate(Some((lock.clone(), condvar.clone())));
    let job = entity.update(cx, |app, _| {
        app.publish_runtime
            .enqueue("lap-1", PublishOrigin::Manual, PublishKind::Lap)
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    while !api.calls().iter().any(|call| call.starts_with("publish:")) && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    let published_events = || {
        analytics
            .events()
            .iter()
            .filter(|event| event.name == "lap_published")
            .count()
    };
    assert_eq!(published_events(), 0);
    cx.update(|window, _| window.remove_window());
    drop(entity);
    app.run_until_parked();
    assert_eq!(app.update(|cx| cx.windows().len()), 0);
    *lock.lock().unwrap() = true;
    condvar.notify_all();
    let runtime = services.publish_runtime.get().unwrap().clone();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !runtime
        .job(&job.id)
        .is_some_and(|job| job.status == PublishStatus::Succeeded)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        runtime.job(&job.id).unwrap().status,
        PublishStatus::Succeeded
    );
    assert_eq!(published_events(), 0);

    let (reopened, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services.clone(),
            transport.clone(),
            None,
            Some(api.clone() as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    drive(&reopened, cx);
    reopened.read_with(cx, |app, _| {
        assert_eq!(app.notice_text(), Some("Published."));
    });
    assert_eq!(published_events(), 1);
    cx.update(|window, _| window.remove_window());
    drop(reopened);
    app.run_until_parked();
    assert_eq!(app.update(|cx| cx.windows().len()), 0);

    let (third, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services,
            transport,
            None,
            Some(api as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    drive(&third, cx);
    third.read_with(cx, |app, _| {
        assert_eq!(app.notice_text(), None);
    });
    assert_eq!(published_events(), 1);
}

#[test]
fn fresh_window_restored_terminal_upload_jobs_do_not_notify_or_track_analytics() {
    let paths = temp_paths("fresh-restored-terminal");
    save_lap(
        &paths,
        "lap-1",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    fs::write(
        paths.data_dir.join("laps/lap-1/replay.mp4"),
        b"0123456789ab",
    )
    .unwrap();
    let store = LapStore::new(&paths.data_dir);
    store
        .mark_published(
            "lap-1",
            Some(PublishedRef {
                id: "server-1".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: Some("account-1".to_owned()),
            }),
        )
        .unwrap();
    let settings = Settings {
        analytics_enabled: true,
        auto_publish_prompt_shown: true,
        ..Default::default()
    };
    settings
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
    let persisted = r#"[
        {
            "id": "job-canceled",
            "lapId": "lap-1",
            "origin": "Manual",
            "kind": "Lap",
            "status": "Canceled",
            "message": "Publish cancelled.",
            "serverId": "server-1",
            "accountId": "account-1",
            "createdAt": 1,
            "uploadState": {
                "uploadId": "upload-1",
                "partBytes": 4,
                "maxBytes": 1048576,
                "totalBytes": 12,
                "offset": 4,
                "parts": [{"partNumber": 1, "etag": "etag-1"}]
            },
            "lapPublished": true,
            "attempt": 1
        },
        {
            "id": "job-failed-replay",
            "lapId": "lap-2",
            "origin": "Manual",
            "kind": "Replay",
            "status": "Failed",
            "message": "offline The lap is published without a replay.",
            "serverId": "server-2",
            "accountId": "account-1",
            "createdAt": 2,
            "uploadState": {
                "uploadId": "upload-1",
                "partBytes": 4,
                "maxBytes": 1048576,
                "totalBytes": 12,
                "offset": 4,
                "parts": [{"partNumber": 1, "etag": "etag-1"}]
            },
            "uploadFailed": true,
            "lapPublished": true,
            "attempt": 2
        }
    ]"#;
    fs::write(paths.data_dir.join("publish-jobs.json"), persisted).unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    let services = Arc::new(AppServices::new(
        paths,
        secrets,
        Arc::new(CaptureRuntime::new()),
        ActivationConfig::noop(),
        Arc::new(NoopStatusItem),
    ));
    let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new());
    let mut app = TestAppContext::single();
    app.update(bind_keys);
    let (entity, cx) = app.add_window_view(|window, cx| {
        AppState::new_with_services_and_transport_inner(
            services,
            transport,
            None,
            Some(api as Arc<dyn CommunityApi>),
            Some(analytics.clone() as Arc<dyn AnalyticsSender>),
            window,
            cx,
        )
    });
    drive(&entity, cx);
    entity.read_with(cx, |app, _| {
        assert_eq!(app.notice_text(), None);
        assert!(!app.community.without_clip.contains("lap-1"));
        assert!(!app.community.without_clip.contains("lap-2"));
        assert!(app.publish_runtime.unhandled_terminal_jobs().is_empty());
        assert_eq!(app.publish_runtime.jobs().len(), 2);
    });
    assert_eq!(
        analytics
            .events()
            .iter()
            .filter(|event| event.name == "lap_published" || event.name == "replay_uploaded")
            .count(),
        0
    );
}

#[test]
fn published_state_visibility_matches_signed_in_other_and_signed_out() {
    let paths = temp_paths("published-visibility");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-other",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-local",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .record_published(
            "lap-own",
            "account-1",
            "server-own",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    store
        .record_published(
            "lap-other",
            "other-account",
            "server-other",
            Some("2026-12-12T00:00:00Z"),
        )
        .unwrap();
    store
        .fetch_lap(
            "lap-fetched",
            &fetched_record("server-fetched"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();

    let own = store.published_state("lap-own", Some("account-1")).unwrap();
    assert_eq!(own.status(), PublishedStatus::PublishedHere);
    assert_eq!(published_pill_label(own.status()), Some("Published"));
    let other = store
        .published_state("lap-other", Some("account-1"))
        .unwrap();
    assert_eq!(other.status(), PublishedStatus::PublishedElsewhere);
    assert_eq!(
        published_pill_label(other.status()),
        Some("Published by another account")
    );
    let signed_out = store.published_state("lap-own", None).unwrap();
    assert_eq!(signed_out.status(), PublishedStatus::PublishedSignedOut);
    assert_eq!(published_pill_label(signed_out.status()), None);
    let local = store
        .published_state("lap-local", Some("account-1"))
        .unwrap();
    assert_eq!(local.status(), PublishedStatus::NotPublished);
    assert_eq!(published_pill_label(local.status()), None);
    let fetched = store
        .published_state("lap-fetched", Some("account-1"))
        .unwrap();
    assert_eq!(fetched.status(), PublishedStatus::NotPublished);
    assert_eq!(published_pill_label(fetched.status()), None);

    let detail = "1:30.000 · Suzuka Circuit · Test Car";
    assert!(
        delete_confirmation_text_for_state(detail, own)
            .contains("It stays in the community until you unpublish it.")
    );
    assert!(
        delete_confirmation_text_for_state(detail, other)
            .contains("It stays in the community under the account that published it.")
    );
    assert!(
        delete_confirmation_text_for_state(detail, signed_out)
            .contains("It stays in the community under the account that published it.")
    );
    assert!(
        delete_confirmation_text_for_state(detail, fetched)
            .contains("It stays in the community under the account that published it.")
    );
    let local_copy = delete_confirmation_text_for_state(detail, local);
    assert!(!local_copy.contains("community"));
}

#[test]
fn other_account_published_lap_shows_actions_only_for_owner() {
    let paths = temp_paths("published-actions");
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-other",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-open",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .record_published("lap-own", "account-1", "server-own", None)
        .unwrap();
    store
        .record_published("lap-other", "other-account", "server-other", None)
        .unwrap();
    for lap in ["lap-own", "lap-other", "lap-open"] {
        fs::write(
            paths.data_dir.join(format!("laps/{lap}/replay.mp4")),
            b"clip",
        )
        .unwrap();
    }
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let other = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-other")
                .unwrap();
            let own = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-own")
                .unwrap();
            let open = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-open")
                .unwrap();
            assert_eq!(
                edit_publish_controls(other.published_state),
                Some(("Published by another account.", false))
            );
            assert_eq!(
                edit_publish_controls(own.published_state),
                Some(("Published.", false))
            );
            assert_eq!(
                edit_publish_controls(open.published_state),
                Some(("Only on this device.", true))
            );
            let other_record = app.store.load("lap-other").unwrap();
            let issues = community_ui::publish_issues(&other_record);
            assert!(
                !issues
                    .iter()
                    .any(|issue| issue.contains("already published"))
            );
            let fetched_issues = community_ui::publish_issues(&fetched_record("lap-fetched"));
            assert!(
                !fetched_issues
                    .iter()
                    .any(|issue| issue.contains("read-only"))
            );
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-other", window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert_eq!(app.notice_text(), Some("Published by another account"));
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_unpublish_lap("lap-other".to_owned(), window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert_eq!(
                app.notice_text(),
                Some("This lap is not published from this account")
            );
        });
        entity.update(cx, |app, cx| app.start_upload_replay("lap-other", None, cx));
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.notice_text(),
                Some("This lap is not published from this account")
            );
            assert!(!app.publish_runtime.has_active());
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-own", window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, None);
            assert_eq!(app.notice_text(), Some("This lap is already published"));
        });
        entity.update(cx, |app, cx| app.start_upload_replay("lap-own", None, cx));
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            let job = app
                .latest_job_for_lap("lap-own", Some(PublishKind::Replay))
                .unwrap();
            assert_eq!(job.status, PublishStatus::Succeeded);
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_publish_lap("lap-open", window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::PublishLap));
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.request_unpublish_lap("lap-own".to_owned(), window, cx);
            });
        });
        entity.read_with(cx, |app, _| {
            assert_eq!(app.overlay, Some(Overlay::ConfirmUnpublish));
        });
        assert!(
            !api.calls()
                .iter()
                .any(|call| call.starts_with("publish:") || call.starts_with("unpublish:"))
        );
        assert!(
            api.calls()
                .iter()
                .any(|call| call == "begin_clip:server-own")
        );
    });
}

#[test]
fn yours_lookup_and_download_use_module_queries() {
    let paths = temp_paths("yours-module");
    let data_dir = paths.data_dir.clone();
    save_lap(
        &paths,
        "lap-own",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-other",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-plain",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    save_lap(
        &paths,
        "lap-stale",
        "Suzuka Circuit",
        "suzuka",
        Some("owner_psn"),
    );
    let store = LapStore::new(&paths.data_dir);
    store
        .record_published("lap-own", "account-1", "server-own", None)
        .unwrap();
    store
        .record_published("lap-other", "other-account", "server-other", None)
        .unwrap();
    store
        .fetch_lap(
            "lap-fetched",
            &fetched_record("server-fetched"),
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let api = Arc::new(FakeApi::with_profile(
        "driver@example.com",
        Some("owner_psn"),
    ));
    api.set_download_bytes(fixture_clip());
    let secrets = Arc::new(MemorySecretStore::new());
    store_token(&secrets);
    let analytics = Arc::new(RecordingAnalytics::default());
    with_community_app(paths, secrets, api.clone(), analytics, |entity, cx| {
        drive(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.yours_local_for("server-own")
                    .map(|summary| summary.lap_id.as_str()),
                Some("lap-own")
            );
            assert!(app.yours_local_for("server-other").is_none());
            assert!(app.yours_local_for("server-stale").is_none());
        });
        LapStore::new(&data_dir)
            .record_published("lap-stale", "account-1", "server-stale", None)
            .unwrap();
        entity.read_with(cx, |app, _| {
            let stale = app
                .library
                .iter()
                .find(|summary| summary.lap_id == "lap-stale")
                .unwrap();
            assert_eq!(
                stale.published_state.status(),
                PublishedStatus::NotPublished
            );
            assert_eq!(
                app.yours_local_for("server-stale")
                    .map(|summary| summary.lap_id.as_str()),
                Some("lap-stale")
            );
        });
        entity.update(cx, |app, _| app.refresh_library());
        entity.read_with(cx, |app, _| {
            let own_state = app
                .store
                .published_state("lap-own", Some("account-1"))
                .unwrap();
            assert!(own_state.can(PublishedAction::FetchReplay));
            let fetched_state = app
                .store
                .published_state("lap-fetched", Some("account-1"))
                .unwrap();
            assert!(fetched_state.can(PublishedAction::FetchReplay));
            let other_state = app
                .store
                .published_state("lap-other", Some("account-1"))
                .unwrap();
            assert!(!other_state.can(PublishedAction::FetchReplay));
            let plain_state = app
                .store
                .published_state("lap-plain", Some("account-1"))
                .unwrap();
            assert!(!plain_state.can(PublishedAction::FetchReplay));
        });
        entity.update(cx, |app, cx| app.start_download_replay("lap-plain", cx));
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.notice_text(),
                Some(
                    "Only fetched laps or laps published by this account download community replays"
                )
            );
        });
        entity.update(cx, |app, cx| app.start_download_replay("lap-other", cx));
        entity.read_with(cx, |app, _| {
            assert_eq!(
                app.notice_text(),
                Some(
                    "Only fetched laps or laps published by this account download community replays"
                )
            );
        });
        assert!(api.download_calls().is_empty());
        entity.update(cx, |app, cx| app.start_download_replay("lap-own", cx));
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            drive(&entity, cx);
            let done = entity.read_with(cx, |app, _| app.community.download_task.is_none());
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.read_with(cx, |app, _| {
            assert!(
                app.store
                    .summary_with_account("lap-own", Some("account-1"))
                    .unwrap()
                    .has_replay
            );
        });
        entity.update(cx, |app, cx| app.start_download_replay("lap-fetched", cx));
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            drive(&entity, cx);
            let done = entity.read_with(cx, |app, _| app.community.download_task.is_none());
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        entity.read_with(cx, |app, _| {
            assert!(
                app.store
                    .summary_with_account("lap-fetched", Some("account-1"))
                    .unwrap()
                    .has_replay
            );
        });
        assert_eq!(
            api.download_calls(),
            vec!["server-own".to_owned(), "server-fetched".to_owned()]
        );
    });
}
