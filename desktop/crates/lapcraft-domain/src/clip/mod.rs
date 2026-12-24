pub mod clock;
pub mod progress;
pub mod timeline;
pub mod trim;

pub use clock::LapClock;
pub use progress::{TrackAlignment, TrackProgress, TrackProgressTable};
pub use timeline::FrameTimeline;
pub use trim::{
    SyncCheck, TrimRange, TrimTail, TrimTicks, check_sync, for_sync, snap_ms, sync_trim_plan,
};
