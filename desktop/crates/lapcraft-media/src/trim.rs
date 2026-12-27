use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ffmpeg::Rational;
use ffmpeg::Rescale;
use ffmpeg::codec;
use ffmpeg::format;
use ffmpeg::media::Type;
use ffmpeg_next as ffmpeg;

use crate::{MediaError, ensure_ffmpeg_initialized, open_input};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrimWindow {
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrimOutput {
    pub start_offset_ms: i32,
}

pub fn trim_remux(
    source: &Path,
    output: &Path,
    window: TrimWindow,
    cancel: &AtomicBool,
) -> Result<TrimOutput, MediaError> {
    ensure_ffmpeg_initialized()?;
    if !source.is_file() {
        return Err(MediaError::NotFound(source.to_path_buf()));
    }
    if window.end_ms <= window.start_ms {
        return Err(MediaError::NoKeyframe);
    }
    let _ = std::fs::remove_file(output);
    let result = trim_remux_inner(source, output, window, cancel);
    if result.is_err() {
        let _ = std::fs::remove_file(output);
    }
    result
}

fn trim_remux_inner(
    source: &Path,
    output: &Path,
    window: TrimWindow,
    cancel: &AtomicBool,
) -> Result<TrimOutput, MediaError> {
    let keyframes = crate::keyframe_times_ms(source)?;
    let keyframe_ms = keyframes
        .iter()
        .rev()
        .find(|keyframe| **keyframe <= window.start_ms)
        .or_else(|| keyframes.first())
        .copied()
        .ok_or(MediaError::NoKeyframe)?;
    let mut input = open_input(source)?;
    let video_stream = input
        .streams()
        .best(Type::Video)
        .ok_or_else(|| MediaError::UnsupportedStream("no video stream".to_owned()))?;
    let video_index = video_stream.index();
    let video_time_base = video_stream.time_base();
    let video_origin = origin(video_stream.start_time());
    let video_parameters = video_stream.parameters();
    let audio = input.streams().best(Type::Audio).map(|stream| {
        (
            stream.index(),
            stream.time_base(),
            origin(stream.start_time()),
            stream.parameters(),
        )
    });

    input
        .seek(keyframe_ms * 1_000, ..)
        .map_err(|error| MediaError::Ffmpeg(format!("seek source: {error}")))?;

    let mut octx = format::output_as(output, "mp4")
        .map_err(|error| MediaError::Ffmpeg(format!("open output: {error}")))?;
    let mut video_out = octx
        .add_stream(codec::encoder::find(codec::Id::None))
        .map_err(|error| MediaError::Ffmpeg(format!("add video stream: {error}")))?;
    video_out.set_parameters(video_parameters);
    unsafe {
        (*video_out.parameters().as_mut_ptr()).codec_tag = 0;
    }
    if let Some((_, _, _, parameters)) = &audio {
        let mut audio_out = octx
            .add_stream(codec::encoder::find(codec::Id::None))
            .map_err(|error| MediaError::Ffmpeg(format!("add audio stream: {error}")))?;
        audio_out.set_parameters(parameters.clone());
        unsafe {
            (*audio_out.parameters().as_mut_ptr()).codec_tag = 0;
        }
    }
    octx.write_header()
        .map_err(|error| MediaError::Ffmpeg(format!("write header: {error}")))?;
    let video_out_tb = octx
        .stream(0)
        .ok_or_else(|| MediaError::Ffmpeg("missing video output stream".to_owned()))?
        .time_base();
    let audio_out_tb = if audio.is_some() {
        Some(
            octx.stream(1)
                .ok_or_else(|| MediaError::Ffmpeg("missing audio output stream".to_owned()))?
                .time_base(),
        )
    } else {
        None
    };

    let end_us = window.end_ms * 1_000;
    let stop_us = end_us + 1_000_000;
    let mut keyframe_us: Option<i64> = None;
    let mut max_video_us = i64::MIN;
    let mut samples_written = 0usize;
    for (stream, mut packet) in input.packets() {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        let ist_index = stream.index();
        let is_video = ist_index == video_index;
        let is_audio = audio.as_ref().is_some_and(|info| info.0 == ist_index);
        if !is_video && !is_audio {
            continue;
        }
        let (time_base, origin) = if is_video {
            (video_time_base, video_origin)
        } else {
            let info = audio.as_ref().unwrap();
            (info.1, info.2)
        };
        let Some(raw_pts) = packet.pts().or_else(|| packet.dts()) else {
            continue;
        };
        let raw_dts = packet.dts().unwrap_or(raw_pts);
        let time_us = (raw_pts - origin).rescale(time_base, (1, 1_000_000));
        let dts_us = (raw_dts - origin).rescale(time_base, (1, 1_000_000));
        if is_video {
            if keyframe_us.is_none() {
                if !packet.is_key() || (time_us - keyframe_ms * 1_000).abs() > 5_000 {
                    continue;
                }
                keyframe_us = Some(time_us);
            }
            let key = keyframe_us.unwrap();
            max_video_us = max_video_us.max(time_us);
            if max_video_us > stop_us {
                break;
            }
            if time_us < key || time_us > end_us {
                continue;
            }
            write_packet(
                &mut packet,
                &mut octx,
                0,
                time_us - key,
                dts_us - key,
                video_out_tb,
            )?;
            samples_written += 1;
        } else {
            let Some(key) = keyframe_us else {
                continue;
            };
            if time_us < key || time_us > end_us {
                continue;
            }
            let out_tb = audio_out_tb.unwrap();
            write_packet(
                &mut packet,
                &mut octx,
                1,
                time_us - key,
                dts_us - key,
                out_tb,
            )?;
            samples_written += 1;
        }
    }
    if samples_written == 0 {
        return Err(MediaError::NoKeyframe);
    }
    octx.write_trailer()
        .map_err(|error| MediaError::Ffmpeg(format!("write trailer: {error}")))?;
    if std::fs::metadata(output).map_or(true, |meta| meta.len() == 0) {
        return Err(MediaError::Ffmpeg(
            "muxer produced an empty file".to_owned(),
        ));
    }
    let key = keyframe_us.unwrap_or(keyframe_ms * 1_000);
    let offset_us = (window.start_ms * 1_000 - key).max(0);
    Ok(TrimOutput {
        start_offset_ms: ((offset_us + 500) / 1_000) as i32,
    })
}

fn write_packet(
    packet: &mut ffmpeg::Packet,
    octx: &mut format::context::Output,
    stream_index: usize,
    pts_us: i64,
    dts_us: i64,
    out_tb: Rational,
) -> Result<(), MediaError> {
    let pts = pts_us.rescale((1, 1_000_000), out_tb);
    let dts = dts_us.rescale((1, 1_000_000), out_tb);
    packet.set_pts(Some(pts));
    packet.set_dts(Some(dts));
    packet.set_stream(stream_index);
    packet.set_position(-1);
    packet
        .write_interleaved(octx)
        .map_err(|error| MediaError::Ffmpeg(format!("write packet: {error}")))?;
    Ok(())
}

fn origin(start_time: i64) -> i64 {
    if start_time == i64::MIN {
        0
    } else {
        start_time
    }
}
