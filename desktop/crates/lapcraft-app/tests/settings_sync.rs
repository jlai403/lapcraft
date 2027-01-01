use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_app::settings_sync::{
    SettingsSync, sync_allowlist, sync_defaults, sync_excluded_keys, sync_snapshot,
};
use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipTicket, CommunityApi,
    CommunityError, LapMetadata, PublishedLap,
};
use lapcraft_formats::{
    LapRecord, ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayResolution,
};
use lapcraft_storage::{LibraryGrouping, Settings};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "lapcraft-app-sync-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("settings_sync.json")
}

#[derive(Default)]
struct FakeState {
    remote: BTreeMap<String, String>,
    puts: Vec<BTreeMap<String, String>>,
    calls: usize,
    fail_get: bool,
    fail_put: bool,
}

struct FakeApi {
    state: Mutex<FakeState>,
}

impl FakeApi {
    fn new() -> Self {
        Self {
            state: Mutex::new(FakeState::default()),
        }
    }

    fn with_remote(remote: BTreeMap<String, String>) -> Self {
        let api = Self::new();
        api.state.lock().unwrap().remote = remote;
        api
    }

    fn set_remote(&self, key: &str, value: &str) {
        self.state
            .lock()
            .unwrap()
            .remote
            .insert(key.to_owned(), value.to_owned());
    }

    fn puts(&self) -> Vec<BTreeMap<String, String>> {
        self.state.lock().unwrap().puts.clone()
    }

    fn calls(&self) -> usize {
        self.state.lock().unwrap().calls
    }

    fn set_fail_get(&self, fail: bool) {
        self.state.lock().unwrap().fail_get = fail;
    }

    fn set_fail_put(&self, fail: bool) {
        self.state.lock().unwrap().fail_put = fail;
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
        let mut state = self.state.lock().unwrap();
        state.calls += 1;
        if state.fail_get {
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        Ok(state.remote.clone())
    }

    fn put_settings(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        let mut state = self.state.lock().unwrap();
        state.calls += 1;
        if state.fail_put {
            return Err(CommunityError::Unavailable("offline".to_owned()));
        }
        state.puts.push(values.clone());
        for (key, value) in values {
            state.remote.insert(key.clone(), value.clone());
        }
        Ok(state.remote.clone())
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
        _server_id: &str,
        _offset: u64,
        _sink: &mut dyn lapcraft_community::ClipSink,
        _on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn unpublish(&self, _server_id: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }
}

fn expected_allowlist() -> BTreeSet<&'static str> {
    [
        "imperial_units",
        "frame_ruler_haptics",
        "telemetry_hud",
        "default_playback_speed",
        "chart_window_seconds",
        "replay_preset",
        "replay_keyframes",
        "replay_audio",
        "replay_resolution",
        "replay_codec",
        "open_edit_after_capture",
        "event_tags",
        "library_grouping",
    ]
    .into_iter()
    .collect()
}

#[test]
fn allowlist_matches_android_exact_keys_and_defaults() {
    let allowlist = sync_allowlist();
    assert_eq!(allowlist, expected_allowlist());

    let defaults: BTreeMap<String, String> = sync_defaults()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    assert_eq!(sync_snapshot(&Settings::default()), defaults);
    assert_eq!(defaults.len(), 13);
    assert_eq!(
        defaults.get("default_playback_speed").map(String::as_str),
        Some("1.0")
    );
    assert_eq!(
        defaults.get("frame_ruler_haptics").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        defaults.get("replay_resolution").map(String::as_str),
        Some("FullHd")
    );

    let excluded = sync_excluded_keys();
    assert!(excluded.contains("ps5_ip"));
    assert!(excluded.contains("first_run_complete"));
    assert!(excluded.contains("onboarding_complete"));
    assert!(excluded.contains("seed_version"));
    assert!(excluded.contains("analytics_enabled"));
    assert!(excluded.contains("analytics_prompt_shown"));
    assert!(excluded.contains("analytics_internal"));
    assert!(excluded.contains("developer_tools"));
    assert!(excluded.contains("gridstats_api_key"));
    assert!(excluded.contains("receive_from_iphone"));
    assert!(excluded.contains("current_tcs"));
    assert!(excluded.contains("current_brake_balance"));
    assert!(excluded.contains("account_email"));
    assert!(excluded.contains("sync_settings"));
    assert!(excluded.is_disjoint(&allowlist));
}

#[test]
fn exclusive_keys_never_enter_snapshot_pushes_or_applied_state() {
    let mut settings = Settings {
        ps5_ip: "192.168.1.50".to_owned(),
        account_email: "driver@example.com".to_owned(),
        analytics_enabled: true,
        analytics_prompt_shown: true,
        analytics_internal: Some(true),
        developer_tools: true,
        hide_from_dock: true,
        sync_settings: true,
        current_tcs: Some(2),
        current_brake_balance: Some(-1),
        ..Settings::default()
    };
    let snapshot = sync_snapshot(&settings);
    assert_eq!(
        snapshot.keys().cloned().collect::<BTreeSet<_>>(),
        allowlist_as_strings()
    );
    for key in sync_excluded_keys() {
        assert!(!snapshot.contains_key(key));
    }

    let mut remote = BTreeMap::from([
        ("ps5_ip".to_owned(), "10.0.0.1".to_owned()),
        ("first_run_complete".to_owned(), "true".to_owned()),
        ("analytics_enabled".to_owned(), "false".to_owned()),
        ("analytics_internal".to_owned(), "false".to_owned()),
        ("developer_tools".to_owned(), "false".to_owned()),
        ("hide_from_dock".to_owned(), "false".to_owned()),
        ("account_email".to_owned(), "other@example.com".to_owned()),
        ("gridstats_api_key".to_owned(), "key".to_owned()),
        ("current_tcs".to_owned(), "4".to_owned()),
        ("current_brake_balance".to_owned(), "0".to_owned()),
        ("chart_window_seconds".to_owned(), "10".to_owned()),
    ]);
    remote.insert("event_tags".to_owned(), "false".to_owned());
    let api = FakeApi::with_remote(remote);
    let mut sync = SettingsSync::new();
    sync.record_change(0);
    sync.merge(&api, &mut settings, true);

    assert_eq!(settings.ps5_ip, "192.168.1.50");
    assert!(!settings.first_run_complete);
    assert_eq!(settings.account_email, "driver@example.com");
    assert!(settings.analytics_enabled);
    assert!(settings.analytics_prompt_shown);
    assert_eq!(settings.analytics_internal, Some(true));
    assert!(settings.developer_tools);
    assert!(settings.hide_from_dock);
    assert_eq!(settings.current_tcs, Some(2));
    assert_eq!(settings.current_brake_balance, Some(-1));
    assert_eq!(settings.chart_window_seconds, 10);
    for put in api.puts() {
        for key in put.keys() {
            assert!(sync_allowlist().contains(key.as_str()));
        }
    }
}

fn allowlist_as_strings() -> BTreeSet<String> {
    expected_allowlist()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[test]
fn first_sync_adopts_server_values_and_pushes_only_unknown_non_defaults() {
    let mut settings = Settings {
        imperial_units: true,
        event_tags: true,
        ..Settings::default()
    };
    let api = FakeApi::with_remote(BTreeMap::from([
        ("imperial_units".to_owned(), "false".to_owned()),
        ("chart_window_seconds".to_owned(), "10".to_owned()),
    ]));
    let mut sync = SettingsSync::new();

    let report = sync.merge(&api, &mut settings, true);

    assert!(report.merged);
    assert!(!settings.imperial_units);
    assert_eq!(settings.chart_window_seconds, 10);
    assert_eq!(
        api.puts(),
        vec![BTreeMap::from([(
            "event_tags".to_owned(),
            "true".to_owned()
        )])]
    );
}

#[test]
fn sync_serializes_android_wire_names_and_ignores_newer_build_values() {
    let settings = Settings {
        default_playback_speed: 1.0,
        replay_preset: ReplayPreset::Compact,
        replay_keyframes: ReplayKeyframes::Sparse,
        replay_audio: ReplayAudio::Mono,
        replay_resolution: ReplayResolution::Hd,
        replay_codec: ReplayCodec::H264,
        library_grouping: LibraryGrouping::Track,
        ..Settings::default()
    };
    let snapshot = sync_snapshot(&settings);
    assert_eq!(snapshot["default_playback_speed"], "1.0");
    assert_eq!(snapshot["replay_preset"], "Compact");
    assert_eq!(snapshot["replay_keyframes"], "Sparse");
    assert_eq!(snapshot["replay_audio"], "Mono");
    assert_eq!(snapshot["replay_resolution"], "Hd");
    assert_eq!(snapshot["replay_codec"], "H264");
    assert_eq!(snapshot["library_grouping"], "Track");
    assert_eq!(
        sync_snapshot(&Settings {
            default_playback_speed: 0.5,
            ..Settings::default()
        })["default_playback_speed"],
        "0.5"
    );

    let mut settings = Settings::default();
    let api = FakeApi::with_remote(BTreeMap::from([
        ("replay_preset".to_owned(), "Bogus".to_owned()),
        ("chart_window_seconds".to_owned(), "99".to_owned()),
        ("library_grouping".to_owned(), "Sideways".to_owned()),
        ("default_playback_speed".to_owned(), "3.0".to_owned()),
    ]));
    let mut sync = SettingsSync::new();
    sync.merge(&api, &mut settings, true);

    assert_eq!(settings.replay_preset, ReplayPreset::Balanced);
    assert_eq!(settings.chart_window_seconds, 5);
    assert_eq!(settings.library_grouping, LibraryGrouping::Event);
    assert_eq!(settings.default_playback_speed, 1.0);
    assert!(api.puts().is_empty());
}

#[test]
fn later_change_pushes_only_the_changed_key_and_merge_adopts_remote_change() {
    let mut settings = Settings::default();
    let api = FakeApi::new();
    let mut sync = SettingsSync::new();
    sync.merge(&api, &mut settings, true);
    assert!(api.puts().is_empty());

    settings.telemetry_hud = false;
    let report = sync.sync_now(&api, &mut settings, true);
    assert!(!report.push_failed);
    assert_eq!(
        api.puts(),
        vec![BTreeMap::from([(
            "telemetry_hud".to_owned(),
            "false".to_owned()
        )])]
    );

    api.set_remote("chart_window_seconds", "2");
    let report = sync.merge(&api, &mut settings, true);
    assert!(report.merged);
    assert_eq!(settings.chart_window_seconds, 2);
    assert_eq!(api.puts().len(), 1);
}

#[test]
fn disabled_sync_signed_out_and_failed_get_make_no_state_changes() {
    let mut settings = Settings::default();
    let api = FakeApi::new();
    let mut sync = SettingsSync::new();
    sync.merge(&api, &mut settings, false);
    assert_eq!(api.calls(), 0);
    assert!(sync.last_synced().is_none());

    settings.sync_settings = false;
    sync.merge(&api, &mut settings, true);
    assert_eq!(api.calls(), 0);
    sync.sync_now(&api, &mut settings, true);
    assert_eq!(api.calls(), 0);

    settings.sync_settings = true;
    api.set_fail_get(true);
    let report = sync.merge(&api, &mut settings, true);
    assert!(!report.merged);
    assert_eq!(api.calls(), 1);
    assert!(sync.last_synced().is_none());
}

#[test]
fn failed_push_stays_dirty_and_retries_on_next_sync() {
    let mut settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let api = FakeApi::new();
    api.set_fail_put(true);
    let mut sync = SettingsSync::new();

    let first = sync.merge(&api, &mut settings, true);
    assert!(first.push_failed);
    assert_eq!(api.puts(), Vec::<BTreeMap<String, String>>::new());
    assert!(!sync.last_synced().unwrap().contains_key("event_tags"));
    assert!(settings.event_tags);

    api.set_fail_put(false);
    let retry = sync.sync_now(&api, &mut settings, true);
    assert!(!retry.push_failed);
    assert_eq!(
        api.puts(),
        vec![BTreeMap::from([(
            "event_tags".to_owned(),
            "true".to_owned()
        )])]
    );
    assert_eq!(
        sync.last_synced()
            .unwrap()
            .get("event_tags")
            .map(String::as_str),
        Some("true")
    );
    let calls_after_retry = api.calls();
    sync.sync_now(&api, &mut settings, true);
    assert_eq!(api.calls(), calls_after_retry);
}

#[test]
fn push_after_change_is_debounced_and_resets_on_new_change() {
    let mut settings = Settings::default();
    let api = FakeApi::new();
    let mut sync = SettingsSync::new().with_debounce_ms(800);
    sync.merge(&api, &mut settings, true);
    let calls = api.calls();
    settings.telemetry_hud = false;

    sync.record_change(1_000);
    assert_eq!(sync.pending_delay_ms(1_000), Some(800));
    let early = sync.flush_if_due(&api, &mut settings, true, 1_500);
    assert!(!early.merged && early.pushed.is_empty());
    assert_eq!(api.calls(), calls);

    sync.record_change(1_500);
    assert_eq!(sync.pending_delay_ms(2_000), Some(300));
    let again = sync.flush_if_due(&api, &mut settings, true, 2_000);
    assert!(again.pushed.is_empty());
    assert_eq!(api.calls(), calls);

    let due = sync.flush_if_due(&api, &mut settings, true, 2_300);
    assert_eq!(
        due.pushed,
        BTreeMap::from([("telemetry_hud".to_owned(), "false".to_owned())])
    );
    assert_eq!(
        api.puts(),
        vec![BTreeMap::from([(
            "telemetry_hud".to_owned(),
            "false".to_owned()
        )])]
    );
    assert_eq!(sync.pending_delay_ms(2_300), None);
}

#[test]
fn persisted_state_survives_restart_and_corrupt_state_is_ignored() {
    let path = temp_path("persist");
    let mut settings = Settings {
        event_tags: true,
        ..Settings::default()
    };
    let api = FakeApi::new();
    let mut sync = SettingsSync::load(&path);
    sync.merge(&api, &mut settings, true);
    assert!(path.is_file());

    let mut reopened = SettingsSync::load(&path);
    assert_eq!(
        reopened
            .last_synced()
            .unwrap()
            .get("event_tags")
            .map(String::as_str),
        Some("true")
    );
    let calls = api.calls();
    reopened.sync_now(&api, &mut settings, true);
    assert_eq!(api.calls(), calls);

    settings.chart_window_seconds = 10;
    reopened.sync_now(&api, &mut settings, true);
    assert_eq!(
        api.puts().last().unwrap(),
        &BTreeMap::from([("chart_window_seconds".to_owned(), "10".to_owned())])
    );

    fs::write(&path, b"{broken").unwrap();
    let corrupt = SettingsSync::load(&path);
    assert!(corrupt.last_synced().is_none());
}
