use ffmpeg_next as ffmpeg;

mod audio;
mod frame;
mod probe;
mod timeline;
mod transcode;
mod trim;
mod video;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub use audio::{AudioChunk, AudioDecoder, AudioOutput, AudioOutputStats};
pub use frame::{
    FrameImage, HUD_READ_MAX_HEIGHT, HUD_READ_MAX_WIDTH, extract_frame_at, extract_hud_frame,
    frame_rgba, frame_scales,
};
pub use probe::{AudioInfo, ProbeResult, VideoInfo, probe};
pub use timeline::{ClipProbe, frame_times_us, keyframe_times_ms, probe_clip};
pub use transcode::{
    AudioMode, TranscodeProfile, VideoCodec, has_software_video_encoder, transcode,
};
pub use trim::{TrimOutput, TrimWindow, trim_remux};
pub use video::{PixelLayout, VideoDecoder, VideoFrame};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    NotFound(PathBuf),
    InvalidPath(PathBuf),
    UnsupportedStream(String),
    Ffmpeg(String),
    Audio(String),
    NoKeyframe,
    Cancelled,
    UnsupportedCodec(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(path) => write!(f, "file not found: {}", path.display()),
            Self::InvalidPath(path) => write!(f, "path is not valid UTF-8: {}", path.display()),
            Self::UnsupportedStream(message) => write!(f, "unsupported stream: {message}"),
            Self::Ffmpeg(message) => write!(f, "ffmpeg error: {message}"),
            Self::Audio(message) => write!(f, "audio error: {message}"),
            Self::NoKeyframe => write!(f, "no usable keyframe in the trim range"),
            Self::Cancelled => write!(f, "media job cancelled"),
            Self::UnsupportedCodec(name) => write!(f, "unsupported codec: {name}"),
        }
    }
}

impl std::error::Error for MediaError {}

pub(crate) fn ensure_ffmpeg_initialized() -> Result<(), MediaError> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| ffmpeg::init().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|message| MediaError::Ffmpeg(message.clone()))
        .copied()
}

pub(crate) fn open_input(path: &Path) -> Result<ffmpeg::format::context::Input, MediaError> {
    ensure_ffmpeg_initialized()?;
    if !path.exists() {
        return Err(MediaError::NotFound(path.to_path_buf()));
    }
    if path.to_str().is_none() {
        return Err(MediaError::InvalidPath(path.to_path_buf()));
    }
    ffmpeg::format::input(path)
        .map_err(|error| MediaError::Ffmpeg(format!("open {}: {error}", path.display())))
}

pub(crate) fn pts_to_duration(pts: i64, time_base: ffmpeg::Rational) -> Duration {
    let numerator = i128::from(time_base.numerator());
    let denominator = i128::from(time_base.denominator());
    if pts <= 0 || numerator <= 0 || denominator <= 0 {
        return Duration::ZERO;
    }
    let micros = (i128::from(pts) * numerator * 1_000_000 + denominator / 2) / denominator;
    Duration::from_micros(micros.max(0) as u64)
}

pub(crate) fn seek_input(
    input: &mut ffmpeg::format::context::Input,
    stream_index: usize,
    time_base: ffmpeg::Rational,
    origin_pts: i64,
    position: Duration,
) -> Result<(), MediaError> {
    let numerator = u128::from(time_base.numerator().max(1) as u32);
    let denominator = u128::from(time_base.denominator().max(1) as u32);
    let relative_ticks = position.as_nanos() * denominator / (numerator * 1_000_000_000);
    let relative_ticks = relative_ticks.min(i64::MAX as u128) as i64;
    let target = origin_pts.saturating_add(relative_ticks);
    let code = unsafe {
        ffmpeg::ffi::avformat_seek_file(
            input.as_mut_ptr(),
            stream_index as i32,
            i64::MIN,
            target,
            target,
            ffmpeg::ffi::AVSEEK_FLAG_BACKWARD,
        )
    };
    if code < 0 {
        return Err(MediaError::Ffmpeg(format!(
            "seek {} to {position:?}: {}",
            stream_index,
            ffmpeg::Error::from(code)
        )));
    }
    Ok(())
}
