use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lapcraft_community::CommunityApi;
use lapcraft_formats::{ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayResolution};
use lapcraft_storage::{LibraryGrouping, Settings};
use serde::{Deserialize, Serialize};

pub const SYNC_DEBOUNCE_MS: u64 = 800;

const IMPERIAL_UNITS: &str = "imperial_units";
const FRAME_RULER_HAPTICS: &str = "frame_ruler_haptics";
const TELEMETRY_HUD: &str = "telemetry_hud";
const DEFAULT_PLAYBACK_SPEED: &str = "default_playback_speed";
const CHART_WINDOW_SECONDS: &str = "chart_window_seconds";
const REPLAY_PRESET: &str = "replay_preset";
const REPLAY_KEYFRAMES: &str = "replay_keyframes";
const REPLAY_AUDIO: &str = "replay_audio";
const REPLAY_RESOLUTION: &str = "replay_resolution";
const REPLAY_CODEC: &str = "replay_codec";
const OPEN_EDIT_AFTER_CAPTURE: &str = "open_edit_after_capture";
const EVENT_TAGS: &str = "event_tags";
const LIBRARY_GROUPING: &str = "library_grouping";

const SYNCABLE_KEYS: [&str; 13] = [
    IMPERIAL_UNITS,
    FRAME_RULER_HAPTICS,
    TELEMETRY_HUD,
    DEFAULT_PLAYBACK_SPEED,
    CHART_WINDOW_SECONDS,
    REPLAY_PRESET,
    REPLAY_KEYFRAMES,
    REPLAY_AUDIO,
    REPLAY_RESOLUTION,
    REPLAY_CODEC,
    OPEN_EDIT_AFTER_CAPTURE,
    EVENT_TAGS,
    LIBRARY_GROUPING,
];

const EXCLUDED_KEYS: [&str; 24] = [
    "ps5_ip",
    "receive_from_iphone",
    "first_run_complete",
    "onboarding_complete",
    "analytics_enabled",
    "analytics_prompt_shown",
    "analytics_internal",
    "account_email",
    "sync_settings",
    "auto_publish",
    "auto_publish_prompt_shown",
    "auto_publish_prompt_pending",
    "developer_tools",
    "hide_from_dock",
    "preview_empty_library",
    "track_id_version",
    "seed_version",
    "community_api_url",
    "gridstats_api_key",
    "current_tyre",
    "current_tcs",
    "current_brake_balance",
    "update_last_checked_ms",
    "version",
];

const PLAYBACK_SPEEDS: [f32; 4] = [0.5, 1.0, 1.5, 2.0];
const CHART_WINDOWS: [i32; 4] = [2, 3, 5, 10];

pub fn sync_allowlist() -> BTreeSet<&'static str> {
    SYNCABLE_KEYS.into_iter().collect()
}

pub fn sync_excluded_keys() -> BTreeSet<&'static str> {
    EXCLUDED_KEYS.into_iter().collect()
}

pub fn sync_defaults() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        (IMPERIAL_UNITS, "false"),
        (FRAME_RULER_HAPTICS, "true"),
        (TELEMETRY_HUD, "true"),
        (DEFAULT_PLAYBACK_SPEED, "1.0"),
        (CHART_WINDOW_SECONDS, "5"),
        (REPLAY_PRESET, "Balanced"),
        (REPLAY_KEYFRAMES, "Frame"),
        (REPLAY_AUDIO, "Stereo"),
        (REPLAY_RESOLUTION, "FullHd"),
        (REPLAY_CODEC, "Hevc"),
        (OPEN_EDIT_AFTER_CAPTURE, "true"),
        (EVENT_TAGS, "false"),
        (LIBRARY_GROUPING, "Event"),
    ])
}

pub fn sync_snapshot(settings: &Settings) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            IMPERIAL_UNITS.to_owned(),
            bool_value(settings.imperial_units),
        ),
        (FRAME_RULER_HAPTICS.to_owned(), "true".to_owned()),
        (TELEMETRY_HUD.to_owned(), bool_value(settings.telemetry_hud)),
        (
            DEFAULT_PLAYBACK_SPEED.to_owned(),
            speed_value(settings.default_playback_speed),
        ),
        (
            CHART_WINDOW_SECONDS.to_owned(),
            settings.chart_window_seconds.to_string(),
        ),
        (
            REPLAY_PRESET.to_owned(),
            replay_preset_wire(settings.replay_preset).to_owned(),
        ),
        (
            REPLAY_KEYFRAMES.to_owned(),
            replay_keyframes_wire(settings.replay_keyframes).to_owned(),
        ),
        (
            REPLAY_AUDIO.to_owned(),
            replay_audio_wire(settings.replay_audio).to_owned(),
        ),
        (
            REPLAY_RESOLUTION.to_owned(),
            replay_resolution_wire(settings.replay_resolution).to_owned(),
        ),
        (
            REPLAY_CODEC.to_owned(),
            replay_codec_wire(settings.replay_codec).to_owned(),
        ),
        (
            OPEN_EDIT_AFTER_CAPTURE.to_owned(),
            bool_value(settings.open_edit_after_capture),
        ),
        (EVENT_TAGS.to_owned(), bool_value(settings.event_tags)),
        (
            LIBRARY_GROUPING.to_owned(),
            library_grouping_wire(settings.library_grouping).to_owned(),
        ),
    ])
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncState {
    pub last_synced: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub merged: bool,
    pub adopted: BTreeMap<String, String>,
    pub pushed: BTreeMap<String, String>,
    pub push_failed: bool,
}

#[derive(Clone)]
pub struct SettingsSync {
    last_synced: Option<BTreeMap<String, String>>,
    state_path: Option<PathBuf>,
    debounce_ms: u64,
    pending_due_ms: Option<u64>,
}

impl Default for SettingsSync {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsSync {
    pub fn new() -> Self {
        Self {
            last_synced: None,
            state_path: None,
            debounce_ms: SYNC_DEBOUNCE_MS,
            pending_due_ms: None,
        }
    }

    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let state = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<SyncState>(&text).ok())
            .unwrap_or_default();
        Self {
            last_synced: state.last_synced,
            state_path: Some(path),
            debounce_ms: SYNC_DEBOUNCE_MS,
            pending_due_ms: None,
        }
    }

    pub fn with_debounce_ms(mut self, debounce_ms: u64) -> Self {
        self.debounce_ms = debounce_ms;
        self
    }

    pub fn last_synced(&self) -> Option<&BTreeMap<String, String>> {
        self.last_synced.as_ref()
    }

    pub fn adopt_synced_state(&mut self, other: &SettingsSync) {
        self.last_synced = other.last_synced.clone();
    }

    pub fn record_change(&mut self, now_ms: u64) {
        self.pending_due_ms = Some(now_ms.saturating_add(self.debounce_ms));
    }

    pub fn pending_delay_ms(&self, now_ms: u64) -> Option<u64> {
        self.pending_due_ms.map(|due| due.saturating_sub(now_ms))
    }

    pub fn cancel_pending(&mut self) {
        self.pending_due_ms = None;
    }

    pub fn flush_if_due(
        &mut self,
        api: &dyn CommunityApi,
        settings: &mut Settings,
        signed_in: bool,
        now_ms: u64,
    ) -> SyncReport {
        let Some(due) = self.pending_due_ms else {
            return SyncReport::default();
        };
        if now_ms < due {
            return SyncReport::default();
        }
        self.pending_due_ms = None;
        self.sync_now(api, settings, signed_in)
    }

    pub fn merge(
        &mut self,
        api: &dyn CommunityApi,
        settings: &mut Settings,
        signed_in: bool,
    ) -> SyncReport {
        self.pending_due_ms = None;
        if !enabled(settings, signed_in) {
            return SyncReport::default();
        }
        let Ok(remote) = api.settings() else {
            return SyncReport::default();
        };
        let local = sync_snapshot(settings);
        let first = self.last_synced.is_none();
        let defaults = sync_defaults();
        let (adopted, dirty) = if first {
            let dirty = local
                .iter()
                .filter(|(key, value)| {
                    !remote.contains_key(*key)
                        && defaults
                            .get(key.as_str())
                            .is_some_and(|fallback| *fallback != value.as_str())
                })
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            (remote.clone(), dirty)
        } else {
            let last = self.last_synced.clone().unwrap_or_default();
            let dirty: BTreeMap<String, String> = local
                .iter()
                .filter(|(key, value)| {
                    last.get(*key) != Some(*value) && remote.get(*key) != Some(*value)
                })
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            let adopted = remote
                .iter()
                .filter(|(key, _)| !dirty.contains_key(*key))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            (adopted, dirty)
        };
        let applied = apply_settings(settings, &adopted);
        let snapshot = sync_snapshot(settings);
        self.last_synced = Some(
            snapshot
                .into_iter()
                .filter(|(key, _)| !dirty.contains_key(key))
                .collect(),
        );
        self.save_state();
        let (pushed, push_failed) = self.push(api, &dirty);
        SyncReport {
            merged: true,
            adopted: applied,
            pushed,
            push_failed,
        }
    }

    pub fn sync_now(
        &mut self,
        api: &dyn CommunityApi,
        settings: &mut Settings,
        signed_in: bool,
    ) -> SyncReport {
        self.pending_due_ms = None;
        if !enabled(settings, signed_in) {
            return SyncReport::default();
        }
        if self.last_synced.is_none() {
            return self.merge(api, settings, signed_in);
        }
        let snapshot = sync_snapshot(settings);
        let last = self.last_synced.clone().unwrap_or_default();
        let changed: BTreeMap<String, String> = snapshot
            .into_iter()
            .filter(|(key, value)| last.get(key) != Some(value))
            .collect();
        let (pushed, push_failed) = self.push(api, &changed);
        SyncReport {
            merged: false,
            adopted: BTreeMap::new(),
            pushed,
            push_failed,
        }
    }

    fn push(
        &mut self,
        api: &dyn CommunityApi,
        changed: &BTreeMap<String, String>,
    ) -> (BTreeMap<String, String>, bool) {
        if changed.is_empty() {
            return (BTreeMap::new(), false);
        }
        if api.put_settings(changed).is_err() {
            return (BTreeMap::new(), true);
        }
        let state = self.last_synced.get_or_insert_with(BTreeMap::new);
        for (key, value) in changed {
            state.insert(key.clone(), value.clone());
        }
        self.save_state();
        (changed.clone(), false)
    }

    fn save_state(&self) {
        let Some(path) = &self.state_path else {
            return;
        };
        let state = SyncState {
            last_synced: self.last_synced.clone(),
        };
        let Ok(text) = serde_json::to_string_pretty(&state) else {
            return;
        };
        let _ = write_atomic(path, text.as_bytes());
    }
}

fn enabled(settings: &Settings, signed_in: bool) -> bool {
    settings.sync_settings && signed_in
}

fn apply_settings(
    settings: &mut Settings,
    values: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut applied = BTreeMap::new();
    for (key, value) in values {
        let ok = match key.as_str() {
            IMPERIAL_UNITS => {
                if let Some(parsed) = parse_bool(value) {
                    settings.imperial_units = parsed;
                    true
                } else {
                    false
                }
            }
            TELEMETRY_HUD => {
                if let Some(parsed) = parse_bool(value) {
                    settings.telemetry_hud = parsed;
                    true
                } else {
                    false
                }
            }
            DEFAULT_PLAYBACK_SPEED => {
                if let Some(parsed) = value
                    .parse::<f32>()
                    .ok()
                    .filter(|speed| PLAYBACK_SPEEDS.contains(speed))
                {
                    settings.default_playback_speed = parsed;
                    true
                } else {
                    false
                }
            }
            CHART_WINDOW_SECONDS => {
                if let Some(parsed) = value
                    .parse::<i32>()
                    .ok()
                    .filter(|window| CHART_WINDOWS.contains(window))
                {
                    settings.chart_window_seconds = parsed;
                    true
                } else {
                    false
                }
            }
            REPLAY_PRESET => {
                if let Some(parsed) = parse_replay_preset(value) {
                    settings.replay_preset = parsed;
                    true
                } else {
                    false
                }
            }
            REPLAY_KEYFRAMES => {
                if let Some(parsed) = parse_replay_keyframes(value) {
                    settings.replay_keyframes = parsed;
                    true
                } else {
                    false
                }
            }
            REPLAY_AUDIO => {
                if let Some(parsed) = parse_replay_audio(value) {
                    settings.replay_audio = parsed;
                    true
                } else {
                    false
                }
            }
            REPLAY_RESOLUTION => {
                if let Some(parsed) = parse_replay_resolution(value) {
                    settings.replay_resolution = parsed;
                    true
                } else {
                    false
                }
            }
            REPLAY_CODEC => {
                if let Some(parsed) = parse_replay_codec(value) {
                    settings.replay_codec = parsed;
                    true
                } else {
                    false
                }
            }
            OPEN_EDIT_AFTER_CAPTURE => {
                if let Some(parsed) = parse_bool(value) {
                    settings.open_edit_after_capture = parsed;
                    true
                } else {
                    false
                }
            }
            EVENT_TAGS => {
                if let Some(parsed) = parse_bool(value) {
                    settings.event_tags = parsed;
                    true
                } else {
                    false
                }
            }
            LIBRARY_GROUPING => {
                if let Some(parsed) = parse_library_grouping(value) {
                    settings.library_grouping = parsed;
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if ok {
            applied.insert(key.clone(), value.clone());
        }
    }
    applied
}

pub fn apply_syncable_fields(
    target: &mut Settings,
    snapshot: &Settings,
    source: &Settings,
) -> bool {
    let before = target.clone();
    let target_values = sync_snapshot(target);
    let snapshot_values = sync_snapshot(snapshot);
    let updates: BTreeMap<String, String> = sync_snapshot(source)
        .into_iter()
        .filter(|(key, value)| {
            let old = snapshot_values.get(key);
            target_values.get(key) == old
                && old != Some(value)
                && target_values.get(key) != Some(value)
        })
        .collect();
    if updates.is_empty() {
        return false;
    }
    let _ = apply_settings(target, &updates);
    *target != before
}

fn bool_value(value: bool) -> String {
    if value {
        "true".to_owned()
    } else {
        "false".to_owned()
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn speed_value(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

fn replay_preset_wire(value: ReplayPreset) -> &'static str {
    match value {
        ReplayPreset::Original => "Original",
        ReplayPreset::Balanced => "Balanced",
        ReplayPreset::Compact => "Compact",
    }
}

fn parse_replay_preset(value: &str) -> Option<ReplayPreset> {
    match value {
        "Original" => Some(ReplayPreset::Original),
        "Balanced" => Some(ReplayPreset::Balanced),
        "Compact" => Some(ReplayPreset::Compact),
        _ => None,
    }
}

fn replay_keyframes_wire(value: ReplayKeyframes) -> &'static str {
    match value {
        ReplayKeyframes::Frame => "Frame",
        ReplayKeyframes::Fast => "Fast",
        ReplayKeyframes::Standard => "Standard",
        ReplayKeyframes::Sparse => "Sparse",
    }
}

fn parse_replay_keyframes(value: &str) -> Option<ReplayKeyframes> {
    match value {
        "Frame" => Some(ReplayKeyframes::Frame),
        "Fast" => Some(ReplayKeyframes::Fast),
        "Standard" => Some(ReplayKeyframes::Standard),
        "Sparse" => Some(ReplayKeyframes::Sparse),
        _ => None,
    }
}

fn replay_audio_wire(value: ReplayAudio) -> &'static str {
    match value {
        ReplayAudio::Stereo => "Stereo",
        ReplayAudio::Mono => "Mono",
        ReplayAudio::Remove => "Remove",
    }
}

fn parse_replay_audio(value: &str) -> Option<ReplayAudio> {
    match value {
        "Stereo" => Some(ReplayAudio::Stereo),
        "Mono" => Some(ReplayAudio::Mono),
        "Remove" => Some(ReplayAudio::Remove),
        _ => None,
    }
}

fn replay_resolution_wire(value: ReplayResolution) -> &'static str {
    match value {
        ReplayResolution::FullHd => "FullHd",
        ReplayResolution::Hd => "Hd",
    }
}

fn parse_replay_resolution(value: &str) -> Option<ReplayResolution> {
    match value {
        "FullHd" => Some(ReplayResolution::FullHd),
        "Hd" => Some(ReplayResolution::Hd),
        _ => None,
    }
}

fn replay_codec_wire(value: ReplayCodec) -> &'static str {
    match value {
        ReplayCodec::Hevc => "Hevc",
        ReplayCodec::H264 => "H264",
    }
}

fn parse_replay_codec(value: &str) -> Option<ReplayCodec> {
    match value {
        "Hevc" => Some(ReplayCodec::Hevc),
        "H264" => Some(ReplayCodec::H264),
        _ => None,
    }
}

fn library_grouping_wire(value: LibraryGrouping) -> &'static str {
    match value {
        LibraryGrouping::Event => "Event",
        LibraryGrouping::Track => "Track",
    }
}

fn parse_library_grouping(value: &str) -> Option<LibraryGrouping> {
    match value {
        "Event" => Some(LibraryGrouping::Event),
        "Track" => Some(LibraryGrouping::Track),
        _ => None,
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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
