use ffmpeg_next as ffmpeg;

use std::path::Path;

use ffmpeg::media::Type;

use crate::{MediaError, open_input, pts_to_duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipProbe {
    pub duration_ms: i64,
    pub frame_duration_us: i64,
}

impl ClipProbe {
    pub fn frame_ms(&self) -> i64 {
        (self.frame_duration_us / 1_000).max(1)
    }
}

pub fn probe_clip(path: &Path) -> Result<ClipProbe, MediaError> {
    let info = crate::probe(path)?;
    let duration_ms = info
        .duration
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let frame_duration_us = info
        .video
        .frame_rate
        .filter(|rate| *rate > 0.0)
        .map(|rate| (1_000_000.0 / rate).round() as i64)
        .unwrap_or(33_000)
        .max(1);
    Ok(ClipProbe {
        duration_ms,
        frame_duration_us,
    })
}

pub fn frame_times_us(path: &Path) -> Result<Vec<i64>, MediaError> {
    let mut input = open_input(path)?;
    let (stream_index, time_base, origin) = video_timing(&input)?;
    let mut times = Vec::new();
    for (stream, packet) in input.packets() {
        if stream.index() != stream_index {
            continue;
        }
        let Some(raw) = packet.pts().or_else(|| packet.dts()) else {
            continue;
        };
        let relative = (raw - origin).max(0);
        times.push(pts_to_duration(relative, time_base).as_micros() as i64);
    }
    times.sort_unstable();
    times.dedup();
    Ok(times)
}

pub fn keyframe_times_ms(path: &Path) -> Result<Vec<i64>, MediaError> {
    let mut input = open_input(path)?;
    let (stream_index, time_base, origin) = video_timing(&input)?;
    let mut times = Vec::new();
    for (stream, packet) in input.packets() {
        if stream.index() != stream_index || !packet.is_key() {
            continue;
        }
        let Some(raw) = packet.pts().or_else(|| packet.dts()) else {
            continue;
        };
        let relative = (raw - origin).max(0);
        times.push((pts_to_duration(relative, time_base).as_micros() / 1_000) as i64);
    }
    times.sort_unstable();
    times.dedup();
    Ok(times)
}

fn video_timing(
    input: &ffmpeg::format::context::Input,
) -> Result<(usize, ffmpeg::Rational, i64), MediaError> {
    let stream = input
        .streams()
        .best(Type::Video)
        .ok_or_else(|| MediaError::UnsupportedStream("no video stream".to_owned()))?;
    let origin = if stream.start_time() == i64::MIN {
        0
    } else {
        stream.start_time().max(0)
    };
    Ok((stream.index(), stream.time_base(), origin))
}
