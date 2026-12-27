use ffmpeg_next as ffmpeg;

use std::path::Path;
use std::time::Duration;

use ffmpeg::media::Type;

use crate::{MediaError, ensure_ffmpeg_initialized, open_input};

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeResult {
    pub duration: Option<Duration>,
    pub video: VideoInfo,
    pub audio: Option<AudioInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: Option<f64>,
    pub pixel_format: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
}

pub fn probe(path: &Path) -> Result<ProbeResult, MediaError> {
    ensure_ffmpeg_initialized()?;
    let input = open_input(path)?;
    let duration = {
        let micros = input.duration();
        if micros > 0 {
            Some(Duration::from_micros(micros as u64))
        } else {
            None
        }
    };

    let video_stream = input
        .streams()
        .best(Type::Video)
        .ok_or_else(|| MediaError::UnsupportedStream("no video stream".to_owned()))?;
    let video_codec = video_stream.parameters().id().name().to_owned();
    let stream_rate = video_stream.avg_frame_rate();
    let declared_rate = video_stream.rate();
    let context = ffmpeg::codec::context::Context::from_parameters(video_stream.parameters())
        .map_err(|error| MediaError::Ffmpeg(format!("video parameters: {error}")))?;
    let decoder = context
        .decoder()
        .video()
        .map_err(|error| MediaError::Ffmpeg(format!("video decoder: {error}")))?;
    let frame_rate = [Some(stream_rate), Some(declared_rate), decoder.frame_rate()]
        .into_iter()
        .flatten()
        .find_map(valid_frame_rate);
    let video = VideoInfo {
        codec: video_codec,
        width: decoder.width(),
        height: decoder.height(),
        frame_rate,
        pixel_format: decoder
            .format()
            .descriptor()
            .map(|descriptor| descriptor.name().to_owned())
            .unwrap_or_else(|| "unknown".to_owned()),
    };
    drop(decoder);

    let audio = match input.streams().best(Type::Audio) {
        Some(audio_stream) => {
            let codec = audio_stream.parameters().id().name().to_owned();
            let context =
                ffmpeg::codec::context::Context::from_parameters(audio_stream.parameters())
                    .map_err(|error| MediaError::Ffmpeg(format!("audio parameters: {error}")))?;
            let decoder = context
                .decoder()
                .audio()
                .map_err(|error| MediaError::Ffmpeg(format!("audio decoder: {error}")))?;
            Some(AudioInfo {
                codec,
                sample_rate: decoder.rate(),
                channels: decoder.channels(),
            })
        }
        None => None,
    };

    Ok(ProbeResult {
        duration,
        video,
        audio,
    })
}

fn valid_frame_rate(rate: ffmpeg::Rational) -> Option<f64> {
    let numerator = rate.numerator();
    let denominator = rate.denominator();
    if numerator <= 0 || denominator <= 0 {
        return None;
    }
    Some(f64::from(numerator) / f64::from(denominator))
}
