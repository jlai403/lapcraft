use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gpui::{
    Action, AnyElement, App, AppContext as _, Bounds, Context, FocusHandle, ImageSource,
    KeyBinding, KeyBindingContextPredicate, ObjectFit, QuitMode, Render, RenderImage, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, img, prelude::*, px, rgb,
    size,
};
use gpui_platform::application;
use image::{Frame as ImageFrame, RgbaImage};
use lapcraft_media::{
    AudioChunk, AudioDecoder, AudioOutput, ProbeResult, VideoDecoder, VideoFrame, probe,
};

const COLOR_BACKGROUND: u32 = 0x0b1020;
const COLOR_PANEL: u32 = 0x111827;
const COLOR_BORDER: u32 = 0x1f2937;
const COLOR_TEXT: u32 = 0xe5e7eb;
const COLOR_MUTED: u32 = 0x94a3b8;
const COLOR_ERROR: u32 = 0xf87171;

actions!(
    media_spike,
    [
        TogglePrimary,
        SeekBackward,
        SeekForward,
        StepBackward,
        StepForward,
        ToggleReference,
        QuitSpike,
    ]
);

struct Args {
    primary: PathBuf,
    reference: PathBuf,
    seconds: Option<Duration>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut primary = None;
        let mut reference = None;
        let mut seconds = None;
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--primary" => {
                    primary = Some(PathBuf::from(
                        arguments
                            .next()
                            .ok_or_else(|| "--primary requires a path".to_owned())?,
                    ));
                }
                "--reference" => {
                    reference = Some(PathBuf::from(
                        arguments
                            .next()
                            .ok_or_else(|| "--reference requires a path".to_owned())?,
                    ));
                }
                "--seconds" => {
                    let value = arguments
                        .next()
                        .ok_or_else(|| "--seconds requires a number".to_owned())?;
                    let parsed: f64 = value
                        .parse()
                        .map_err(|_| format!("invalid --seconds value: {value}"))?;
                    if !parsed.is_finite() || parsed <= 0.0 {
                        return Err(format!("--seconds must be positive: {value}"));
                    }
                    seconds = Some(Duration::from_secs_f64(parsed));
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        }
        Ok(Self {
            primary: primary.ok_or_else(|| "missing --primary".to_owned())?,
            reference: reference.ok_or_else(|| "missing --reference".to_owned())?,
            seconds,
        })
    }

    fn usage() -> &'static str {
        "usage: media_spike --primary <path> --reference <path> [--seconds N]"
    }
}

struct VideoControlState {
    generation: u64,
    seek: Option<Duration>,
    step: Option<(i8, Duration)>,
    playing: bool,
    shutdown: bool,
}

struct VideoControl {
    state: Mutex<VideoControlState>,
    condvar: Condvar,
}

impl VideoControl {
    fn new(playing: bool) -> Self {
        Self {
            state: Mutex::new(VideoControlState {
                generation: 0,
                seek: None,
                step: None,
                playing,
                shutdown: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn request_seek(&self, generation: u64, target: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.seek = Some(target);
            state.step = None;
            self.condvar.notify_all();
        }
    }

    fn request_step(&self, generation: u64, direction: i8, from: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.step = Some((direction, from));
            state.seek = None;
            state.playing = false;
            self.condvar.notify_all();
        }
    }

    fn set_playing(&self, playing: bool) {
        if let Ok(mut state) = self.state.lock()
            && state.playing != playing
        {
            state.playing = playing;
            self.condvar.notify_all();
        }
    }

    fn shutdown(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.shutdown = true;
            self.condvar.notify_all();
        }
    }

    fn is_aborted(&self, generation: u64) -> bool {
        self.state
            .lock()
            .map(|state| state.shutdown || state.generation != generation)
            .unwrap_or(true)
    }

    fn wait_timeout(&self, duration: Duration) {
        if let Ok(state) = self.state.lock() {
            let _ = self.condvar.wait_timeout(state, duration);
        }
    }
}

struct AudioControlState {
    generation: u64,
    seek: Option<Duration>,
    shutdown: bool,
}

struct AudioControl {
    state: Mutex<AudioControlState>,
    condvar: Condvar,
}

impl AudioControl {
    fn new() -> Self {
        Self {
            state: Mutex::new(AudioControlState {
                generation: 0,
                seek: None,
                shutdown: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn request_seek(&self, generation: u64, target: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.seek = Some(target);
            self.condvar.notify_all();
        }
    }

    fn shutdown(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.shutdown = true;
            self.condvar.notify_all();
        }
    }

    fn is_aborted(&self, generation: u64) -> bool {
        self.state
            .lock()
            .map(|state| state.shutdown || state.generation != generation)
            .unwrap_or(true)
    }

    fn wait_timeout(&self, duration: Duration) {
        if let Ok(state) = self.state.lock() {
            let _ = self.condvar.wait_timeout(state, duration);
        }
    }
}

type ErrorSlot = Arc<Mutex<Option<String>>>;

enum VideoMessage {
    Frame {
        generation: u64,
        frame: VideoFrame,
        decode_time: Duration,
    },
    End {
        generation: u64,
    },
    StepEdge {
        generation: u64,
    },
}

struct AudioMessage {
    generation: u64,
    chunk: AudioChunk,
}

struct DecodedFrame {
    frame: VideoFrame,
}

struct VideoWorker {
    rx: Receiver<VideoMessage>,
    control: Arc<VideoControl>,
    error_slot: ErrorSlot,
    join: Option<JoinHandle<()>>,
}

struct AudioWorker {
    rx: Receiver<AudioMessage>,
    control: Arc<AudioControl>,
    error_slot: ErrorSlot,
    join: Option<JoinHandle<()>>,
}

impl VideoWorker {
    fn spawn(mut decoder: VideoDecoder, control: Arc<VideoControl>) -> Self {
        let (tx, rx) = mpsc::sync_channel(8);
        let error_slot = Arc::new(Mutex::new(None));
        let thread_control = Arc::clone(&control);
        let thread_errors = Arc::clone(&error_slot);
        let join = thread::spawn(move || {
            loop {
                let action = next_video_action(&thread_control);
                match action {
                    VideoAction::Shutdown => return,
                    VideoAction::Seek { generation, target } => {
                        if let Err(error) = decoder.seek(target) {
                            set_error(&thread_errors, format!("video seek: {error}"));
                            return;
                        }
                        let started = Instant::now();
                        match decoder.next_frame() {
                            Ok(Some(frame)) => {
                                let message = VideoMessage::Frame {
                                    generation,
                                    frame,
                                    decode_time: started.elapsed(),
                                };
                                let _ =
                                    send_video_message(&tx, &thread_control, generation, message);
                            }
                            Ok(None) => {
                                let message = VideoMessage::End { generation };
                                if send_video_message(&tx, &thread_control, generation, message) {
                                    wait_for_video_request(&thread_control, generation);
                                }
                            }
                            Err(error) => {
                                set_error(&thread_errors, format!("video decode: {error}"));
                                return;
                            }
                        }
                    }
                    VideoAction::Step {
                        generation,
                        direction,
                        from,
                    } => {
                        let started = Instant::now();
                        let result = if direction < 0 {
                            decoder.frame_before(from)
                        } else {
                            decoder
                                .seek(from.saturating_add(Duration::from_micros(1)))
                                .and_then(|()| decoder.next_frame())
                        };
                        let decode_time = started.elapsed();
                        match result {
                            Ok(Some(frame)) => {
                                let message = VideoMessage::Frame {
                                    generation,
                                    frame,
                                    decode_time,
                                };
                                let _ =
                                    send_video_message(&tx, &thread_control, generation, message);
                            }
                            Ok(None) => {
                                let message = VideoMessage::StepEdge { generation };
                                let _ =
                                    send_video_message(&tx, &thread_control, generation, message);
                            }
                            Err(error) => {
                                set_error(&thread_errors, format!("video step: {error}"));
                                return;
                            }
                        }
                    }
                    VideoAction::Frame { generation } => {
                        let started = Instant::now();
                        match decoder.next_frame() {
                            Ok(Some(frame)) => {
                                let message = VideoMessage::Frame {
                                    generation,
                                    frame,
                                    decode_time: started.elapsed(),
                                };
                                let _ =
                                    send_video_message(&tx, &thread_control, generation, message);
                            }
                            Ok(None) => {
                                let message = VideoMessage::End { generation };
                                if send_video_message(&tx, &thread_control, generation, message) {
                                    wait_for_video_request(&thread_control, generation);
                                }
                            }
                            Err(error) => {
                                set_error(&thread_errors, format!("video decode: {error}"));
                                return;
                            }
                        }
                    }
                }
            }
        });
        Self {
            rx,
            control,
            error_slot,
            join: Some(join),
        }
    }

    fn shutdown(&mut self) {
        self.control.shutdown();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

enum VideoAction {
    Shutdown,
    Seek {
        generation: u64,
        target: Duration,
    },
    Step {
        generation: u64,
        direction: i8,
        from: Duration,
    },
    Frame {
        generation: u64,
    },
}

fn next_video_action(control: &VideoControl) -> VideoAction {
    let Ok(mut state) = control.state.lock() else {
        return VideoAction::Shutdown;
    };
    loop {
        if state.shutdown {
            return VideoAction::Shutdown;
        }
        if let Some(target) = state.seek.take() {
            return VideoAction::Seek {
                generation: state.generation,
                target,
            };
        }
        if let Some((direction, from)) = state.step.take() {
            return VideoAction::Step {
                generation: state.generation,
                direction,
                from,
            };
        }
        if state.playing {
            return VideoAction::Frame {
                generation: state.generation,
            };
        }
        state = control
            .condvar
            .wait(state)
            .unwrap_or_else(|error| error.into_inner());
    }
}

fn send_video_message(
    tx: &SyncSender<VideoMessage>,
    control: &VideoControl,
    generation: u64,
    mut message: VideoMessage,
) -> bool {
    loop {
        if control.is_aborted(generation) {
            return false;
        }
        match tx.try_send(message) {
            Ok(()) => return true,
            Err(TrySendError::Full(returned)) => {
                message = returned;
                control.wait_timeout(Duration::from_millis(2));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

fn wait_for_video_request(control: &VideoControl, generation: u64) {
    let Ok(mut state) = control.state.lock() else {
        return;
    };
    while !state.shutdown
        && state.generation == generation
        && state.seek.is_none()
        && state.step.is_none()
        && state.playing
    {
        state = control
            .condvar
            .wait(state)
            .unwrap_or_else(|error| error.into_inner());
    }
}

enum AudioAction {
    Seek { generation: u64, target: Duration },
    Next { generation: u64 },
}

impl AudioWorker {
    fn spawn(mut decoder: AudioDecoder, control: Arc<AudioControl>) -> Self {
        let (tx, rx) = mpsc::sync_channel(8);
        let error_slot = Arc::new(Mutex::new(None));
        let thread_control = Arc::clone(&control);
        let thread_errors = Arc::clone(&error_slot);
        let join = thread::spawn(move || {
            loop {
                let action = {
                    let Ok(mut state) = thread_control.state.lock() else {
                        return;
                    };
                    if state.shutdown {
                        return;
                    }
                    match state.seek.take() {
                        Some(target) => AudioAction::Seek {
                            generation: state.generation,
                            target,
                        },
                        None => AudioAction::Next {
                            generation: state.generation,
                        },
                    }
                };
                let generation = match action {
                    AudioAction::Seek { generation, target } => {
                        if let Err(error) = decoder.seek(target) {
                            set_error(&thread_errors, format!("audio seek: {error}"));
                            return;
                        }
                        generation
                    }
                    AudioAction::Next { generation } => generation,
                };
                match decoder.next_chunk() {
                    Ok(Some(chunk)) => {
                        let message = AudioMessage { generation, chunk };
                        let _ = send_audio_message(&tx, &thread_control, generation, message);
                    }
                    Ok(None) => wait_for_audio_request(&thread_control, generation),
                    Err(error) => {
                        set_error(&thread_errors, format!("audio decode: {error}"));
                        return;
                    }
                }
            }
        });
        Self {
            rx,
            control,
            error_slot,
            join: Some(join),
        }
    }

    fn shutdown(&mut self) {
        self.control.shutdown();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn send_audio_message(
    tx: &SyncSender<AudioMessage>,
    control: &AudioControl,
    generation: u64,
    mut message: AudioMessage,
) -> bool {
    loop {
        if control.is_aborted(generation) {
            return false;
        }
        match tx.try_send(message) {
            Ok(()) => return true,
            Err(TrySendError::Full(returned)) => {
                message = returned;
                control.wait_timeout(Duration::from_millis(2));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

fn wait_for_audio_request(control: &AudioControl, generation: u64) {
    let Ok(mut state) = control.state.lock() else {
        return;
    };
    while !state.shutdown && state.generation == generation && state.seek.is_none() {
        state = control
            .condvar
            .wait(state)
            .unwrap_or_else(|error| error.into_inner());
    }
}

fn set_error(slot: &ErrorSlot, message: String) {
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(message);
    }
}

#[derive(Default)]
struct StreamTick {
    changed: bool,
    seek_frame: bool,
    seek_edge: bool,
    loop_requested: bool,
}

struct StreamView {
    duration: Option<Duration>,
    frame_interval: Duration,
    worker: VideoWorker,
    queue: VecDeque<DecodedFrame>,
    generation: u64,
    playing: bool,
    anchor_media: Duration,
    anchor_instant: Instant,
    current_image: Option<Arc<RenderImage>>,
    current_time: Duration,
    pending_seek_since: Option<Instant>,
    clock_started: bool,
    worker_eof: bool,
    ended: bool,
    loop_requested: bool,
    frames_presented: u64,
    dropped_late: u64,
    decode_times: Vec<Duration>,
    image_build_times: Vec<Duration>,
    seek_latencies: Vec<Duration>,
    last_error: Option<String>,
}

impl StreamView {
    fn new(decoder: VideoDecoder, probe: &ProbeResult, playing: bool) -> Self {
        let control = Arc::new(VideoControl::new(playing));
        let worker = VideoWorker::spawn(decoder, control);
        let fps = probe.video.frame_rate.unwrap_or(60.0).max(1.0);
        Self {
            duration: probe.duration,
            frame_interval: Duration::from_secs_f64(1.0 / fps),
            worker,
            queue: VecDeque::new(),
            generation: 0,
            playing,
            anchor_media: Duration::ZERO,
            anchor_instant: Instant::now(),
            current_image: None,
            current_time: Duration::ZERO,
            pending_seek_since: None,
            clock_started: false,
            worker_eof: false,
            ended: false,
            loop_requested: false,
            frames_presented: 0,
            dropped_late: 0,
            decode_times: Vec::new(),
            image_build_times: Vec::new(),
            seek_latencies: Vec::new(),
            last_error: None,
        }
    }

    fn clamp_time(&self, target: Duration) -> Duration {
        match self.duration {
            Some(duration) if duration > Duration::ZERO => {
                target.min(duration.saturating_sub(Duration::from_millis(1)))
            }
            _ => target,
        }
    }

    fn clock_now(&self, now: Instant) -> Duration {
        if self.pending_seek_since.is_some() {
            return self.anchor_media;
        }
        if self.playing {
            self.anchor_media
                .saturating_add(now.saturating_duration_since(self.anchor_instant))
        } else {
            self.anchor_media
        }
    }

    fn toggle(&mut self) {
        let now = Instant::now();
        if self.playing {
            self.anchor_media = self.clock_now(now);
            self.anchor_instant = now;
            self.playing = false;
            self.worker.control.set_playing(false);
        } else {
            self.anchor_instant = now;
            self.playing = true;
            self.clock_started = true;
            self.worker.control.set_playing(true);
        }
    }

    fn begin_seek(&mut self, target: Duration) -> u64 {
        let target = self.clamp_time(target);
        let now = Instant::now();
        self.generation += 1;
        let generation = self.generation;
        self.worker.control.request_seek(generation, target);
        self.queue.clear();
        self.pending_seek_since = Some(now);
        self.worker_eof = false;
        self.ended = false;
        self.loop_requested = false;
        self.anchor_media = target;
        self.anchor_instant = now;
        self.clock_started = true;
        generation
    }

    fn begin_step(&mut self, direction: i8) -> u64 {
        let from = self.current_time;
        let now = Instant::now();
        if self.playing {
            self.playing = false;
            self.worker.control.set_playing(false);
        }
        self.generation += 1;
        let generation = self.generation;
        self.worker
            .control
            .request_step(generation, direction, from);
        self.queue.clear();
        self.pending_seek_since = Some(now);
        self.worker_eof = false;
        self.ended = false;
        self.loop_requested = false;
        self.anchor_media = from;
        self.anchor_instant = now;
        self.clock_started = true;
        generation
    }

    fn drain_messages(&mut self, tick: &mut StreamTick) {
        const MAX_QUEUED_FRAMES: usize = 6;
        loop {
            if self.queue.len() >= MAX_QUEUED_FRAMES {
                break;
            }
            match self.worker.rx.try_recv() {
                Ok(VideoMessage::Frame {
                    generation,
                    frame,
                    decode_time,
                }) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.decode_times.push(decode_time);
                    self.queue.push_back(DecodedFrame { frame });
                }
                Ok(VideoMessage::End { generation }) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.worker_eof = true;
                    if self.queue.is_empty() && self.pending_seek_since.take().is_some() {
                        self.anchor_media = self.current_time;
                        self.anchor_instant = Instant::now();
                        tick.seek_edge = true;
                    }
                    if self.playing && self.duration.is_none() && self.queue.is_empty() {
                        self.loop_requested = true;
                        tick.loop_requested = true;
                    }
                }
                Ok(VideoMessage::StepEdge { generation }) => {
                    if generation != self.generation {
                        continue;
                    }
                    if self.pending_seek_since.take().is_some() {
                        self.anchor_media = self.current_time;
                        self.anchor_instant = Instant::now();
                        tick.seek_edge = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
    }

    fn present_due(&mut self, now: Instant, target: Duration) -> (bool, bool) {
        let chosen = if self.pending_seek_since.is_some() {
            self.queue.pop_front()
        } else {
            let mut chosen = None;
            while let Some(front) = self.queue.front() {
                if front.frame.timestamp <= target + Duration::from_millis(1) {
                    let message = self.queue.pop_front().expect("front exists");
                    if chosen.replace(message).is_some() {
                        self.dropped_late += 1;
                    }
                } else {
                    break;
                }
            }
            chosen
        };
        let Some(mut message) = chosen else {
            return (false, false);
        };
        let was_seek = self.pending_seek_since.is_some();
        if !was_seek
            && target > message.frame.timestamp
            && target - message.frame.timestamp > Duration::from_millis(20)
        {
            self.dropped_late += 1;
        }
        let image_build_started = Instant::now();
        let data = std::mem::take(&mut message.frame.data);
        let Some(buffer) = RgbaImage::from_raw(message.frame.width, message.frame.height, data)
        else {
            self.last_error = Some("decoded frame buffer size mismatch".to_owned());
            return (false, false);
        };
        let render_image = RenderImage::new([ImageFrame::new(buffer)]);
        self.image_build_times.push(image_build_started.elapsed());
        let timestamp = message.frame.timestamp;
        self.current_image = Some(Arc::new(render_image));
        self.current_time = timestamp;
        self.frames_presented += 1;
        let seek_frame = if let Some(since) = self.pending_seek_since.take() {
            self.seek_latencies.push(since.elapsed());
            self.anchor_media = timestamp;
            self.anchor_instant = now;
            self.clock_started = true;
            self.ended = false;
            true
        } else {
            false
        };
        (true, seek_frame)
    }

    fn tick(&mut self, now: Instant) -> StreamTick {
        let mut tick = StreamTick::default();
        self.drain_messages(&mut tick);
        if self.playing && !self.clock_started && self.pending_seek_since.is_none() {
            self.anchor_instant = now;
            self.clock_started = true;
        }
        let target = self.clock_now(now);
        let (presented, seek_frame) = self.present_due(now, target);
        tick.changed = presented;
        tick.seek_frame = seek_frame;
        let at_end = self
            .duration
            .map(|duration| target >= duration)
            .unwrap_or(self.worker_eof && self.queue.is_empty());
        self.ended = at_end;
        if self.playing && at_end && !self.loop_requested {
            self.loop_requested = true;
            tick.loop_requested = true;
        }
        let error = self
            .worker
            .error_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(error) = error {
            self.last_error = Some(error);
            self.playing = false;
            self.worker.control.set_playing(false);
            tick.changed = true;
        }
        tick
    }

    fn shutdown(&mut self) {
        self.worker.shutdown();
    }
}

#[derive(Default)]
struct SpikeErrors {
    primary: Option<String>,
    reference: Option<String>,
    audio: Option<String>,
}

impl SpikeErrors {
    fn has_error(&self) -> bool {
        self.primary.is_some() || self.reference.is_some() || self.audio.is_some()
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(error) = self.primary.as_ref() {
            lines.push(format!("Primary error: {error}"));
        }
        if let Some(error) = self.reference.as_ref() {
            lines.push(format!("Reference error: {error}"));
        }
        if let Some(error) = self.audio.as_ref() {
            lines.push(format!("Audio error: {error}"));
        }
        lines
    }
}

struct MediaSpike {
    primary: StreamView,
    reference: StreamView,
    audio_output: Option<AudioOutput>,
    audio_worker: Option<AudioWorker>,
    pending_audio: Option<AudioMessage>,
    sync_audio_on_frame: bool,
    audio_expected: bool,
    errors: SpikeErrors,
    focus_handle: FocusHandle,
    started_at: Instant,
    limit: Option<Duration>,
    last_summary: Instant,
    finished: bool,
    _poll_task: Task<()>,
}

impl MediaSpike {
    fn new(setup: SpikeSetup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let started_at = Instant::now();
        let audio_expected = setup.primary_probe.audio.is_some();
        let primary = StreamView::new(setup.primary_decoder, &setup.primary_probe, true);
        let reference = StreamView::new(setup.reference_decoder, &setup.reference_probe, true);
        let audio_worker = match (setup.audio_decoder, setup.audio_output.as_ref()) {
            (Some(decoder), Some(_)) => {
                Some(AudioWorker::spawn(decoder, Arc::new(AudioControl::new())))
            }
            _ => None,
        };
        if let Some(output) = setup.audio_output.as_ref() {
            output.reset(Duration::ZERO);
            output.set_playing(false);
        }
        let audio_output = setup.audio_output;
        let audio_error = setup.audio_error;
        let limit = setup.limit;
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let executor = cx.background_executor().clone();
        let poll_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(4)).await;
                let result = this.update_in(cx, |spike, _window, cx| {
                    let (changed, done) = spike.tick();
                    if changed || done {
                        cx.notify();
                    }
                    if done {
                        cx.quit();
                    }
                    spike.finished || done
                });
                match result {
                    Ok(true) | Err(_) => return,
                    Ok(false) => {}
                }
            }
        });
        Self {
            primary,
            reference,
            audio_output,
            audio_worker,
            pending_audio: None,
            sync_audio_on_frame: false,
            audio_expected,
            errors: SpikeErrors {
                audio: audio_error,
                ..Default::default()
            },
            focus_handle,
            started_at,
            limit,
            last_summary: started_at,
            finished: false,
            _poll_task: poll_task,
        }
    }

    fn primary_seek_to(&mut self, target: Duration) {
        let _ = self.primary.begin_seek(target);
        self.prepare_audio_seek(target);
        self.sync_audio_on_frame = true;
    }

    fn restart_primary(&mut self) {
        let target = Duration::ZERO;
        let _ = self.primary.begin_seek(target);
        self.prepare_audio_seek(target);
        self.sync_audio_on_frame = true;
    }

    fn prepare_audio_seek(&mut self, target: Duration) {
        if let Some(output) = self.audio_output.as_ref() {
            output.reset(target);
            output.set_playing(false);
        }
        self.pending_audio = None;
    }

    fn sync_audio_seek(&mut self, target: Duration) {
        let generation = self.primary.generation;
        if let Some(worker) = self.audio_worker.as_ref() {
            worker.control.request_seek(generation, target);
        }
        if let Some(output) = self.audio_output.as_ref() {
            output.reset(target);
            output.set_playing(false);
        }
        self.pending_audio = None;
    }

    fn tick(&mut self) -> (bool, bool) {
        let now = Instant::now();
        let mut changed = false;

        let primary_tick = self.primary.tick(now);
        changed |= primary_tick.changed;
        if (primary_tick.seek_frame || primary_tick.seek_edge) && self.sync_audio_on_frame {
            let timestamp = self.primary.current_time;
            self.sync_audio_seek(timestamp);
            self.sync_audio_on_frame = false;
        }
        if primary_tick.loop_requested {
            self.restart_primary();
            changed = true;
        }

        let reference_tick = self.reference.tick(now);
        changed |= reference_tick.changed;
        if reference_tick.loop_requested {
            let _ = self.reference.begin_seek(Duration::ZERO);
            changed = true;
        }

        if let Some(error) = self.primary.last_error.take() {
            println!("primary error: {error}");
            self.errors.primary = Some(error);
            changed = true;
        }
        if let Some(error) = self.reference.last_error.take() {
            println!("reference error: {error}");
            self.errors.reference = Some(error);
            changed = true;
        }
        if let Some(worker) = self.audio_worker.as_ref()
            && let Some(error) = worker
                .error_slot
                .lock()
                .ok()
                .and_then(|mut slot| slot.take())
        {
            println!("audio worker error: {error}");
            self.errors.audio = Some(error);
            changed = true;
        }

        self.pump_audio();
        if let Some(output) = self.audio_output.as_ref() {
            let clock = self.primary.clock_now(now);
            output.update_video_clock(clock);
            let active = self.primary.playing && self.primary.pending_seek_since.is_none();
            output.set_playing(active);
            if let Some(error) = output.take_error() {
                println!("audio output error: {error}");
                self.errors.audio = Some(error);
                changed = true;
            }
        }

        let elapsed = now.saturating_duration_since(self.started_at);
        if now.saturating_duration_since(self.last_summary) >= Duration::from_secs(1) {
            self.print_summary(elapsed, "t");
            self.last_summary = now;
            changed = true;
        }

        let done = self.limit.is_some_and(|limit| elapsed >= limit);
        if done {
            self.finish();
        }
        (changed, done)
    }

    fn pump_audio(&mut self) {
        let Some(output) = self.audio_output.as_ref() else {
            return;
        };
        let want = self.primary.playing && self.primary.pending_seek_since.is_none();
        let min_depth = Duration::from_millis(120);
        loop {
            if !want && output.stats().buffer_depth >= min_depth {
                break;
            }
            if let Some(message) = self.pending_audio.take() {
                if message.generation == self.primary.generation {
                    output.push(&message.chunk);
                }
                continue;
            }
            let Some(worker) = self.audio_worker.as_ref() else {
                break;
            };
            match worker.rx.try_recv() {
                Ok(message) => {
                    if message.generation != self.primary.generation {
                        continue;
                    }
                    if want || output.stats().buffer_depth < min_depth {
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

    fn print_summary(&self, elapsed: Duration, label: &str) {
        let audio = self
            .audio_output
            .as_ref()
            .map(AudioOutput::stats)
            .unwrap_or_default();
        let decode_samples = self
            .primary
            .decode_times
            .iter()
            .chain(self.reference.decode_times.iter());
        let image_build_samples = self
            .primary
            .image_build_times
            .iter()
            .chain(self.reference.image_build_times.iter());
        let dropped_late = self.primary.dropped_late + self.reference.dropped_late;
        let seek_last_ms = self
            .primary
            .seek_latencies
            .last()
            .map(|latency| latency.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let seek_p95_ms = percentile_ms(self.primary.seek_latencies.iter(), 95);
        let line = format!(
            "{label}={:.1}s primary_frames={} reference_frames={} dropped_late={} decode_p50_ms={:.2} decode_p95_ms={:.2} image_build_p50_ms={:.2} image_build_p95_ms={:.2} seek_last_ms={:.2} seek_p95_ms={:.2} audio_underruns={} audio_dropped={} audio_buffer_ms={:.1} audio_drift_ms={:.1} primary_time_ms={} reference_time_ms={} audio_state={}",
            elapsed.as_secs_f64(),
            self.primary.frames_presented,
            self.reference.frames_presented,
            dropped_late,
            percentile_ms(decode_samples.clone(), 50),
            percentile_ms(decode_samples, 95),
            percentile_ms(image_build_samples.clone(), 50),
            percentile_ms(image_build_samples, 95),
            seek_last_ms,
            seek_p95_ms,
            audio.underruns,
            audio.dropped_frames,
            audio.buffer_depth.as_secs_f64() * 1000.0,
            audio.estimated_drift_ms,
            self.primary.current_time.as_millis(),
            self.reference.current_time.as_millis(),
            if self.errors.audio.is_some() {
                "error"
            } else if self.audio_output.is_some() {
                "ok"
            } else if !self.audio_expected {
                "none"
            } else {
                "unavailable"
            },
        );
        println!("{line}");
        let _ = std::io::stdout().flush();
    }

    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let elapsed = Instant::now().saturating_duration_since(self.started_at);
        self.print_summary(elapsed, "final");
        if let Some(output) = self.audio_output.as_ref() {
            output.set_playing(false);
        }
        if let Some(worker) = self.audio_worker.as_mut() {
            worker.shutdown();
        }
        self.primary.shutdown();
        self.reference.shutdown();
    }

    fn toggle_primary(&mut self, _: &TogglePrimary, _window: &mut Window, cx: &mut Context<Self>) {
        self.primary.toggle();
        if self.primary.playing && self.primary.ended {
            self.restart_primary();
        }
        cx.notify();
    }

    fn seek_backward(&mut self, _: &SeekBackward, _window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .primary
            .clock_now(Instant::now())
            .saturating_sub(Duration::from_secs(1));
        self.primary_seek_to(target);
        cx.notify();
    }

    fn seek_forward(&mut self, _: &SeekForward, _window: &mut Window, cx: &mut Context<Self>) {
        let target = self.primary.clock_now(Instant::now()) + Duration::from_secs(1);
        self.primary_seek_to(target);
        cx.notify();
    }

    fn step_backward(&mut self, _: &StepBackward, _window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .primary
            .current_time
            .saturating_sub(self.primary.frame_interval);
        let _ = self.primary.begin_step(-1);
        self.prepare_audio_seek(target);
        self.sync_audio_on_frame = true;
        cx.notify();
    }

    fn step_forward(&mut self, _: &StepForward, _window: &mut Window, cx: &mut Context<Self>) {
        let target = self.primary.current_time + self.primary.frame_interval;
        let _ = self.primary.begin_step(1);
        self.prepare_audio_seek(target);
        self.sync_audio_on_frame = true;
        cx.notify();
    }

    fn toggle_reference(
        &mut self,
        _: &ToggleReference,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reference.toggle();
        if self.reference.playing && self.reference.ended {
            let _ = self.reference.begin_seek(Duration::ZERO);
        }
        cx.notify();
    }

    fn quit_spike(&mut self, _: &QuitSpike, _window: &mut Window, cx: &mut Context<Self>) {
        self.finish();
        cx.quit();
    }

    fn render_video_panel(&self, id: &'static str, title: &str, view: &StreamView) -> gpui::Div {
        let content: AnyElement = match view.current_image.as_ref() {
            Some(image) => img(ImageSource::Render(Arc::clone(image)))
                .id(id)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(COLOR_MUTED))
                .child("Waiting for frame")
                .into_any_element(),
        };
        let state = if view.playing { "playing" } else { "paused" };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(COLOR_BORDER))
            .bg(rgb(COLOR_PANEL))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(title.to_owned())
                    .child(format!(
                        "{state} t={:.2}s frames={}",
                        view.current_time.as_secs_f64(),
                        view.frames_presented
                    )),
            )
            .child(div().flex_1().w_full().overflow_hidden().child(content))
    }
}

impl Drop for MediaSpike {
    fn drop(&mut self) {
        if !self.finished {
            self.finish();
        }
    }
}

impl Render for MediaSpike {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let audio_status = if let Some(error) = self.errors.audio.as_ref() {
            format!("Audio error: {error}")
        } else if let Some(output) = self.audio_output.as_ref() {
            let stats = output.stats();
            format!(
                "Audio output: {} Hz, {} channels, underruns={}, buffer={:.0} ms, drift={:.1} ms",
                output.sample_rate(),
                output.channels(),
                stats.underruns,
                stats.buffer_depth.as_secs_f64() * 1000.0,
                stats.estimated_drift_ms
            )
        } else if !self.audio_expected {
            "Audio: primary clip has no audio stream".to_owned()
        } else {
            "Audio output: unavailable".to_owned()
        };
        let error_lines: Vec<String> = self
            .errors
            .lines()
            .into_iter()
            .filter(|line| !line.starts_with("Audio error:"))
            .collect();
        let decode_p95 = percentile_ms(
            self.primary
                .decode_times
                .iter()
                .chain(self.reference.decode_times.iter()),
            95,
        );
        let image_build_p95 = percentile_ms(
            self.primary
                .image_build_times
                .iter()
                .chain(self.reference.image_build_times.iter()),
            95,
        );
        let dropped_late = self.primary.dropped_late + self.reference.dropped_late;
        let color = if self.errors.audio.is_some() {
            rgb(COLOR_ERROR)
        } else {
            rgb(COLOR_MUTED)
        };
        let header_border = if self.errors.has_error() {
            rgb(COLOR_ERROR)
        } else {
            rgb(COLOR_BORDER)
        };
        div()
            .id("media-spike-root")
            .key_context("MediaSpike")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_primary))
            .on_action(cx.listener(Self::seek_backward))
            .on_action(cx.listener(Self::seek_forward))
            .on_action(cx.listener(Self::step_backward))
            .on_action(cx.listener(Self::step_forward))
            .on_action(cx.listener(Self::toggle_reference))
            .on_action(cx.listener(Self::quit_spike))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(COLOR_BACKGROUND))
            .text_color(rgb(COLOR_TEXT))
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .border_b_1()
                    .border_color(header_border)
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child("Media spike: primary and reference")
                            .child(format!(
                                "dropped/late={dropped_late} decode_p95={decode_p95:.2} ms image_build_p95={image_build_p95:.2} ms"
                            )),
                    )
                    .child(div().text_color(color).child(audio_status))
                    .children(
                        error_lines
                            .into_iter()
                            .map(|line| div().text_color(rgb(COLOR_ERROR)).child(line)),
                    )
                    .child(
                        div()
                            .text_color(rgb(COLOR_MUTED))
                            .child("Space play/pause primary, Left/Right seek 1 s, Comma/Period step frame, R toggle reference, Escape close"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .w_full()
                    .gap_2()
                    .p_3()
                    .child(self.render_video_panel("primary-video", "Primary", &self.primary))
                    .child(self.render_video_panel("reference-video", "Reference", &self.reference)),
            )
    }
}

fn bind_keys(cx: &mut App) {
    let bindings = [
        binding(cx, "space", TogglePrimary),
        binding(cx, "left", SeekBackward),
        binding(cx, "right", SeekForward),
        binding(cx, ",", StepBackward),
        binding(cx, ".", StepForward),
        binding(cx, "r", ToggleReference),
        binding(cx, "escape", QuitSpike),
    ];
    cx.bind_keys(bindings);
}

fn binding(cx: &App, keystroke: &str, action: impl Action + 'static) -> KeyBinding {
    let predicate = Some(Rc::new(
        KeyBindingContextPredicate::parse("MediaSpike").expect("valid key context"),
    ));
    KeyBinding::load(keystroke, Box::new(action), predicate, false, None, cx)
        .expect("valid key binding")
}

fn percentile_ms<'a>(samples: impl Iterator<Item = &'a Duration>, percentile: usize) -> f64 {
    let mut values: Vec<f64> = samples
        .map(|sample| sample.as_secs_f64() * 1000.0)
        .collect();
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|left, right| left.total_cmp(right));
    let index = ((values.len() - 1) * percentile) / 100;
    values[index]
}

struct SpikeSetup {
    primary_decoder: VideoDecoder,
    reference_decoder: VideoDecoder,
    primary_probe: ProbeResult,
    reference_probe: ProbeResult,
    audio_output: Option<AudioOutput>,
    audio_decoder: Option<AudioDecoder>,
    audio_error: Option<String>,
    limit: Option<Duration>,
}

fn prepare(args: &Args) -> Result<(), String> {
    let primary_probe = probe(&args.primary).map_err(|error| error.to_string())?;
    let reference_probe = probe(&args.reference).map_err(|error| error.to_string())?;
    let primary_decoder = VideoDecoder::open(&args.primary).map_err(|error| error.to_string())?;
    let reference_decoder =
        VideoDecoder::open(&args.reference).map_err(|error| error.to_string())?;
    let mut audio_output = None;
    let mut audio_decoder = None;
    let mut audio_error = None;
    if primary_probe.audio.is_some() {
        match AudioOutput::open() {
            Ok(output) => match AudioDecoder::open(&args.primary, output.sample_rate()) {
                Ok(Some(decoder)) => {
                    audio_decoder = Some(decoder);
                    audio_output = Some(output);
                }
                Ok(None) => {}
                Err(error) => {
                    let message = error.to_string();
                    println!("audio decoder unavailable: {message}");
                    audio_error = Some(message);
                }
            },
            Err(error) => {
                let message = error.to_string();
                println!("audio output unavailable: {message}");
                audio_error = Some(message);
            }
        }
    } else {
        println!("primary has no audio stream");
    }
    println!(
        "primary: {}x{} {} fps={:?} codec={} audio={}",
        primary_probe.video.width,
        primary_probe.video.height,
        primary_probe.video.pixel_format,
        primary_probe.video.frame_rate,
        primary_probe.video.codec,
        primary_probe
            .audio
            .as_ref()
            .map(|audio| format!(
                "{} {}Hz {}ch",
                audio.codec, audio.sample_rate, audio.channels
            ))
            .unwrap_or_else(|| "none".to_owned())
    );
    println!(
        "reference: {}x{} {} fps={:?} codec={}",
        reference_probe.video.width,
        reference_probe.video.height,
        reference_probe.video.pixel_format,
        reference_probe.video.frame_rate,
        reference_probe.video.codec,
    );

    let setup = SpikeSetup {
        primary_decoder,
        reference_decoder,
        primary_probe,
        reference_probe,
        audio_output,
        audio_decoder,
        audio_error,
        limit: args.seconds,
    };
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            bind_keys(cx);
            let bounds = Bounds::centered(None, size(px(1440.), px(860.)), cx);
            let setup = setup;
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("LapCraft media spike".into()),
                        ..Default::default()
                    }),
                    app_id: Some("io.github.jlai403.lapcraft.media-spike".to_owned()),
                    ..Default::default()
                },
                move |window, cx| {
                    let setup = setup;
                    cx.new(|cx| MediaSpike::new(setup, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}

fn main() {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("media_spike: {error}");
            eprintln!("{}", Args::usage());
            std::process::exit(2);
        }
    };
    if let Err(error) = prepare(&args) {
        eprintln!("media_spike failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spike_errors_render_primary_reference_and_audio_failures() {
        let errors = SpikeErrors {
            primary: Some("video seek: bad".to_owned()),
            reference: Some("video decode: bad".to_owned()),
            audio: Some("no device".to_owned()),
        };
        assert!(errors.has_error());
        assert_eq!(
            errors.lines(),
            vec![
                "Primary error: video seek: bad",
                "Reference error: video decode: bad",
                "Audio error: no device",
            ]
        );
    }

    #[test]
    fn spike_errors_are_clear_without_failures() {
        let errors = SpikeErrors::default();
        assert!(!errors.has_error());
        assert!(errors.lines().is_empty());
    }
}
