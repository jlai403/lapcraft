use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayPreset {
    Original,
    #[default]
    Balanced,
    Compact,
}

impl ReplayPreset {
    pub const ALL: [Self; 3] = [Self::Original, Self::Balanced, Self::Compact];

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Balanced => "Balanced",
            Self::Compact => "Compact",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayKeyframes {
    #[default]
    Frame,
    Fast,
    Standard,
    Sparse,
}

impl ReplayKeyframes {
    pub fn label(self) -> &'static str {
        match self {
            Self::Frame => "Frame (0.1 s)",
            Self::Fast => "Fast (0.5 s)",
            Self::Standard => "Standard (1 s)",
            Self::Sparse => "Sparse (2 s)",
        }
    }

    pub fn seconds(self) -> f32 {
        match self {
            Self::Frame => 0.1,
            Self::Fast => 0.5,
            Self::Standard => 1.0,
            Self::Sparse => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayAudio {
    #[default]
    Stereo,
    Mono,
    Remove,
}

impl ReplayAudio {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stereo => "Stereo 96 kbps",
            Self::Mono => "Mono 64 kbps",
            Self::Remove => "Remove audio",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayResolution {
    #[default]
    FullHd,
    Hd,
}

impl ReplayResolution {
    pub const ALL: [Self; 2] = [Self::FullHd, Self::Hd];

    pub fn label(self) -> &'static str {
        match self {
            Self::FullHd => "1080p",
            Self::Hd => "720p",
        }
    }

    pub fn width(self) -> i32 {
        match self {
            Self::FullHd => 1920,
            Self::Hd => 1280,
        }
    }

    pub fn height(self) -> i32 {
        match self {
            Self::FullHd => 1080,
            Self::Hd => 720,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayCodec {
    #[default]
    Hevc,
    H264,
}

impl ReplayCodec {
    pub const ALL: [Self; 2] = [Self::Hevc, Self::H264];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hevc => "HEVC",
            Self::H264 => "H.264",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Hevc => "video/hevc",
            Self::H264 => "video/avc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayProfile {
    pub transcode: bool,
    pub width: i32,
    pub height: i32,
    pub codec: ReplayCodec,
    pub video_bitrate: i32,
    pub keyframe_interval_seconds: f32,
    pub audio: ReplayAudio,
    pub audio_bitrate: i32,
}

impl ReplayProfile {
    pub fn video_mime(&self) -> &'static str {
        self.codec.mime()
    }

    pub fn audio_enabled(&self) -> bool {
        self.audio != ReplayAudio::Remove && self.audio_bitrate > 0
    }
}

pub fn replay_profile(
    preset: ReplayPreset,
    keyframes: ReplayKeyframes,
    audio: ReplayAudio,
    resolution: ReplayResolution,
    codec: ReplayCodec,
) -> ReplayProfile {
    let video_bitrate = match preset {
        ReplayPreset::Original | ReplayPreset::Balanced => 5_000_000,
        ReplayPreset::Compact => 3_000_000,
    };
    ReplayProfile {
        transcode: preset != ReplayPreset::Original,
        width: resolution.width(),
        height: resolution.height(),
        codec,
        video_bitrate,
        keyframe_interval_seconds: keyframes.seconds(),
        audio,
        audio_bitrate: match audio {
            ReplayAudio::Stereo => 96_000,
            ReplayAudio::Mono => 64_000,
            ReplayAudio::Remove => 0,
        },
    }
}

pub fn preset_caption(preset: ReplayPreset) -> &'static str {
    match preset {
        ReplayPreset::Original => {
            "Stores the trimmed clip as-is. Largest files, no quality loss, slowest scrubbing."
        }
        ReplayPreset::Balanced => {
            "HEVC, about 5 Mbps at 60 fps. Clips are about 50% smaller and seek faster. Resolution is chosen below."
        }
        ReplayPreset::Compact => {
            "~3 Mbps at 60 fps. Replays ~75% smaller, slightly softer, fastest scrubbing. Pick 720p in Advanced for the smallest files."
        }
    }
}

pub fn keyframes_caption(keyframes: ReplayKeyframes) -> &'static str {
    match keyframes {
        ReplayKeyframes::Frame => {
            "Smoothest scrubbing. An exact seek decodes at most six frames. About 35% larger than Fast."
        }
        ReplayKeyframes::Fast => {
            "About 25% smaller than Frame; an exact seek may decode up to 30 frames."
        }
        ReplayKeyframes::Standard => "Balanced scrub speed and size.",
        ReplayKeyframes::Sparse => "Smallest files. Dragging steps in bigger jumps.",
    }
}

pub fn audio_caption(audio: ReplayAudio) -> &'static str {
    match audio {
        ReplayAudio::Stereo => "Keeps engine audio in stereo.",
        ReplayAudio::Mono => "About 5% smaller, centred audio.",
        ReplayAudio::Remove => "Smallest; replays have no audio.",
    }
}

pub fn resolution_caption(resolution: ReplayResolution) -> &'static str {
    match resolution {
        ReplayResolution::FullHd => "Native detail; larger files.",
        ReplayResolution::Hd => "About 25% smaller than 1080p; slightly softer on large screens.",
    }
}

pub fn codec_caption(codec: ReplayCodec) -> &'static str {
    match codec {
        ReplayCodec::Hevc => "About half the size of H.264 at the same quality.",
        ReplayCodec::H264 => "Larger files, but plays on older devices without HEVC.",
    }
}

const SHORT_GOP_SECONDS: f32 = 0.2;
const SHORT_GOP_PERCENT: i64 = 135;

pub fn estimate_replay_bytes(profile: &ReplayProfile, duration_ms: i64) -> i64 {
    if !profile.transcode || duration_ms <= 0 {
        return 0;
    }
    let audio_bits = if profile.audio == ReplayAudio::Remove {
        0
    } else {
        profile.audio_bitrate
    };
    let bytes = (i64::from(profile.video_bitrate) + i64::from(audio_bits)) * duration_ms / 8_000;
    if profile.keyframe_interval_seconds <= SHORT_GOP_SECONDS {
        bytes * SHORT_GOP_PERCENT / 100
    } else {
        bytes
    }
}

pub fn estimated_original_bytes(
    source_bytes: i64,
    trimmed_ms: i64,
    source_duration_ms: i64,
) -> i64 {
    if source_bytes <= 0 || source_duration_ms <= 0 || trimmed_ms <= 0 {
        return 0;
    }
    source_bytes * trimmed_ms / source_duration_ms
}
