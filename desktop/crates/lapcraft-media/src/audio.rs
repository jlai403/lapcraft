use ffmpeg_next as ffmpeg;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ffmpeg::ChannelLayout;
use ffmpeg::software::resampling::Context as ResamplingContext;
use ffmpeg::util::frame::audio::Audio as AudioFrame;

use crate::{MediaError, ensure_ffmpeg_initialized, open_input, pts_to_duration, seek_input};

#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub timestamp: Duration,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

pub struct AudioDecoder {
    input: ffmpeg::format::context::Input,
    decoder: ffmpeg::codec::decoder::Audio,
    resampler: ResamplingContext,
    stream_index: usize,
    time_base: ffmpeg::Rational,
    origin_pts: i64,
    source_format: ffmpeg::format::Sample,
    source_layout: ChannelLayout,
    source_rate: u32,
    output_rate: u32,
    skip_until: Option<Duration>,
    input_eof: bool,
    drained: bool,
    flushed: bool,
    running_timestamp: Option<Duration>,
}

unsafe impl Send for AudioDecoder {}

impl AudioDecoder {
    pub fn open(path: &Path, output_rate: u32) -> Result<Option<Self>, MediaError> {
        ensure_ffmpeg_initialized()?;
        if output_rate == 0 {
            return Err(MediaError::Audio(
                "output sample rate must be positive".to_owned(),
            ));
        }
        let input = open_input(path)?;
        let Some(stream) = input.streams().best(ffmpeg::media::Type::Audio) else {
            return Ok(None);
        };
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let origin_pts = normalize_origin(stream.start_time());
        let parameters = stream.parameters();
        let context = ffmpeg::codec::context::Context::from_parameters(parameters)
            .map_err(|error| MediaError::Ffmpeg(format!("audio parameters: {error}")))?;
        let decoder = context
            .decoder()
            .audio()
            .map_err(|error| MediaError::Ffmpeg(format!("audio decoder: {error}")))?;
        let source_format = decoder.format();
        let source_rate = decoder.rate();
        let source_channels = decoder.channels();
        let declared_layout = decoder.channel_layout();
        let source_layout = if declared_layout.is_empty() || declared_layout.channels() <= 0 {
            ChannelLayout::default(i32::from(source_channels))
        } else {
            declared_layout
        };
        let resampler = make_resampler(source_format, source_layout, source_rate, output_rate)?;
        Ok(Some(Self {
            input,
            decoder,
            resampler,
            stream_index,
            time_base,
            origin_pts,
            source_format,
            source_layout,
            source_rate,
            output_rate,
            skip_until: None,
            input_eof: false,
            drained: false,
            flushed: false,
            running_timestamp: None,
        }))
    }

    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    pub fn next_chunk(&mut self) -> Result<Option<AudioChunk>, MediaError> {
        loop {
            let Some((timestamp, resampled)) = self.decode_next()? else {
                return Ok(None);
            };
            if let Some(chunk) = self.extract_chunk(timestamp, resampled)? {
                return Ok(Some(chunk));
            }
        }
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), MediaError> {
        seek_input(
            &mut self.input,
            self.stream_index,
            self.time_base,
            self.origin_pts,
            position,
        )?;
        self.decoder.flush();
        self.resampler = make_resampler(
            self.source_format,
            self.source_layout,
            self.source_rate,
            self.output_rate,
        )?;
        self.input_eof = false;
        self.drained = false;
        self.flushed = false;
        self.running_timestamp = None;
        self.skip_until = Some(position);
        Ok(())
    }

    fn decode_next(&mut self) -> Result<Option<(Option<Duration>, AudioFrame)>, MediaError> {
        if self.drained {
            return self.flush_resampler();
        }
        loop {
            let mut decoded = AudioFrame::empty();
            match self.decoder.receive_frame(&mut decoded) {
                Ok(()) => {
                    let timestamp = decoded
                        .timestamp()
                        .map(|pts| pts_to_duration((pts - self.origin_pts).max(0), self.time_base));
                    let resampled = self.resample_frame(&decoded)?;
                    return Ok(Some((timestamp, resampled)));
                }
                Err(ffmpeg::Error::Eof) => {
                    self.drained = true;
                    return self.flush_resampler();
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                    if !self.feed_packet()? {
                        self.drained = true;
                        return self.flush_resampler();
                    }
                }
                Err(error) => {
                    return Err(MediaError::Ffmpeg(format!("receive audio frame: {error}")));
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
                        MediaError::Ffmpeg(format!("send audio packet: {error}"))
                    })?;
                    return Ok(true);
                }
                Err(ffmpeg::Error::Eof) => {
                    self.input_eof = true;
                    self.decoder.send_eof().map_err(|error| {
                        MediaError::Ffmpeg(format!("drain audio decoder: {error}"))
                    })?;
                    return Ok(true);
                }
                Err(ffmpeg::Error::InvalidData) => continue,
                Err(error) => {
                    return Err(MediaError::Ffmpeg(format!("read audio packet: {error}")));
                }
            }
        }
    }

    fn resample_frame(&mut self, frame: &AudioFrame) -> Result<AudioFrame, MediaError> {
        let max_samples = ((frame.samples() as f64 * f64::from(self.output_rate)
            / f64::from(self.source_rate))
        .ceil() as usize)
            .saturating_add(256);
        let mut output = AudioFrame::new(stereo_format(), max_samples, ChannelLayout::STEREO);
        self.resampler
            .run(frame, &mut output)
            .map_err(|error| MediaError::Ffmpeg(format!("resample audio frame: {error}")))?;
        Ok(output)
    }

    fn flush_resampler(&mut self) -> Result<Option<(Option<Duration>, AudioFrame)>, MediaError> {
        if self.flushed {
            return Ok(None);
        }
        let mut output = AudioFrame::new(stereo_format(), 4096, ChannelLayout::STEREO);
        match self.resampler.flush(&mut output) {
            Ok(_) => {
                if output.samples() == 0 {
                    self.flushed = true;
                    return Ok(None);
                }
                Ok(Some((self.running_timestamp, output)))
            }
            Err(error) => {
                self.flushed = true;
                Err(MediaError::Ffmpeg(format!(
                    "flush audio resampler: {error}"
                )))
            }
        }
    }

    fn extract_chunk(
        &mut self,
        frame_timestamp: Option<Duration>,
        resampled: AudioFrame,
    ) -> Result<Option<AudioChunk>, MediaError> {
        let sample_frames = resampled.samples();
        if sample_frames == 0 {
            return Ok(None);
        }
        let plane = resampled.plane::<f32>(0);
        let available = (plane.len() / 2).min(sample_frames);
        let mut samples = plane[..available * 2].to_vec();
        let mut timestamp = frame_timestamp
            .or(self.running_timestamp)
            .unwrap_or_default();
        let duration = samples_duration(available, self.output_rate);
        if let Some(target) = self.skip_until {
            if timestamp + duration <= target {
                self.running_timestamp = Some(timestamp + duration);
                return Ok(None);
            }
            if timestamp < target {
                let trim_frames =
                    frames_between(timestamp, target, self.output_rate).min(available);
                samples.drain(..trim_frames * 2);
                timestamp += samples_duration(trim_frames, self.output_rate);
                if samples.is_empty() {
                    self.running_timestamp = Some(timestamp);
                    return Ok(None);
                }
            }
            self.skip_until = None;
        }
        let frames = samples.len() / 2;
        self.running_timestamp = Some(timestamp + samples_duration(frames, self.output_rate));
        Ok(Some(AudioChunk {
            timestamp,
            sample_rate: self.output_rate,
            channels: 2,
            samples,
        }))
    }
}

pub struct AudioOutput {
    _stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
    shared: Arc<AudioShared>,
    device_error: Arc<Mutex<Option<String>>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioOutputStats {
    pub underruns: u64,
    pub dropped_frames: u64,
    pub buffer_depth: Duration,
    pub estimated_drift_ms: f64,
}

struct AudioShared {
    state: Mutex<AudioState>,
}

struct AudioState {
    playing: bool,
    queue: VecDeque<f32>,
    queue_pts: Option<Duration>,
    video_pts: Duration,
    rate: f32,
    buffer_started: bool,
    underruns: u64,
    dropped_frames: u64,
    estimated_drift_ms: f64,
}

impl AudioState {
    fn new() -> Self {
        Self {
            playing: false,
            queue: VecDeque::new(),
            queue_pts: None,
            video_pts: Duration::ZERO,
            rate: 1.0,
            buffer_started: false,
            underruns: 0,
            dropped_frames: 0,
            estimated_drift_ms: 0.0,
        }
    }

    fn normalize_queue_clock(&mut self, sample_rate: u32) {
        let Some(queue_pts) = self.queue_pts else {
            return;
        };
        let drift = duration_signed_ms(queue_pts, self.video_pts);
        if self.buffer_started {
            self.estimated_drift_ms = drift;
        }
        if drift >= -40.0 {
            return;
        }
        let catch_up = media_frames_between(queue_pts, self.video_pts, sample_rate, self.rate);
        let queued_frames = self.queue.len() / 2;
        let drop_frames = catch_up.min(queued_frames);
        if drop_frames > 0 {
            self.queue.drain(..drop_frames * 2);
            self.dropped_frames += drop_frames as u64;
            let advanced = queue_pts + samples_duration(drop_frames, sample_rate);
            self.queue_pts = if self.queue.len() < 2 {
                None
            } else {
                Some(advanced)
            };
        }
    }

    fn render_frame(&mut self, sample_rate: u32) -> (f32, f32, bool) {
        if !self.playing {
            return (0.0, 0.0, false);
        }
        self.normalize_queue_clock(sample_rate);
        if let Some(queue_pts) = self.queue_pts {
            let drift = duration_signed_ms(queue_pts, self.video_pts);
            if drift > 40.0 {
                return (0.0, 0.0, false);
            }
        }
        if self.queue.len() < 2 {
            self.queue_pts = None;
            return (0.0, 0.0, self.buffer_started);
        }
        let left = self.queue.pop_front().unwrap_or(0.0);
        let right = self.queue.pop_front().unwrap_or(0.0);
        let next_pts = self.queue_pts.unwrap_or_default()
            + Duration::from_secs_f64(f64::from(self.rate) / f64::from(sample_rate));
        self.queue_pts = if self.queue.len() < 2 {
            None
        } else {
            Some(next_pts)
        };
        (left, right, false)
    }
}

impl AudioOutput {
    pub fn open() -> Result<Self, MediaError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| MediaError::Audio("no default output device".to_owned()))?;
        let supported = device
            .default_output_config()
            .map_err(|error| MediaError::Audio(format!("default output config: {error}")))?;
        let sample_format = supported.sample_format();
        let config: cpal::StreamConfig = supported.config();
        let sample_rate = config.sample_rate;
        let channels = config.channels;
        let shared = Arc::new(AudioShared {
            state: Mutex::new(AudioState::new()),
        });
        let device_error = Arc::new(Mutex::new(None));
        let error_slot = Arc::clone(&device_error);
        let error_callback = move |error: cpal::Error| {
            if let Ok(mut slot) = error_slot.lock() {
                *slot = Some(error.to_string());
            }
        };
        let stream = match sample_format {
            SampleFormat::F32 => {
                build_stream::<f32>(&device, config, Arc::clone(&shared), error_callback)?
            }
            SampleFormat::F64 => {
                build_stream::<f64>(&device, config, Arc::clone(&shared), error_callback)?
            }
            SampleFormat::I16 => {
                build_stream::<i16>(&device, config, Arc::clone(&shared), error_callback)?
            }
            SampleFormat::I32 => {
                build_stream::<i32>(&device, config, Arc::clone(&shared), error_callback)?
            }
            SampleFormat::U16 => {
                build_stream::<u16>(&device, config, Arc::clone(&shared), error_callback)?
            }
            other => {
                return Err(MediaError::Audio(format!(
                    "unsupported output sample format: {other}"
                )));
            }
        };
        stream
            .play()
            .map_err(|error| MediaError::Audio(format!("start output stream: {error}")))?;
        Ok(Self {
            _stream: stream,
            sample_rate,
            channels,
            shared,
            device_error,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn push(&self, chunk: &AudioChunk) {
        if chunk.sample_rate != self.sample_rate || chunk.channels != 2 {
            return;
        }
        let Ok(mut state) = self.shared.state.lock() else {
            return;
        };
        if state.queue.is_empty() {
            state.queue_pts = Some(chunk.timestamp);
        }
        state.queue.extend(chunk.samples.iter().copied());
        state.buffer_started = true;
        let max_frames = self.sample_rate as usize * 2;
        let queued_frames = state.queue.len() / 2;
        if queued_frames > max_frames {
            let overflow = queued_frames - max_frames;
            state.queue.drain(..overflow * 2);
            if let Some(pts) = state.queue_pts {
                state.queue_pts = Some(pts + samples_duration(overflow, self.sample_rate));
            }
            state.dropped_frames += overflow as u64;
        }
    }

    pub fn reset(&self, media_pts: Duration) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.queue.clear();
            state.queue_pts = Some(media_pts);
            state.video_pts = media_pts;
            state.buffer_started = false;
            state.estimated_drift_ms = 0.0;
        }
    }

    pub fn set_playing(&self, playing: bool) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.playing = playing;
        }
    }

    pub fn set_speed(&self, speed: f32) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.rate = if speed.is_finite() && speed > 0.0 {
                speed.clamp(0.25, 4.0)
            } else {
                1.0
            };
        }
    }

    pub fn update_video_clock(&self, video_pts: Duration) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.video_pts = video_pts;
            if let Some(queue_pts) = state.queue_pts
                && state.buffer_started
            {
                state.estimated_drift_ms = duration_signed_ms(queue_pts, video_pts);
            }
        }
    }

    pub fn stats(&self) -> AudioOutputStats {
        let (underruns, dropped_frames, depth_frames, estimated_drift_ms) =
            match self.shared.state.lock() {
                Ok(state) => (
                    state.underruns,
                    state.dropped_frames,
                    state.queue.len() / 2,
                    state.estimated_drift_ms,
                ),
                Err(_) => (0, 0, 0, 0.0),
            };
        AudioOutputStats {
            underruns,
            dropped_frames,
            buffer_depth: samples_duration(depth_frames, self.sample_rate),
            estimated_drift_ms,
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.device_error
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Arc<AudioShared>,
    error_callback: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, MediaError>
where
    T: SizedSample + FromSample<f32>,
{
    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels);
    let callback_shared = Arc::clone(&shared);
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let Ok(mut state) = callback_shared.state.lock() else {
                    for sample in data {
                        *sample = T::from_sample(0.0);
                    }
                    return;
                };
                let mut starved = false;
                for frame in data.chunks_mut(channels) {
                    let (left, right, frame_starved) = state.render_frame(sample_rate);
                    starved |= frame_starved;
                    if channels == 1 {
                        frame[0] = T::from_sample((left + right) * 0.5);
                    } else {
                        for (index, sample) in frame.iter_mut().enumerate() {
                            let value = match index {
                                0 => left,
                                1 => right,
                                _ => 0.0,
                            };
                            *sample = T::from_sample(value);
                        }
                    }
                }
                if starved {
                    state.underruns += 1;
                }
            },
            error_callback,
            None,
        )
        .map_err(|error| MediaError::Audio(format!("build output stream: {error}")))
}

fn make_resampler(
    source_format: ffmpeg::format::Sample,
    source_layout: ChannelLayout,
    source_rate: u32,
    output_rate: u32,
) -> Result<ResamplingContext, MediaError> {
    ResamplingContext::get(
        source_format,
        source_layout,
        source_rate,
        stereo_format(),
        ChannelLayout::STEREO,
        output_rate,
    )
    .map_err(|error| MediaError::Ffmpeg(format!("create audio resampler: {error}")))
}

fn stereo_format() -> ffmpeg::format::Sample {
    use ffmpeg::format::sample::Type;
    ffmpeg::format::Sample::F32(Type::Packed)
}

fn normalize_origin(start_time: i64) -> i64 {
    if start_time == i64::MIN {
        0
    } else {
        start_time
    }
}

fn samples_duration(frames: usize, sample_rate: u32) -> Duration {
    if sample_rate == 0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(frames as f64 / f64::from(sample_rate))
}

fn media_frames_between(from: Duration, to: Duration, sample_rate: u32, rate: f32) -> usize {
    let seconds = to.saturating_sub(from).as_secs_f64();
    (seconds * f64::from(sample_rate) / f64::from(rate))
        .round()
        .max(0.0) as usize
}

fn frames_between(from: Duration, to: Duration, sample_rate: u32) -> usize {
    if to <= from {
        return 0;
    }
    let seconds = to.saturating_sub(from).as_secs_f64();
    (seconds * f64::from(sample_rate)).ceil() as usize
}

fn duration_signed_ms(a: Duration, b: Duration) -> f64 {
    if a >= b {
        a.saturating_sub(b).as_secs_f64() * 1000.0
    } else {
        -(b.saturating_sub(a).as_secs_f64() * 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_samples(samples: &[f32], timestamp: Duration) -> AudioState {
        let mut state = AudioState::new();
        state.playing = true;
        state.queue.extend(samples.iter().copied());
        state.queue_pts = Some(timestamp);
        state.video_pts = timestamp;
        state.buffer_started = true;
        state
    }

    #[test]
    fn plays_queued_stereo_samples_and_counts_underrun() {
        let mut state = state_with_samples(&[0.25, -0.25, 0.5, -0.5], Duration::ZERO);
        assert_eq!(state.render_frame(1000), (0.25, -0.25, false));
        assert_eq!(state.render_frame(1000), (0.5, -0.5, false));
        assert_eq!(state.render_frame(1000), (0.0, 0.0, true));
    }

    #[test]
    fn waits_while_audio_is_ahead_of_video_clock() {
        let mut state = state_with_samples(&[0.5, 0.5], Duration::from_millis(100));
        state.video_pts = Duration::ZERO;
        assert_eq!(state.render_frame(1000), (0.0, 0.0, false));
        assert_eq!(state.estimated_drift_ms, 100.0);
        state.video_pts = Duration::from_millis(80);
        assert_eq!(state.render_frame(1000), (0.5, 0.5, false));
    }

    #[test]
    fn drops_stale_samples_when_audio_is_behind_video_clock() {
        let samples = vec![0.5_f32; 200];
        let mut state = state_with_samples(&samples, Duration::ZERO);
        state.video_pts = Duration::from_millis(50);
        let (left, right, starved) = state.render_frame(1000);
        assert_eq!((left, right, starved), (0.5, 0.5, false));
        assert_eq!(state.dropped_frames, 50);
        assert_eq!(state.queue_pts, Some(Duration::from_millis(51)));
        assert_eq!(state.queue.len(), 98);
    }

    #[test]
    fn paused_output_is_silent_and_keeps_queue() {
        let mut state = state_with_samples(&[0.5, -0.5], Duration::ZERO);
        state.playing = false;
        assert_eq!(state.render_frame(1000), (0.0, 0.0, false));
        assert_eq!(state.queue.len(), 2);
        state.playing = true;
        assert_eq!(state.render_frame(1000), (0.5, -0.5, false));
    }

    #[test]
    fn start_waiting_for_first_chunk_is_not_an_underrun() {
        let mut state = AudioState::new();
        state.playing = true;
        assert_eq!(state.render_frame(1000), (0.0, 0.0, false));
    }
}

#[cfg(test)]
mod speed_tests {
    use super::*;

    #[test]
    fn speed_advances_queued_audio_timestamp_faster() {
        let mut state = AudioState::new();
        state.playing = true;
        state.buffer_started = true;
        state.rate = 2.0;
        state.queue.extend(std::iter::repeat_n(0.5_f32, 8));
        state.queue_pts = Some(Duration::ZERO);
        let (left, right, starved) = state.render_frame(48_000);
        assert_eq!((left, right, starved), (0.5, 0.5, false));
        let pts = state.queue_pts.expect("queue clock should remain");
        assert!(pts >= Duration::from_micros(40));
        assert!(pts <= Duration::from_micros(43));
    }

    #[test]
    fn media_frames_between_scales_with_playback_rate() {
        assert_eq!(
            media_frames_between(Duration::ZERO, Duration::from_millis(100), 48_000, 2.0),
            2_400
        );
        assert_eq!(
            media_frames_between(Duration::ZERO, Duration::from_millis(100), 48_000, 0.5),
            9_600
        );
    }
}
