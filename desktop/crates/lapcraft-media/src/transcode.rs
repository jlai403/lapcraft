use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ffmpeg::ChannelLayout;
use ffmpeg::Dictionary;
use ffmpeg::codec;
use ffmpeg::codec::encoder;
use ffmpeg::codec::flag::Flags as CodecFlags;
use ffmpeg::format;
use ffmpeg::format::Pixel;
use ffmpeg::format::Sample;
use ffmpeg::format::sample::Type as SampleType;
use ffmpeg::software::scaling::{Context as ScalingContext, flag::Flags as ScalingFlags};
use ffmpeg::util::frame::video::Video;
use ffmpeg_next as ffmpeg;

use crate::{AudioDecoder, MediaError, VideoDecoder, ensure_ffmpeg_initialized, probe};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioMode {
    Stereo,
    Mono,
    Remove,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranscodeProfile {
    pub width: u32,
    pub height: u32,
    pub codec: VideoCodec,
    pub video_bitrate: i64,
    pub keyframe_interval_seconds: f32,
    pub audio: AudioMode,
    pub audio_bitrate: i64,
}

pub fn transcode(
    source: &Path,
    output: &Path,
    profile: &TranscodeProfile,
    progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<(), MediaError> {
    ensure_ffmpeg_initialized()?;
    if !source.is_file() {
        return Err(MediaError::NotFound(source.to_path_buf()));
    }
    let _ = std::fs::remove_file(output);
    let result = transcode_inner(source, output, profile, progress, cancel);
    if result.is_err() {
        let _ = std::fs::remove_file(output);
    }
    result
}

fn transcode_inner(
    source: &Path,
    output: &Path,
    profile: &TranscodeProfile,
    progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<(), MediaError> {
    let info = probe(source)?;
    let duration_ms = info
        .duration
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let frame_rate = info.video.frame_rate.unwrap_or(60.0).max(1.0);
    let gop = ((f64::from(profile.keyframe_interval_seconds) * frame_rate).round() as u32).max(1);
    let audio_decoder = if profile.audio != AudioMode::Remove {
        AudioDecoder::open(source, 48_000)?
    } else {
        None
    };

    let mut octx = format::output_as(output, "mp4")
        .map_err(|error| MediaError::Ffmpeg(format!("open output: {error}")))?;
    let global_header = octx
        .format()
        .flags()
        .contains(format::flag::Flags::GLOBAL_HEADER);

    let video_codec = find_video_encoder(profile.codec)?;
    let video_out = octx
        .add_stream(video_codec)
        .map_err(|error| MediaError::Ffmpeg(format!("add video stream: {error}")))?;
    let video_out_index = video_out.index();
    let mut video_encoder = codec::context::Context::new_with_codec(video_codec)
        .encoder()
        .video()
        .map_err(|error| MediaError::Ffmpeg(format!("video encoder: {error}")))?;
    video_encoder.set_width(profile.width);
    video_encoder.set_height(profile.height);
    video_encoder.set_format(Pixel::YUV420P);
    video_encoder.set_time_base((1, 1_000_000));
    video_encoder.set_frame_rate(Some(ffmpeg::Rational::new(
        (frame_rate * 1000.0).round() as i32,
        1000,
    )));
    video_encoder.set_bit_rate(profile.video_bitrate.max(1) as usize);
    video_encoder.set_gop(gop);
    video_encoder.set_max_b_frames(0);
    if global_header {
        video_encoder.set_flags(CodecFlags::GLOBAL_HEADER);
    }
    let mut options = Dictionary::new();
    match video_codec.name() {
        "libx264" => {
            options.set("preset", "veryfast");
            options.set("g", &gop.to_string());
            options.set("keyint_min", &gop.to_string());
            options.set("sc_threshold", "0");
        }
        "libx265" => {
            options.set("preset", "veryfast");
            options.set("keyint", &gop.to_string());
            options.set("min-keyint", &gop.to_string());
            options.set("scenecut", "0");
        }
        _ => {}
    }
    let mut video_encoder = video_encoder
        .open_as_with(video_codec, options)
        .map_err(|error| MediaError::Ffmpeg(format!("open video encoder: {error}")))?;
    octx.stream_mut(video_out_index)
        .ok_or_else(|| MediaError::Ffmpeg("missing video output stream".to_owned()))?
        .set_parameters(&video_encoder);

    let audio_plan = if let Some(decoder) = audio_decoder {
        let layout = match profile.audio {
            AudioMode::Stereo => ChannelLayout::STEREO,
            AudioMode::Mono => ChannelLayout::MONO,
            AudioMode::Remove => ChannelLayout::STEREO,
        };
        let audio_codec = encoder::find_by_name("aac")
            .or_else(|| encoder::find(codec::Id::AAC))
            .ok_or_else(|| MediaError::UnsupportedCodec("aac".to_owned()))?;
        let audio_out = octx
            .add_stream(audio_codec)
            .map_err(|error| MediaError::Ffmpeg(format!("add audio stream: {error}")))?;
        let audio_out_index = audio_out.index();
        let mut audio_encoder = codec::context::Context::new_with_codec(audio_codec)
            .encoder()
            .audio()
            .map_err(|error| MediaError::Ffmpeg(format!("audio encoder: {error}")))?;
        audio_encoder.set_rate(48_000);
        audio_encoder.set_channel_layout(layout);
        audio_encoder.set_format(Sample::F32(SampleType::Planar));
        audio_encoder.set_bit_rate(profile.audio_bitrate.max(1) as usize);
        audio_encoder.set_time_base((1, 48_000));
        if global_header {
            audio_encoder.set_flags(CodecFlags::GLOBAL_HEADER);
        }
        let audio_encoder = audio_encoder
            .open_as(audio_codec)
            .map_err(|error| MediaError::Ffmpeg(format!("open audio encoder: {error}")))?;
        let mut stream = octx
            .stream_mut(audio_out_index)
            .ok_or_else(|| MediaError::Ffmpeg("missing audio output stream".to_owned()))?;
        stream.set_time_base((1, 48_000));
        stream.set_parameters(&audio_encoder);
        Some((decoder, layout, audio_encoder, audio_out_index))
    } else {
        None
    };

    octx.write_header()
        .map_err(|error| MediaError::Ffmpeg(format!("write header: {error}")))?;
    let video_out_tb = octx
        .stream(video_out_index)
        .ok_or_else(|| MediaError::Ffmpeg("missing video output stream".to_owned()))?
        .time_base();

    let mut decoder = VideoDecoder::open(source)?;
    let mut scaler = ScalingContext::get(
        Pixel::RGBA,
        info.video.width.max(1),
        info.video.height.max(1),
        Pixel::YUV420P,
        profile.width,
        profile.height,
        ScalingFlags::BILINEAR,
    )
    .map_err(|error| MediaError::Ffmpeg(format!("video scaler: {error}")))?;
    let mut converted = Video::new(Pixel::YUV420P, profile.width, profile.height);
    let mut frame_count = 0usize;
    let mut last_progress = 0.0f32;
    while let Some(frame) = decoder.next_frame()? {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        let mut rgba = Video::new(Pixel::RGBA, frame.width, frame.height);
        let stride = rgba.stride(0);
        let row_bytes = frame.width as usize * 4;
        {
            let data = rgba.data_mut(0);
            for row in 0..frame.height as usize {
                let source_start = row * row_bytes;
                let target_start = row * stride;
                data[target_start..target_start + row_bytes]
                    .copy_from_slice(&frame.data[source_start..source_start + row_bytes]);
            }
        }
        scaler
            .run(&rgba, &mut converted)
            .map_err(|error| MediaError::Ffmpeg(format!("scale video frame: {error}")))?;
        let pts_us = frame.timestamp.as_micros() as i64;
        converted.set_pts(Some(pts_us));
        converted.set_kind(ffmpeg::picture::Type::None);
        frame_count += 1;
        if duration_ms > 0 {
            let fraction = ((pts_us as f32 / 1_000.0) / duration_ms as f32).clamp(0.0, 0.99);
            if fraction >= last_progress + 0.01 {
                last_progress = fraction;
                progress(fraction);
            }
        }
        video_encoder
            .send_frame(&converted)
            .map_err(|error| MediaError::Ffmpeg(format!("send video frame: {error}")))?;
        drain_video_packets(&mut video_encoder, &mut octx, video_out_index, video_out_tb)?;
    }
    video_encoder
        .send_eof()
        .map_err(|error| MediaError::Ffmpeg(format!("drain video encoder: {error}")))?;
    drain_video_packets(&mut video_encoder, &mut octx, video_out_index, video_out_tb)?;

    if let Some((mut audio_decoder, layout, mut audio_encoder, audio_out_index)) = audio_plan {
        let audio_out_tb = octx
            .stream(audio_out_index)
            .ok_or_else(|| MediaError::Ffmpeg("missing audio output stream".to_owned()))?
            .time_base();
        let frame_size = audio_encoder.frame_size().max(1) as usize;
        let channel_count = layout.channels() as usize;
        let mut pending = vec![Vec::<f32>::new(); channel_count];
        let mut total_samples = 0usize;
        while let Some(chunk) = audio_decoder.next_chunk()? {
            if cancel.load(Ordering::Relaxed) {
                return Err(MediaError::Cancelled);
            }
            match profile.audio {
                AudioMode::Stereo => {
                    let mut index = 0;
                    while index + 1 < chunk.samples.len() {
                        pending[0].push(chunk.samples[index]);
                        pending[1].push(chunk.samples[index + 1]);
                        index += 2;
                    }
                }
                AudioMode::Mono => {
                    let mut index = 0;
                    while index + 1 < chunk.samples.len() {
                        pending[0].push((chunk.samples[index] + chunk.samples[index + 1]) * 0.5);
                        index += 2;
                    }
                }
                AudioMode::Remove => {}
            }
            while pending[0].len() >= frame_size {
                let mut audio_frame =
                    ffmpeg::frame::Audio::new(Sample::F32(SampleType::Planar), frame_size, layout);
                audio_frame.set_rate(48_000);
                audio_frame.set_pts(Some(total_samples as i64));
                for (channel, slot) in pending.iter_mut().enumerate() {
                    let plane = audio_frame.plane_mut::<f32>(channel);
                    plane[..frame_size].copy_from_slice(&slot[..frame_size]);
                    slot.drain(..frame_size);
                }
                total_samples += frame_size;
                audio_encoder
                    .send_frame(&audio_frame)
                    .map_err(|error| MediaError::Ffmpeg(format!("send audio frame: {error}")))?;
                drain_audio_packets(&mut audio_encoder, &mut octx, audio_out_index, audio_out_tb)?;
            }
        }
        let remainder = pending[0].len();
        if remainder > 0 {
            let mut audio_frame =
                ffmpeg::frame::Audio::new(Sample::F32(SampleType::Planar), frame_size, layout);
            audio_frame.set_rate(48_000);
            audio_frame.set_pts(Some(total_samples as i64));
            for (channel, slot) in pending.iter().enumerate() {
                let plane = audio_frame.plane_mut::<f32>(channel);
                plane[..remainder].copy_from_slice(&slot[..remainder]);
                for sample in &mut plane[remainder..frame_size] {
                    *sample = 0.0;
                }
            }
            audio_encoder
                .send_frame(&audio_frame)
                .map_err(|error| MediaError::Ffmpeg(format!("send audio frame: {error}")))?;
        }
        audio_encoder
            .send_eof()
            .map_err(|error| MediaError::Ffmpeg(format!("drain audio encoder: {error}")))?;
        drain_audio_packets(&mut audio_encoder, &mut octx, audio_out_index, audio_out_tb)?;
    }

    octx.write_trailer()
        .map_err(|error| MediaError::Ffmpeg(format!("write trailer: {error}")))?;
    if std::fs::metadata(output).map_or(true, |meta| meta.len() == 0) {
        return Err(MediaError::Ffmpeg(
            "encoder produced an empty file".to_owned(),
        ));
    }
    if frame_count == 0 {
        return Err(MediaError::UnsupportedStream(
            "no decodable video frames".to_owned(),
        ));
    }
    progress(1.0);
    Ok(())
}

pub fn has_software_video_encoder(codec: VideoCodec) -> bool {
    let name = match codec {
        VideoCodec::H264 => "libx264",
        VideoCodec::Hevc => "libx265",
    };
    encoder::find_by_name(name).is_some()
}

fn find_video_encoder(codec: VideoCodec) -> Result<ffmpeg::Codec, MediaError> {
    let name = match codec {
        VideoCodec::H264 => "libx264",
        VideoCodec::Hevc => "libx265",
    };
    encoder::find_by_name(name)
        .or_else(|| {
            encoder::find(match codec {
                VideoCodec::H264 => codec::Id::H264,
                VideoCodec::Hevc => codec::Id::HEVC,
            })
        })
        .ok_or_else(|| MediaError::UnsupportedCodec(name.to_owned()))
}

fn drain_video_packets(
    encoder: &mut encoder::Encoder,
    octx: &mut format::context::Output,
    stream_index: usize,
    out_tb: ffmpeg::Rational,
) -> Result<(), MediaError> {
    loop {
        let mut packet = ffmpeg::Packet::empty();
        match encoder.receive_packet(&mut packet) {
            Ok(()) => {
                packet.set_stream(stream_index);
                packet.rescale_ts((1, 1_000_000), out_tb);
                packet.set_position(-1);
                packet
                    .write_interleaved(octx)
                    .map_err(|error| MediaError::Ffmpeg(format!("write video packet: {error}")))?;
            }
            Err(ffmpeg::Error::Eof)
            | Err(ffmpeg::Error::Other {
                errno: ffmpeg::error::EAGAIN,
            }) => {
                return Ok(());
            }
            Err(error) => {
                return Err(MediaError::Ffmpeg(format!("receive video packet: {error}")));
            }
        }
    }
}

fn drain_audio_packets(
    encoder: &mut encoder::Encoder,
    octx: &mut format::context::Output,
    stream_index: usize,
    out_tb: ffmpeg::Rational,
) -> Result<(), MediaError> {
    loop {
        let mut packet = ffmpeg::Packet::empty();
        match encoder.receive_packet(&mut packet) {
            Ok(()) => {
                packet.set_stream(stream_index);
                packet.rescale_ts((1, 48_000), out_tb);
                packet.set_position(-1);
                packet
                    .write_interleaved(octx)
                    .map_err(|error| MediaError::Ffmpeg(format!("write audio packet: {error}")))?;
            }
            Err(ffmpeg::Error::Eof)
            | Err(ffmpeg::Error::Other {
                errno: ffmpeg::error::EAGAIN,
            }) => {
                return Ok(());
            }
            Err(error) => {
                return Err(MediaError::Ffmpeg(format!("receive audio packet: {error}")));
            }
        }
    }
}
