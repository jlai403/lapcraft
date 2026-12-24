use super::{FrameTimeline, LapClock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrimRange {
    pub start_ms: i64,
    pub end_ms: i64,
}

pub fn sync_trim_plan(
    clock: LapClock,
    source_duration_ms: i64,
    frames: Option<&FrameTimeline>,
    measured_end_ms: Option<i64>,
) -> Option<TrimRange> {
    if clock.trim_in_ms() < 0 {
        return None;
    }
    let end_ms = measured_end_ms.unwrap_or_else(|| clock.trim_out_ms());
    if end_ms > source_duration_ms {
        return None;
    }
    if end_ms <= clock.trim_in_ms() {
        return None;
    }
    match frames {
        None => Some(TrimRange {
            start_ms: clock.trim_in_ms(),
            end_ms,
        }),
        Some(timeline) => Some(TrimRange {
            start_ms: (timeline.frame_at(clock.trim_in_ms() * 1_000) + 500) / 1_000,
            end_ms: (timeline.frame_at(end_ms * 1_000) + 500) / 1_000,
        }),
    }
}

pub struct TrimTail {
    stop_us: i64,
    last_video_us: i64,
}

impl TrimTail {
    pub const TAIL_GUARD_US: i64 = 1_000_000;

    pub fn new(end_us: i64) -> Self {
        Self {
            stop_us: end_us + Self::TAIL_GUARD_US,
            last_video_us: i64::MIN,
        }
    }

    pub fn on_sample(&mut self, video: bool, time_us: i64) -> bool {
        if !video {
            return false;
        }
        if time_us > self.last_video_us {
            self.last_video_us = time_us;
        }
        self.last_video_us > self.stop_us
    }
}

pub struct TrimTicks;

impl TrimTicks {
    pub const INTERVALS_MS: [i64; 8] = [500, 1_000, 2_000, 5_000, 10_000, 15_000, 30_000, 60_000];

    pub fn interval_ms(duration_ms: i64, width_px: f32, min_spacing_px: f32) -> i64 {
        if duration_ms <= 0 || width_px <= 0.0 {
            return 1_000;
        }
        Self::INTERVALS_MS
            .into_iter()
            .find(|interval| width_px * (*interval as f32) / (duration_ms as f32) >= min_spacing_px)
            .unwrap_or(*Self::INTERVALS_MS.last().unwrap())
    }

    pub fn x_at(ms: i64, duration_ms: i64, width_px: f32) -> f32 {
        if duration_ms <= 0 || width_px <= 0.0 {
            return 0.0;
        }
        let clamped = ms.clamp(0, duration_ms) as f32;
        clamped / duration_ms as f32 * width_px
    }

    pub fn time_at(x: f32, duration_ms: i64, width_px: f32) -> i64 {
        if duration_ms <= 0 || width_px <= 0.0 {
            return 0;
        }
        let value = x / width_px * duration_ms as f32;
        round_f32_to_i64(value).clamp(0, duration_ms)
    }

    pub fn snap_ms(ms: i64, frames: Option<&FrameTimeline>) -> i64 {
        frames.map_or(ms, |timeline| (timeline.frame_at(ms * 1_000) + 500) / 1_000)
    }

    pub fn clamp_start_ms(ms: i64, span_ms: i64, duration_ms: i64) -> i64 {
        ms.clamp(0, (duration_ms - span_ms).max(0))
    }

    pub fn inset_x(x: f32, width_px: f32, inset_px: f32) -> f32 {
        x.clamp(inset_px, (width_px - inset_px).max(inset_px))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SyncCheck {
    Ok,
    StartAfterLine { missing_ms: i64 },
    EndBeforeLine { missing_ms: i64 },
    ClipTooShort { missing_ms: i64 },
    EndNotAtLine { track_percent: f32 },
}

pub fn check_sync(
    clock: LapClock,
    source_duration_ms: i64,
    end_track_percent: f32,
    tolerance_percent: f32,
) -> SyncCheck {
    if clock.trim_in_ms() < 0 {
        return SyncCheck::StartAfterLine {
            missing_ms: -clock.trim_in_ms(),
        };
    }
    if clock.trim_out_ms() > source_duration_ms {
        return SyncCheck::EndBeforeLine {
            missing_ms: clock.trim_out_ms() - source_duration_ms,
        };
    }
    if end_track_percent.abs() > tolerance_percent
        && (end_track_percent - 100.0).abs() > tolerance_percent
    {
        return SyncCheck::EndNotAtLine {
            track_percent: end_track_percent,
        };
    }
    SyncCheck::Ok
}

pub fn for_sync(
    clock: LapClock,
    source_duration_ms: i64,
    frames: Option<&FrameTimeline>,
    measured_end_ms: Option<i64>,
) -> Option<TrimRange> {
    sync_trim_plan(clock, source_duration_ms, frames, measured_end_ms)
}

pub fn snap_ms(ms: i64, frames: Option<&FrameTimeline>) -> i64 {
    TrimTicks::snap_ms(ms, frames)
}

fn round_f32_to_i64(value: f32) -> i64 {
    (f64::from(value) + 0.5).floor() as i64
}
