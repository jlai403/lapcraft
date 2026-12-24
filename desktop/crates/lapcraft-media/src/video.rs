use ffmpeg_next as ffmpeg;

use std::path::Path;
use std::time::Duration;

use ffmpeg::codec::threading;
use ffmpeg::format::Pixel;
use ffmpeg::media::Type;
use ffmpeg::software::scaling::{Context as ScalingContext, flag::Flags};
use ffmpeg::util::frame::video::Video;

use crate::{MediaError, ensure_ffmpeg_initialized, open_input, pts_to_duration, seek_input};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelLayout {
    Rgba,
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub pts: i64,
    pub timestamp: Duration,
    pub width: u32,
    pub height: u32,
    pub layout: PixelLayout,
    pub data: Vec<u8>,
}

pub struct VideoDecoder {
    input: ffmpeg::format::context::Input,
    decoder: ffmpeg::codec::decoder::Video,
    scaler: ScalingContext,
    stream_index: usize,
    time_base: ffmpeg::Rational,
    origin_pts: i64,
    skip_until: Option<Duration>,
    input_eof: bool,
    drained: bool,
}

unsafe impl Send for VideoDecoder {}

impl VideoDecoder {
    pub fn open(path: &Path) -> Result<Self, MediaError> {
        Self::open_with_limits(path, None, None)
    }

    pub fn open_with_limits(
        path: &Path,
        max_width: Option<u32>,
        max_height: Option<u32>,
    ) -> Result<Self, MediaError> {
        ensure_ffmpeg_initialized()?;
        let input = open_input(path)?;
        let stream = input
            .streams()
            .best(Type::Video)
            .ok_or_else(|| MediaError::UnsupportedStream("no video stream".to_owned()))?;
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let origin_pts = normalize_origin(stream.start_time());
        let parameters = stream.parameters();
        let mut context = ffmpeg::codec::context::Context::from_parameters(parameters)
            .map_err(|error| MediaError::Ffmpeg(format!("video parameters: {error}")))?;
        let mut threading_config = threading::Config::kind(threading::Type::Frame);
        threading_config.count = ffmpeg_thread_count();
        context.set_threading(threading_config);
        let decoder = context
            .decoder()
            .video()
            .map_err(|error| MediaError::Ffmpeg(format!("video decoder: {error}")))?;
        let source_width = decoder.width();
        let source_height = decoder.height();
        let scale = [
            max_width.map(|limit| f64::from(limit) / f64::from(source_width)),
            max_height.map(|limit| f64::from(limit) / f64::from(source_height)),
        ]
        .into_iter()
        .flatten()
        .fold(1.0f64, f64::min);
        let output_width = ((f64::from(source_width) * scale).round() as u32).max(1);
        let output_height = ((f64::from(source_height) * scale).round() as u32).max(1);
        let scaler = ScalingContext::get(
            decoder.format(),
            source_width,
            source_height,
            Pixel::RGBA,
            output_width,
            output_height,
            Flags::BILINEAR,
        )
        .map_err(|error| MediaError::Ffmpeg(format!("video scaler: {error}")))?;
        Ok(Self {
            input,
            decoder,
            scaler,
            stream_index,
            time_base,
            origin_pts,
            skip_until: None,
            input_eof: false,
            drained: false,
        })
    }

    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>, MediaError> {
        loop {
            let Some(frame) = self.decode_next()? else {
                return Ok(None);
            };
            if let Some(target) = self.skip_until {
                if frame.timestamp.saturating_add(Duration::from_micros(1)) < target {
                    continue;
                }
                self.skip_until = None;
            }
            return Ok(Some(frame));
        }
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), MediaError> {
        self.seek_raw(position)?;
        self.skip_until = Some(position);
        Ok(())
    }

    pub fn frame_after(&mut self, position: Duration) -> Result<Option<VideoFrame>, MediaError> {
        self.seek_raw(position)?;
        while let Some(frame) = self.decode_next()? {
            if frame.timestamp > position {
                return Ok(Some(frame));
            }
        }
        Ok(None)
    }

    pub fn frame_before(&mut self, position: Duration) -> Result<Option<VideoFrame>, MediaError> {
        if position.is_zero() {
            return Ok(None);
        }
        let seek_target = position.saturating_sub(Duration::from_nanos(1));
        self.seek_raw(seek_target)?;
        let mut previous = None;
        while let Some(frame) = self.decode_next()? {
            if frame.timestamp >= position {
                break;
            }
            previous = Some(frame);
        }
        Ok(previous)
    }

    fn seek_raw(&mut self, position: Duration) -> Result<(), MediaError> {
        seek_input(
            &mut self.input,
            self.stream_index,
            self.time_base,
            self.origin_pts,
            position,
        )?;
        self.decoder.flush();
        self.input_eof = false;
        self.drained = false;
        self.skip_until = None;
        Ok(())
    }

    fn decode_next(&mut self) -> Result<Option<VideoFrame>, MediaError> {
        if self.drained {
            return Ok(None);
        }
        loop {
            let mut decoded = Video::empty();
            match self.decoder.receive_frame(&mut decoded) {
                Ok(()) => return self.convert_frame(&decoded).map(Some),
                Err(ffmpeg::Error::Eof) => {
                    self.drained = true;
                    return Ok(None);
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                    if !self.feed_packet()? {
                        return Ok(None);
                    }
                }
                Err(error) => {
                    return Err(MediaError::Ffmpeg(format!("receive video frame: {error}")));
                }
            }
        }
    }

    fn feed_packet(&mut self) -> Result<bool, MediaError> {
        if self.input_eof {
            return Ok(false);
        }
        loop {
            let mut packet = ffmpeg::Packet::empty();
            match packet.read(&mut self.input) {
                Ok(()) => {
                    if packet.stream() != self.stream_index {
                        continue;
                    }
                    self.decoder.send_packet(&packet).map_err(|error| {
                        MediaError::Ffmpeg(format!("send video packet: {error}"))
                    })?;
                    return Ok(true);
                }
                Err(ffmpeg::Error::Eof) => {
                    self.input_eof = true;
                    self.decoder.send_eof().map_err(|error| {
                        MediaError::Ffmpeg(format!("drain video decoder: {error}"))
                    })?;
                    return Ok(true);
                }
                Err(ffmpeg::Error::InvalidData) => continue,
                Err(error) => {
                    return Err(MediaError::Ffmpeg(format!("read video packet: {error}")));
                }
            }
        }
    }

    fn convert_frame(&mut self, decoded: &Video) -> Result<VideoFrame, MediaError> {
        let mut rgba = Video::empty();
        self.scaler
            .run(decoded, &mut rgba)
            .map_err(|error| MediaError::Ffmpeg(format!("convert video frame: {error}")))?;
        let width = rgba.width();
        let height = rgba.height();
        let stride = rgba.stride(0);
        let row_bytes = width as usize * 4;
        let source = rgba.data(0);
        let data = if stride == row_bytes {
            source[..row_bytes * height as usize].to_vec()
        } else {
            let mut pixels = Vec::with_capacity(row_bytes * height as usize);
            for row in 0..height as usize {
                let start = row * stride;
                pixels.extend_from_slice(&source[start..start + row_bytes]);
            }
            pixels
        };
        let raw_pts = decoded.timestamp().unwrap_or(self.origin_pts) - self.origin_pts;
        let pts = raw_pts.max(0);
        Ok(VideoFrame {
            pts,
            timestamp: pts_to_duration(pts, self.time_base),
            width,
            height,
            layout: PixelLayout::Rgba,
            data,
        })
    }
}

fn normalize_origin(start_time: i64) -> i64 {
    if start_time == i64::MIN {
        0
    } else {
        start_time
    }
}

fn ffmpeg_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(0)
}
