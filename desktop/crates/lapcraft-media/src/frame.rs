use std::path::Path;
use std::time::Duration;

use crate::{MediaError, PixelLayout, VideoDecoder, ensure_ffmpeg_initialized, probe};

pub const HUD_READ_MAX_WIDTH: u32 = 1920;
pub const HUD_READ_MAX_HEIGHT: u32 = 1080;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameImage {
    pub timestamp_ms: i64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl FrameImage {
    pub fn crop(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> Option<Self> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let left = x0.clamp(0, self.width as i32 - 1) as usize;
        let top = y0.clamp(0, self.height as i32 - 1) as usize;
        let right = x1.clamp(left as i32, self.width as i32 - 1) as usize;
        let bottom = y1.clamp(top as i32, self.height as i32 - 1) as usize;
        let width = right - left + 1;
        let height = bottom - top + 1;
        if width == 0 || height == 0 {
            return None;
        }
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in top..=bottom {
            let start = (y * self.width as usize + left) * 4;
            rgba.extend_from_slice(&self.rgba[start..start + width * 4]);
        }
        Some(Self {
            timestamp_ms: self.timestamp_ms,
            width: width as u32,
            height: height as u32,
            rgba,
        })
    }

    pub fn resize(&self, width: u32, height: u32) -> Option<Self> {
        if self.width == 0 || self.height == 0 || width == 0 || height == 0 {
            return None;
        }
        if self.width == width && self.height == height {
            return Some(self.clone());
        }
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for dy in 0..height {
            let fy = ((f64::from(dy) + 0.5) * f64::from(self.height) / f64::from(height) - 0.5)
                .clamp(0.0, f64::from(self.height - 1));
            let y0 = fy.floor() as u32;
            let y1 = (y0 + 1).min(self.height - 1);
            let wy = (fy - f64::from(y0)) as f32;
            for dx in 0..width {
                let fx = ((f64::from(dx) + 0.5) * f64::from(self.width) / f64::from(width) - 0.5)
                    .clamp(0.0, f64::from(self.width - 1));
                let x0 = fx.floor() as u32;
                let x1 = (x0 + 1).min(self.width - 1);
                let wx = (fx - f64::from(x0)) as f32;
                let dst = ((dy * width + dx) * 4) as usize;
                for channel in 0..4 {
                    let a = self.pixel(x0, y0, channel);
                    let b = self.pixel(x1, y0, channel);
                    let c = self.pixel(x0, y1, channel);
                    let d = self.pixel(x1, y1, channel);
                    let top = a * (1.0 - wx) + b * wx;
                    let bottom = c * (1.0 - wx) + d * wx;
                    rgba[dst + channel] =
                        (top * (1.0 - wy) + bottom * wy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Some(Self {
            timestamp_ms: self.timestamp_ms,
            width,
            height,
            rgba,
        })
    }

    pub fn thumbnail(&self) -> Option<Self> {
        self.resize(320, 180)
    }

    fn pixel(&self, x: u32, y: u32, channel: usize) -> f32 {
        let index = ((y * self.width + x) * 4) as usize + channel;
        f32::from(self.rgba[index])
    }
}

pub fn frame_scales(
    path: &Path,
    max_width: u32,
    max_height: u32,
) -> Result<(u32, u32), MediaError> {
    let info = probe(path)?;
    let width = info.video.width.max(1);
    let height = info.video.height.max(1);
    let scale = (f64::from(max_width) / f64::from(width))
        .min(f64::from(max_height) / f64::from(height))
        .min(1.0);
    Ok((
        ((f64::from(width) * scale).round() as u32).max(1),
        ((f64::from(height) * scale).round() as u32).max(1),
    ))
}

pub fn extract_frame_at(
    path: &Path,
    clip_ms: i64,
    max_width: u32,
    max_height: u32,
) -> Result<Option<FrameImage>, MediaError> {
    ensure_ffmpeg_initialized()?;
    let target_us = clip_ms.max(0) * 1_000;
    let timestamp = Duration::from_millis(clip_ms.max(0) as u64);
    let mut decoder = VideoDecoder::open_with_limits(path, Some(max_width), Some(max_height))?;
    decoder.seek(timestamp)?;
    let after = decoder.next_frame()?;
    let chosen = match after {
        Some(after) => {
            let after_us = after.timestamp.as_micros() as i64;
            if clip_ms <= 0 || after_us <= target_us {
                Some(after)
            } else {
                match decoder.frame_before(timestamp)? {
                    Some(before) => {
                        let before_us = before.timestamp.as_micros() as i64;
                        if (target_us - before_us).abs() < (after_us - target_us).abs() {
                            Some(before)
                        } else {
                            Some(after)
                        }
                    }
                    None => Some(after),
                }
            }
        }
        None => {
            if clip_ms <= 0 {
                None
            } else {
                decoder.frame_before(timestamp)?
            }
        }
    };
    Ok(chosen.map(|frame| FrameImage {
        timestamp_ms: frame.timestamp.as_millis() as i64,
        width: frame.width,
        height: frame.height,
        rgba: frame.data,
    }))
}

pub fn extract_hud_frame(path: &Path, clip_ms: i64) -> Result<Option<FrameImage>, MediaError> {
    extract_frame_at(path, clip_ms, HUD_READ_MAX_WIDTH, HUD_READ_MAX_HEIGHT)
}

pub fn frame_rgba(frame: &crate::VideoFrame) -> Option<FrameImage> {
    if frame.layout != PixelLayout::Rgba {
        return None;
    }
    Some(FrameImage {
        timestamp_ms: frame.timestamp.as_millis() as i64,
        width: frame.width,
        height: frame.height,
        rgba: frame.data.clone(),
    })
}
