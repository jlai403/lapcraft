use std::collections::VecDeque;
use std::fmt;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lapcraft_media::{AudioDecoder, AudioOutput, MediaError, VideoDecoder, VideoFrame, probe};

use crate::audio::{AudioMessage, AudioWorker};
use crate::video::{VideoMessage, VideoWorker};

const MAX_QUEUED_FRAMES: usize = 8;
const MIN_AUDIO_DEPTH: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackOptions {
    pub start: Duration,
    pub end: Option<Duration>,
    pub audio: bool,
    pub speed: f32,
    pub looping: bool,
}

impl Default for PlaybackOptions {
    fn default() -> Self {
        Self {
            start: Duration::ZERO,
            end: None,
            audio: true,
            speed: 1.0,
            looping: false,
        }
    }
}

#[derive(Debug)]
pub enum PlaybackError {
    Media(MediaError),
    InvalidBounds,
    MissingDuration,
}

impl fmt::Display for PlaybackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Media(error) => write!(formatter, "{error}"),
            Self::InvalidBounds => formatter.write_str("invalid playback bounds"),
            Self::MissingDuration => formatter.write_str("clip has no duration"),
        }
    }
}

impl std::error::Error for PlaybackError {}

impl From<MediaError> for PlaybackError {
    fn from(error: MediaError) -> Self {
        Self::Media(error)
    }
}

pub struct PlaybackFrame {
    pub timestamp: Duration,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct PlaybackTick {
    pub frame: Option<PlaybackFrame>,
    pub position: Duration,
    pub looped: bool,
    pub ended: bool,
    pub error: Option<String>,
}

struct PendingSeek {
    step: Option<i8>,
}

pub struct PlaybackEngine {
    video: VideoWorker,
    queue: VecDeque<VideoFrame>,
    generation: u64,
    playing: bool,
    looping: bool,
    speed: f32,
    start: Duration,
    end: Duration,
    anchor_media: Duration,
    anchor_instant: Instant,
    current_time: Duration,
    pending: Option<PendingSeek>,
    worker_eof: bool,
    ended: bool,
    loop_pending: bool,
    error: Option<String>,
    audio_output: Option<AudioOutput>,
    audio_worker: Option<AudioWorker>,
    pending_audio: Option<AudioMessage>,
    audio_generation: u64,
    audio_expected: bool,
    sync_audio_on_frame: bool,
    audio_error: Option<String>,
}

impl PlaybackEngine {
    pub fn open(path: &Path, options: PlaybackOptions) -> Result<Self, PlaybackError> {
        let info = probe(path)?;
        let duration = info.duration.ok_or(PlaybackError::MissingDuration)?;
        let start = options.start.min(duration);
        let end = options.end.unwrap_or(duration).min(duration);
        if end <= start {
            return Err(PlaybackError::InvalidBounds);
        }
        let decoder = VideoDecoder::open(path)?;
        let video = VideoWorker::spawn(decoder, false);
        let now = Instant::now();

        let mut audio_output = None;
        let mut audio_worker = None;
        let mut audio_error = None;
        let audio_expected = info.audio.is_some();
        if options.audio && audio_expected {
            match AudioOutput::open() {
                Ok(output) => match AudioDecoder::open(path, output.sample_rate()) {
                    Ok(Some(decoder)) => {
                        output.reset(start);
                        output.set_speed(normalized_speed(options.speed));
                        output.set_playing(false);
                        audio_worker = Some(AudioWorker::spawn(decoder, options.speed));
                        audio_output = Some(output);
                    }
                    Ok(None) => {}
                    Err(error) => audio_error = Some(format!("audio: {error}")),
                },
                Err(error) => audio_error = Some(format!("audio: {error}")),
            }
        }
        if let Some(worker) = audio_worker.as_ref() {
            worker.control.request_seek(1, start);
        }

        let engine = Self {
            video,
            queue: VecDeque::new(),
            generation: 1,
            playing: false,
            looping: options.looping,
            speed: normalized_speed(options.speed),
            start,
            end,
            anchor_media: start,
            anchor_instant: now,
            current_time: start,
            pending: Some(PendingSeek { step: None }),
            worker_eof: false,
            ended: false,
            loop_pending: false,
            error: None,
            audio_output,
            audio_worker,
            pending_audio: None,
            audio_generation: 1,
            audio_expected,
            sync_audio_on_frame: true,
            audio_error,
        };
        engine.video.control.request_seek(1, start);
        Ok(engine)
    }

    pub fn play(&mut self) {
        if self.error.is_some() {
            return;
        }
        let now = Instant::now();
        if self.clock_now(now) >= self.end {
            self.begin_seek(self.start);
        }
        self.anchor_instant = now;
        self.playing = true;
        self.worker_eof = false;
        self.ended = false;
        self.video.control.set_playing(true);
    }

    pub fn pause(&mut self) {
        let now = Instant::now();
        self.anchor_media = self.clock_now(now);
        self.anchor_instant = now;
        self.playing = false;
        self.video.control.set_playing(false);
        if let Some(output) = self.audio_output.as_ref() {
            output.set_playing(false);
        }
    }

    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn is_looping(&self) -> bool {
        self.looping
    }

    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        let speed = normalized_speed(speed);
        if (speed - self.speed).abs() < 1e-4 {
            return;
        }
        let now = Instant::now();
        let position = self.clock_now(now).clamp(self.start, self.end);
        self.anchor_media = position;
        self.anchor_instant = now;
        self.speed = speed;
        if let Some(output) = self.audio_output.as_ref() {
            output.set_speed(speed);
        }
        if let Some(worker) = self.audio_worker.as_ref() {
            worker.control.set_speed(speed);
            self.audio_generation += 1;
            worker.control.request_seek(self.audio_generation, position);
            if let Some(output) = self.audio_output.as_ref() {
                output.reset(position);
                output.set_playing(false);
            }
            self.pending_audio = None;
            self.sync_audio_on_frame = false;
        }
    }

    pub fn bounds(&self) -> (Duration, Duration) {
        (self.start, self.end)
    }

    pub fn has_audio(&self) -> bool {
        self.audio_expected && self.audio_output.is_some()
    }

    pub fn audio_error(&self) -> Option<&str> {
        self.audio_error.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn position(&self) -> Duration {
        self.position_at(Instant::now())
    }

    pub fn position_at(&self, now: Instant) -> Duration {
        self.clock_now(now).clamp(self.start, self.end)
    }

    pub fn seek(&mut self, target: Duration) {
        if self.error.is_some() {
            return;
        }
        let target = target.clamp(self.start, self.end);
        self.begin_seek(target);
    }

    pub fn step_frame(&mut self, direction: i8) {
        if direction == 0 || self.error.is_some() {
            return;
        }
        let now = Instant::now();
        if self.playing {
            self.playing = false;
            self.video.control.set_playing(false);
            if let Some(output) = self.audio_output.as_ref() {
                output.set_playing(false);
            }
        }
        let from = self.current_time.clamp(self.start, self.end);
        if direction < 0 && from <= self.start {
            return;
        }
        if direction > 0 && from >= self.end {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        self.video.control.request_step(generation, direction, from);
        self.queue.clear();
        self.pending = Some(PendingSeek {
            step: Some(direction),
        });
        self.worker_eof = false;
        self.ended = false;
        self.loop_pending = false;
        self.anchor_media = from;
        self.anchor_instant = now;
        self.prepare_audio_seek(from);
    }

    fn begin_seek(&mut self, target: Duration) {
        let now = Instant::now();
        let target = target.clamp(self.start, self.end);
        self.generation += 1;
        let generation = self.generation;
        self.video.control.request_seek(generation, target);
        self.queue.clear();
        self.pending = Some(PendingSeek { step: None });
        self.worker_eof = false;
        self.ended = false;
        self.loop_pending = false;
        self.anchor_media = target;
        self.anchor_instant = now;
        self.prepare_audio_seek(target);
    }

    fn prepare_audio_seek(&mut self, target: Duration) {
        if let Some(output) = self.audio_output.as_ref() {
            output.reset(target);
            output.set_playing(false);
            self.sync_audio_on_frame = true;
            self.pending_audio = None;
            self.audio_generation += 1;
        }
    }

    fn sync_audio_seek(&mut self, target: Duration) {
        if let Some(worker) = self.audio_worker.as_ref() {
            worker.control.request_seek(self.audio_generation, target);
        }
        if let Some(output) = self.audio_output.as_ref() {
            output.reset(target);
            output.set_playing(false);
        }
        self.pending_audio = None;
        self.sync_audio_on_frame = false;
    }

    fn clock_now(&self, now: Instant) -> Duration {
        if self.pending.is_some() {
            return self.anchor_media;
        }
        if self.playing {
            let elapsed = now
                .saturating_duration_since(self.anchor_instant)
                .as_secs_f64();
            let position = self.anchor_media.as_secs_f64() + elapsed * f64::from(self.speed);
            let cap = self.end.as_secs_f64();
            Duration::from_secs_f64(position.min(cap))
        } else {
            self.anchor_media
        }
    }

    pub fn tick(&mut self, now: Instant) -> PlaybackTick {
        let mut tick = PlaybackTick::default();
        self.drain_video();
        let target = self.clock_now(now);
        if let Some(frame) = self.present_due(now, target) {
            tick.frame = Some(frame);
        }
        let at_end = target >= self.end
            || (self.worker_eof && self.queue.is_empty() && self.pending.is_none());
        if self.playing && at_end && self.pending.is_none() {
            if self.looping {
                self.begin_seek(self.start);
                self.anchor_instant = now;
                self.video.control.set_playing(true);
                self.ended = false;
                tick.looped = true;
            } else {
                self.playing = false;
                self.video.control.set_playing(false);
                self.anchor_media = self.end;
                self.anchor_instant = now;
                self.ended = true;
            }
        }
        if let Some(error) = self.video.take_error() {
            self.error = Some(error);
            self.playing = false;
            self.video.control.set_playing(false);
        }
        if let Some(error) = self.audio_worker.as_ref().and_then(AudioWorker::take_error) {
            self.audio_error = Some(error);
            self.audio_worker = None;
            self.audio_output = None;
            self.pending_audio = None;
        }
        if let Some(error) = self.audio_output.as_ref().and_then(AudioOutput::take_error) {
            self.audio_error = Some(error);
        }
        self.pump_audio();
        if let Some(output) = self.audio_output.as_ref() {
            output.update_video_clock(self.clock_now(now));
            output.set_playing(self.playing && self.pending.is_none() && !self.ended);
        }
        tick.position = self.clock_now(now).clamp(self.start, self.end);
        tick.ended = self.ended;
        tick.error = self.error.clone();
        tick
    }

    fn drain_video(&mut self) {
        while self.queue.len() < MAX_QUEUED_FRAMES {
            match self.video.rx.try_recv() {
                Ok(VideoMessage::Frame { generation, frame }) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.queue.push_back(frame);
                }
                Ok(VideoMessage::End { generation }) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.worker_eof = true;
                    if self.queue.is_empty() && self.pending.is_some() {
                        self.finish_pending_edge();
                    }
                }
                Ok(VideoMessage::StepEdge { generation }) => {
                    if generation != self.generation {
                        continue;
                    }
                    if self.pending.is_some() {
                        self.finish_pending_edge();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
    }

    fn finish_pending_edge(&mut self) {
        let target = self.anchor_media;
        self.pending = None;
        self.current_time = target;
        if self.sync_audio_on_frame {
            self.sync_audio_seek(target);
        }
    }

    fn present_due(&mut self, now: Instant, target: Duration) -> Option<PlaybackFrame> {
        let chosen = if self.pending.is_some() {
            self.queue.pop_front()
        } else {
            let mut chosen = None;
            while let Some(front) = self.queue.front() {
                if front.timestamp <= target + Duration::from_millis(1) {
                    chosen = self.queue.pop_front();
                } else {
                    break;
                }
            }
            chosen
        }?;
        let timestamp = chosen.timestamp;
        if let Some(pending) = self.pending.take() {
            if pending.step.is_some() && (timestamp < self.start || timestamp > self.end) {
                if self.sync_audio_on_frame {
                    self.sync_audio_seek(self.anchor_media);
                }
                return None;
            }
            self.anchor_media = timestamp.clamp(self.start, self.end);
            self.anchor_instant = now;
            self.current_time = timestamp;
            self.ended = false;
            if self.sync_audio_on_frame {
                self.sync_audio_seek(timestamp);
            }
        } else {
            self.current_time = timestamp;
        }
        Some(PlaybackFrame {
            timestamp,
            width: chosen.width,
            height: chosen.height,
            data: chosen.data,
        })
    }

    fn pump_audio(&mut self) {
        let Some(output) = self.audio_output.as_ref() else {
            return;
        };
        let want = self.playing && self.pending.is_none() && !self.ended;
        loop {
            if !want && output.stats().buffer_depth >= MIN_AUDIO_DEPTH {
                break;
            }
            if let Some(message) = self.pending_audio.take() {
                if message.generation == self.audio_generation {
                    output.push(&message.chunk);
                }
                continue;
            }
            let Some(worker) = self.audio_worker.as_ref() else {
                break;
            };
            match worker.rx.try_recv() {
                Ok(message) => {
                    if message.generation != self.audio_generation {
                        continue;
                    }
                    if want || output.stats().buffer_depth < MIN_AUDIO_DEPTH {
                        output.push(&message.chunk);
                    } else {
                        self.pending_audio = Some(message);
                        break;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
    }
}

impl Drop for PlaybackEngine {
    fn drop(&mut self) {
        self.video.control.shutdown();
        if let Some(worker) = self.audio_worker.as_mut() {
            worker.shutdown();
        }
    }
}

fn normalized_speed(speed: f32) -> f32 {
    if speed.is_finite() && speed > 0.0 {
        speed.clamp(0.25, 4.0)
    } else {
        1.0
    }
}
