#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod blood;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use blood::{
    ALT_GAP_MS, BLUR_RADIUS, CELL_H, CELL_W, Calibration, DIFF_SCALE, HudBox, HudFit, HudGlyphs,
    HudRead, HudSync, HudVote, MASK_THRESHOLD, Prepared, Read, SLOT_MARGIN, TIMER_CELLS, UPSCALE,
    calibrate, format_timer, frame_rect, gray_from_rgba, prepare, probe_positions, read, read_near,
};

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub mod glyphs;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub mod reader;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub mod sync;

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub use glyphs::{GlyphTemplate, HudGlyphs, hole_expectation, ncc};
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub use reader::{
    ALT_GAP_MS, BLUR_RADIUS, CELL_H, CELL_W, Calibration, DIFF_SCALE, HudBox, MASK_THRESHOLD,
    Placement, Prepared, Read, SLOT_MARGIN, TIMER_CELLS, UPSCALE, calibrate, cell_blocks,
    format_timer, frame_rect, gray_from_rgba, hole_count, prepare, read, read_near,
};
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub use sync::{HudFit, HudRead, HudSync, HudVote, probe_positions};
