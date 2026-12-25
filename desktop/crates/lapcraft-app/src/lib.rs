mod capture;
mod catalog;
mod library;
mod player;
mod reencode;
mod replay;
pub mod secrets;

pub use capture::{
    CaptureConfig, CaptureEvent, CaptureHandle, TelemetryUiState, capture_save_lap, start_capture,
};
pub use catalog::Catalog;
pub use library::{LibrarySort, fastest_per_track, sort_summaries};
pub use player::{
    LapEvent, LapEventType, LapStats, PlaybackClock, PlayerSample, format_lap_time,
    interpolate_sample, lap_events, lap_samples, lap_stats_line, lap_time_ms, speed_unit,
    speed_value, stats_at,
};
pub use reencode::{ReencodeEvent, ReencodeHandle, start_reencode};
pub use replay::{
    HUD_PROBES, HudProbeView, HudSyncOutcome, ReplayEvent, ReplayHandle, ReplaySaveOutcome,
    ReplaySyncPreview, build_still, discard_pending, frame_step, lap_span_ms, remove_replay,
    snap_to_frame, start_replay_import, start_replay_save, start_replay_stills, sync_preview,
};
