use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lapcraft_domain::Sample;
use lapcraft_media::{FrameImage, VideoDecoder, frame_rgba, probe};

const FRAME_MAX_W: u32 = 960;
const FRAME_MAX_H: u32 = 540;
const SAMPLE_HZ: u32 = 60;
const TAU: f32 = std::f32::consts::TAU;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpikeSample {
    pub time_ms: u32,
    pub speed_kph: f32,
    pub throttle: f32,
    pub brake: f32,
    pub gear: u32,
}

impl SpikeSample {
    fn zero() -> Self {
        Self { time_ms: 0, speed_kph: 0.0, throttle: 0.0, brake: 0.0, gear: 0 }
    }
}

struct Engine {
    duration_ms: u32,
    samples: Vec<Sample>,
    decoder: VideoDecoder,
    frame: FrameImage,
    lookahead: Option<FrameImage>,
    last_ms: u32,
}

impl Engine {
    fn open(path: &Path) -> Result<Self, String> {
        let metadata = probe(path).map_err(|error| error.to_string())?;
        let duration_ms = metadata.duration.map(|d| d.as_millis() as u32).unwrap_or(0);
        if duration_ms == 0 {
            return Err("video has no duration".into());
        }
        let mut decoder = VideoDecoder::open_with_limits(path, Some(FRAME_MAX_W), Some(FRAME_MAX_H))
            .map_err(|error| error.to_string())?;
        let frame = next_image(&mut decoder).ok_or_else(|| "video has no decodable frame".to_owned())?;
        let lookahead = next_image(&mut decoder);
        Ok(Self {
            duration_ms,
            samples: synth_samples(duration_ms),
            decoder,
            frame,
            lookahead,
            last_ms: 0,
        })
    }

    fn frame_at(&mut self, time_ms: u32) -> &[u8] {
        let t = time_ms.min(self.duration_ms);
        if t < self.last_ms {
            let _ = self.decoder.seek(Duration::from_millis(u64::from(t)));
            self.lookahead = None;
            if let Some(frame) = next_image(&mut self.decoder) {
                self.frame = frame;
            }
        }
        if self.lookahead.is_none() {
            self.lookahead = next_image(&mut self.decoder);
        }
        while let Some(next) = self.lookahead.take() {
            if frame_ms(&next) <= t {
                self.frame = next;
                self.lookahead = next_image(&mut self.decoder);
            } else {
                self.lookahead = Some(next);
                break;
            }
        }
        self.last_ms = t;
        &self.frame.rgba
    }

    fn sample_at_ms(&self, time_ms: u32) -> SpikeSample {
        if self.samples.is_empty() {
            return SpikeSample::zero();
        }
        let index = (u64::from(time_ms) * u64::from(SAMPLE_HZ) / 1000) as usize;
        sample_at(&self.samples, index.min(self.samples.len() - 1))
    }
}

fn frame_ms(frame: &FrameImage) -> u32 {
    frame.timestamp_ms.max(0) as u32
}

fn next_image(decoder: &mut VideoDecoder) -> Option<FrameImage> {
    decoder.next_frame().ok().flatten().and_then(|frame| frame_rgba(&frame))
}

fn sample_at(samples: &[Sample], index: usize) -> SpikeSample {
    let sample = &samples[index];
    SpikeSample {
        time_ms: (index as u64 * 1000 / u64::from(SAMPLE_HZ)) as u32,
        speed_kph: sample.speed_mps * 3.6,
        throttle: sample.throttle as f32 / 255.0,
        brake: sample.brake as f32 / 255.0,
        gear: sample.gear.max(1) as u32,
    }
}

fn synth_samples(duration_ms: u32) -> Vec<Sample> {
    let count = (u64::from(duration_ms) * u64::from(SAMPLE_HZ) / 1000 + 1) as usize;
    let seconds = duration_ms as f32 / 1000.0;
    let mut samples = Vec::with_capacity(count);
    let mut previous_speed = 0.0_f32;
    for index in 0..count {
        let t = index as f32 / SAMPLE_HZ as f32;
        let u = (t / seconds).clamp(0.0, 1.0);
        let corner = 0.5 + 0.5 * (u * TAU * 3.0 - 1.1).sin();
        let speed_kph = 90.0 + 210.0 * corner.powf(1.6);
        let speed_mps = speed_kph / 3.6;
        let accel = speed_mps - previous_speed;
        let throttle = if accel > 0.01 { 1.0 } else if accel < -0.01 { 0.0 } else { 0.35 };
        let brake = if accel < -0.05 { 1.0 } else { 0.0 };
        previous_speed = speed_mps;
        let mut sample = Sample::test_sample((t * 1e9) as i64, 1, index as i32);
        sample.speed_mps = speed_mps;
        sample.throttle = (throttle * 255.0) as i32;
        sample.brake = (brake * 255.0) as i32;
        sample.gear = (1 + (speed_kph / 42.0).floor() as i32).clamp(1, 7);
        sample.current_lap_time_ms = (t * 1000.0) as i32;
        samples.push(sample);
    }
    samples
}

fn resolve_path(raw: &str) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return path;
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path)
}

fn engine_mut(handle: u64) -> Option<&'static mut Engine> {
    if handle == 0 {
        return None;
    }
    Some(unsafe { &mut *(handle as *mut Engine) })
}

fn engine_ref(handle: u64) -> Option<&'static Engine> {
    if handle == 0 {
        return None;
    }
    Some(unsafe { &*(handle as *const Engine) })
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_engine_new(path: *const c_char) -> u64 {
    if path.is_null() {
        return 0;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return 0;
    };
    match Engine::open(&resolve_path(raw)) {
        Ok(engine) => Box::into_raw(Box::new(engine)) as u64,
        Err(_) => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_engine_free(handle: u64) {
    if handle != 0 {
        unsafe {
            drop(Box::from_raw(handle as *mut Engine));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_duration_ms(handle: u64) -> u32 {
    engine_ref(handle).map(|engine| engine.duration_ms).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_frame_width(handle: u64) -> u32 {
    engine_ref(handle).map(|engine| engine.frame.width).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_frame_height(handle: u64) -> u32 {
    engine_ref(handle).map(|engine| engine.frame.height).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_sample_count(handle: u64) -> u32 {
    engine_ref(handle).map(|engine| engine.samples.len() as u32).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_sample_at(handle: u64, index: u32) -> SpikeSample {
    let Some(engine) = engine_ref(handle) else {
        return SpikeSample::zero();
    };
    if engine.samples.is_empty() {
        return SpikeSample::zero();
    }
    sample_at(&engine.samples, (index as usize).min(engine.samples.len() - 1))
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_sample_at_ms(handle: u64, time_ms: u32) -> SpikeSample {
    engine_ref(handle).map(|engine| engine.sample_at_ms(time_ms)).unwrap_or_else(SpikeSample::zero)
}

#[unsafe(no_mangle)]
pub extern "C" fn spike_render_frame(handle: u64, time_ms: u32, out: *mut u8, out_len: usize) -> u32 {
    let Some(engine) = engine_mut(handle) else {
        return 0;
    };
    let pixels = engine.frame_at(time_ms);
    if out.is_null() || out_len < pixels.len() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), out, pixels.len());
    }
    pixels.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const DEMO: &str = "site/public/media/demo.mp4";

    fn open_demo() -> Engine {
        Engine::open(&resolve_path(DEMO)).unwrap()
    }

    #[test]
    fn opens_demo_and_decodes_frames() {
        let mut engine = open_demo();
        assert!(engine.duration_ms > 20_000);
        assert_eq!((engine.frame.width, engine.frame.height), (960, 540));
        let start = engine.frame_at(0).to_vec();
        let later = engine.frame_at(5_000).to_vec();
        assert_eq!(start.len(), 960 * 540 * 4);
        assert_ne!(start, later);
        assert!(later.chunks_exact(4).any(|px| px[0] > 8 || px[1] > 8 || px[2] > 8));
    }

    #[test]
    fn samples_cover_lap_with_speed_and_gears() {
        let engine = open_demo();
        assert!(engine.samples.len() > 1_000);
        let first = engine.sample_at_ms(0);
        let peak = (0..engine.samples.len())
            .map(|index| sample_at(&engine.samples, index).speed_kph)
            .fold(0.0_f32, f32::max);
        assert!(first.gear >= 1);
        assert!(peak > 250.0);
        assert!(engine.sample_at_ms(5_000).time_ms >= 4_000);
    }

    #[test]
    fn sequential_decode_stays_under_frame_budget() {
        let mut engine = open_demo();
        let started = Instant::now();
        let frames = 120_u32;
        for step in 0..frames {
            engine.frame_at(step * 33);
        }
        let elapsed = started.elapsed();
        assert!(elapsed.as_millis() < 4_000, "120 frames took {elapsed:?}");
    }
}
