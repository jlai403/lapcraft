use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use lapcraft_app::{HUD_PROBES, HudProbeView, HudSyncOutcome, frame_step, lap_span_ms};
use lapcraft_domain::Sample;
use lapcraft_domain::clip::progress::TrackProgress;
use lapcraft_domain::clip::{
    FrameTimeline, LapClock, SyncCheck, TrimRange, TrimTicks, check_sync, sync_trim_plan,
};
use lapcraft_formats::{
    LapRecord, ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayProfile,
    ReplayResolution, estimate_replay_bytes, estimated_original_bytes, replay_profile,
};
use lapcraft_storage::Settings;

#[derive(Clone, Debug, PartialEq)]
pub enum AutoSyncState {
    Reading,
    Hud(HudSyncOutcome),
    Failed,
    Manual,
}

pub struct ReplayScreenState {
    pub lap_id: String,
    pub record: LapRecord,
    pub samples: Vec<Sample>,
    pub had_clip: bool,
    pub source_ready: bool,
    pub duration_ms: i64,
    pub frame_duration_us: i64,
    pub frame_times: Vec<i64>,
    pub probes: Vec<HudProbeView>,
    pub sync_done: usize,
    pub sync_total: usize,
    pub auto_sync: AutoSyncState,
    pub lap_start_ms: Option<i64>,
    pub saving: bool,
    pub save_progress: f32,
    pub error: Option<String>,
    pub confirming_discard: bool,
    pub review_index: Option<usize>,
    pub quality_expanded: bool,
    pub replay_preset: ReplayPreset,
    pub replay_keyframes: ReplayKeyframes,
    pub replay_audio: ReplayAudio,
    pub replay_resolution: ReplayResolution,
    pub replay_codec: ReplayCodec,
}

impl ReplayScreenState {
    pub fn new(
        lap_id: &str,
        record: LapRecord,
        samples: Vec<Sample>,
        had_clip: bool,
        settings: &Settings,
    ) -> Self {
        Self {
            lap_id: lap_id.to_owned(),
            record,
            samples,
            had_clip,
            source_ready: false,
            duration_ms: 0,
            frame_duration_us: 33_000,
            frame_times: Vec::new(),
            probes: Vec::new(),
            sync_done: 0,
            sync_total: 0,
            auto_sync: AutoSyncState::Reading,
            lap_start_ms: None,
            saving: false,
            save_progress: 0.0,
            error: None,
            confirming_discard: false,
            review_index: None,
            quality_expanded: false,
            replay_preset: settings.replay_preset,
            replay_keyframes: settings.replay_keyframes,
            replay_audio: settings.replay_audio,
            replay_resolution: settings.replay_resolution,
            replay_codec: settings.replay_codec,
        }
    }

    pub fn profile(&self) -> ReplayProfile {
        replay_profile(
            self.replay_preset,
            self.replay_keyframes,
            self.replay_audio,
            self.replay_resolution,
            self.replay_codec,
        )
    }

    pub fn profile_label(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.replay_preset.label(),
            self.replay_resolution.label(),
            self.replay_codec.label(),
            self.replay_keyframes.label()
        )
    }

    pub fn span_ms(&self) -> i32 {
        lap_span_ms(&self.record)
    }

    pub fn clock(&self) -> Option<LapClock> {
        self.lap_start_ms
            .map(|start| LapClock::for_lap_start(start, self.record.lap_time_ms, self.span_ms()))
    }

    pub fn frame_timeline(&self) -> Option<FrameTimeline> {
        FrameTimeline::of(&self.frame_times)
    }

    pub fn trim_range(&self) -> Option<TrimRange> {
        let clock = self.clock()?;
        let frames = self.frame_timeline();
        sync_trim_plan(clock, self.duration_ms, frames.as_ref(), None)
    }

    pub fn sync_check(&self) -> Option<SyncCheck> {
        let clock = self.clock()?;
        let end_percent = TrackProgress::percent_at(
            &self.samples,
            self.record.start_tick_nanos,
            self.record.lap_time_ms,
        );
        Some(check_sync(clock, self.duration_ms, end_percent, 2.0))
    }

    pub fn save_enabled(&self) -> bool {
        self.source_ready
            && !self.saving
            && self.trim_range().is_some()
            && self.sync_check() == Some(SyncCheck::Ok)
    }

    pub fn estimates(&self, source_bytes: u64) -> (i64, i64) {
        let trimmed_ms = self
            .trim_range()
            .map(|range| (range.end_ms - range.start_ms).max(1))
            .unwrap_or(i64::from(self.record.lap_time_ms))
            .max(1);
        let estimated = estimate_replay_bytes(&self.profile(), trimmed_ms);
        let original = if source_bytes > 0 && self.duration_ms > 0 {
            estimated_original_bytes(source_bytes as i64, trimmed_ms, self.duration_ms)
        } else {
            0
        };
        (estimated, original)
    }

    pub fn sync_message(&self) -> Option<String> {
        let missing_text = |missing_ms: i64| {
            if missing_ms >= 1_000 {
                format!("{} s", (missing_ms as f64 / 1000.0 * 10.0).round() / 10.0)
            } else {
                format!("{missing_ms} ms")
            }
        };
        match self.sync_check()? {
            SyncCheck::Ok => None,
            SyncCheck::StartAfterLine { missing_ms } => Some(format!(
                "The selected start is past the start line by {}.",
                missing_text(missing_ms)
            )),
            SyncCheck::EndBeforeLine { missing_ms } => Some(format!(
                "The clip is shorter than the lap by {}.",
                missing_text(missing_ms)
            )),
            SyncCheck::ClipTooShort { missing_ms } => Some(format!(
                "The clip is shorter than the lap by {}.",
                missing_text(missing_ms)
            )),
            SyncCheck::EndNotAtLine { track_percent } => Some(format!(
                "The clip ends at {:.0}% of the lap instead of the line.",
                track_percent
            )),
        }
    }

    pub fn on_source_prepared(
        &mut self,
        duration_ms: i64,
        frame_duration_us: i64,
        frame_times: Vec<i64>,
        had_clip: bool,
    ) {
        self.duration_ms = duration_ms;
        self.frame_duration_us = frame_duration_us;
        self.frame_times = frame_times;
        self.had_clip = had_clip;
        self.source_ready = true;
        self.probes.clear();
        self.sync_done = 0;
        self.sync_total = HUD_PROBES;
        self.lap_start_ms = None;
        self.auto_sync = AutoSyncState::Reading;
        self.error = None;
    }

    pub fn on_sync_finished(&mut self, outcome: Option<HudSyncOutcome>) {
        match outcome {
            Some(outcome) => {
                self.lap_start_ms = Some(outcome.start_ms);
                self.auto_sync = AutoSyncState::Hud(outcome);
            }
            None => {
                self.lap_start_ms = None;
                self.auto_sync = AutoSyncState::Failed;
            }
        }
    }

    pub fn set_start_ms(&mut self, target_ms: i64) {
        let snapped = TrimTicks::snap_ms(target_ms, self.frame_timeline().as_ref());
        let span = i64::from(self.span_ms());
        let clamped = TrimTicks::clamp_start_ms(snapped, span, self.duration_ms);
        self.lap_start_ms = Some(clamped);
        self.auto_sync = AutoSyncState::Manual;
        self.error = None;
    }

    pub fn step_frames(&mut self, frames: i32) {
        let base = self.lap_start_ms.unwrap_or(0);
        let target = frame_step(&self.frame_times, base, frames, self.frame_duration_us);
        self.set_start_ms(target);
    }

    pub fn start_manual(&mut self) {
        let span = i64::from(self.span_ms());
        let start = self
            .lap_start_ms
            .unwrap_or(0)
            .clamp(0, (self.duration_ms - span).max(0));
        self.lap_start_ms = Some(start);
        self.auto_sync = AutoSyncState::Manual;
        self.error = None;
    }

    pub fn retry(&mut self) {
        self.error = None;
        self.probes.clear();
        self.sync_done = 0;
        self.sync_total = HUD_PROBES;
        self.lap_start_ms = None;
        self.auto_sync = AutoSyncState::Reading;
        self.saving = false;
        self.save_progress = 0.0;
    }

    pub fn cycle_preset(&mut self) {
        self.replay_preset = match self.replay_preset {
            ReplayPreset::Original => ReplayPreset::Balanced,
            ReplayPreset::Balanced => ReplayPreset::Compact,
            ReplayPreset::Compact => ReplayPreset::Original,
        };
    }

    pub fn cycle_keyframes(&mut self) {
        self.replay_keyframes = match self.replay_keyframes {
            ReplayKeyframes::Frame => ReplayKeyframes::Fast,
            ReplayKeyframes::Fast => ReplayKeyframes::Standard,
            ReplayKeyframes::Standard => ReplayKeyframes::Sparse,
            ReplayKeyframes::Sparse => ReplayKeyframes::Frame,
        };
    }

    pub fn cycle_audio(&mut self) {
        self.replay_audio = match self.replay_audio {
            ReplayAudio::Stereo => ReplayAudio::Mono,
            ReplayAudio::Mono => ReplayAudio::Remove,
            ReplayAudio::Remove => ReplayAudio::Stereo,
        };
    }

    pub fn toggle_resolution(&mut self) {
        self.replay_resolution = match self.replay_resolution {
            ReplayResolution::FullHd => ReplayResolution::Hd,
            ReplayResolution::Hd => ReplayResolution::FullHd,
        };
    }

    pub fn toggle_codec(&mut self) {
        self.replay_codec = match self.replay_codec {
            ReplayCodec::Hevc => ReplayCodec::H264,
            ReplayCodec::H264 => ReplayCodec::Hevc,
        };
    }
}

pub struct ReplayImages {
    pub thumbs: HashMap<i64, Arc<RenderImage>>,
    pub crops: HashMap<i64, Arc<RenderImage>>,
    pub start_still: Option<Arc<RenderImage>>,
    pub end_still: Option<Arc<RenderImage>>,
}

impl ReplayImages {
    pub fn new() -> Self {
        Self {
            thumbs: HashMap::new(),
            crops: HashMap::new(),
            start_still: None,
            end_still: None,
        }
    }

    pub fn clear(&mut self) {
        self.thumbs.clear();
        self.crops.clear();
        self.start_still = None;
        self.end_still = None;
    }
}

pub fn to_render_image(frame: lapcraft_media::FrameImage) -> Option<Arc<RenderImage>> {
    rgba_render_image(frame.width, frame.height, frame.rgba)
}

pub(crate) fn rgba_render_image(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
) -> Option<Arc<RenderImage>> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
}
