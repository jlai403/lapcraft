mod capture;
mod capture_runtime;
mod catalog;
pub mod events;
mod file_route;
mod library;
pub mod net;
mod player;
pub mod profiles;
mod reencode;
mod replay;
pub mod secrets;

pub use capture::{
    CaptureConfig, CaptureEvent, CaptureHandle, PS5_ADDRESS_NOTICE, TelemetryUiState,
    capture_config_from_settings, capture_save_lap, ps5_configured, start_capture,
};
pub use capture_runtime::CaptureRuntime;
pub use catalog::Catalog;
pub use events::{
    RefreshResult, auto_tag_lap, event_suggestions, refresh_events, repair_championship_tags,
    repair_daily_tags,
};
pub use file_route::{FileRoute, classify_path, classify_urls};
pub use library::{LibrarySort, fastest_per_track, sort_summaries};
pub use net::{HttpRequest, HttpResponse, HttpTransport, UreqTransport};
pub use player::{
    LapEvent, LapEventType, LapStats, PlaybackClock, PlayerSample, format_lap_time,
    interpolate_sample, lap_events, lap_samples, lap_stats_line, lap_time_ms, speed_unit,
    speed_value, stats_at,
};
pub use profiles::{
    GridStatsClient, ProfileError, merge_imported_profiles, parse_api_profile, parse_api_profiles,
    parse_gridstats_profile, refresh_profiles, stale_driver_psns,
};
pub use reencode::{ReencodeEvent, ReencodeHandle, start_reencode};
pub use replay::{
    HUD_PROBES, HudProbeView, HudSyncOutcome, ReplayEvent, ReplayHandle, ReplaySaveOutcome,
    ReplaySyncPreview, build_still, discard_pending, frame_step, lap_span_ms, remove_replay,
    snap_to_frame, start_replay_import, start_replay_save, start_replay_stills, sync_preview,
};
