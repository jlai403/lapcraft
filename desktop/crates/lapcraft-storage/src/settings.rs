use lapcraft_formats::{
    ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayProfile, ReplayResolution,
    replay_profile,
};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub ps5_ip: String,
    pub imperial_units: bool,
    pub telemetry_hud: bool,
    pub default_playback_speed: f32,
    pub chart_window_seconds: i32,
    pub library_grouping: LibraryGrouping,
    pub analytics_enabled: bool,
    pub analytics_prompt_shown: bool,
    pub analytics_internal: Option<bool>,
    pub account_email: String,
    pub sync_settings: bool,
    pub auto_publish: bool,
    pub auto_publish_prompt_shown: bool,
    pub auto_publish_prompt_pending: bool,
    pub event_tags: bool,
    pub open_edit_after_capture: bool,
    pub receive_from_iphone: bool,
    pub first_run_complete: bool,
    pub onboarding_complete: bool,
    pub seed_version: i32,
    pub current_tcs: Option<i32>,
    pub current_brake_balance: Option<i32>,
    pub developer_tools: bool,
    pub hide_from_dock: bool,
    pub replay_preset: ReplayPreset,
    pub replay_keyframes: ReplayKeyframes,
    pub replay_audio: ReplayAudio,
    pub replay_resolution: ReplayResolution,
    pub replay_codec: ReplayCodec,
    pub update_last_checked_ms: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryGrouping {
    #[default]
    Event,
    Track,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            ps5_ip: String::new(),
            imperial_units: false,
            telemetry_hud: true,
            default_playback_speed: 1.0,
            chart_window_seconds: 5,
            library_grouping: LibraryGrouping::Event,
            analytics_enabled: false,
            analytics_prompt_shown: false,
            analytics_internal: None,
            account_email: String::new(),
            sync_settings: true,
            auto_publish: false,
            auto_publish_prompt_shown: false,
            auto_publish_prompt_pending: false,
            event_tags: false,
            open_edit_after_capture: true,
            receive_from_iphone: false,
            first_run_complete: false,
            onboarding_complete: false,
            seed_version: 0,
            current_tcs: None,
            current_brake_balance: None,
            developer_tools: false,
            hide_from_dock: false,
            replay_preset: ReplayPreset::Balanced,
            replay_keyframes: ReplayKeyframes::Frame,
            replay_audio: ReplayAudio::Stereo,
            replay_resolution: ReplayResolution::FullHd,
            replay_codec: ReplayCodec::Hevc,
            update_last_checked_ms: 0,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .map(Settings::sanitize)
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        super::store::write_atomic(path, text.as_bytes())
    }

    pub fn sanitize(mut self) -> Self {
        self.default_playback_speed = self.default_playback_speed.clamp(0.5, 2.0);
        self.chart_window_seconds = self.chart_window_seconds.clamp(2, 10);
        self.version = 1;
        self
    }

    pub fn replay_profile(&self) -> ReplayProfile {
        replay_profile(
            self.replay_preset,
            self.replay_keyframes,
            self.replay_audio,
            self.replay_resolution,
            self.replay_codec,
        )
    }

    pub fn set_ps5_ip(&mut self, raw: &str) -> bool {
        match lapcraft_domain::normalize_ipv4(raw) {
            Some(normalized) => {
                self.ps5_ip = normalized;
                true
            }
            None => false,
        }
    }
}
