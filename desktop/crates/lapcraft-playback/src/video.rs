use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lapcraft_media::{VideoDecoder, VideoFrame};

pub(crate) type ErrorSlot = Arc<Mutex<Option<String>>>;

pub(crate) struct VideoControlState {
    generation: u64,
    seek: Option<Duration>,
    step: Option<(i8, Duration)>,
    playing: bool,
    shutdown: bool,
}

pub(crate) struct VideoControl {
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

    pub(crate) fn request_seek(&self, generation: u64, target: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.seek = Some(target);
            state.step = None;
            self.condvar.notify_all();
        }
    }

    pub(crate) fn request_step(&self, generation: u64, direction: i8, from: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.step = Some((direction, from));
            state.seek = None;
            state.playing = false;
            self.condvar.notify_all();
        }
    }

    pub(crate) fn set_playing(&self, playing: bool) {
        if let Ok(mut state) = self.state.lock()
            && state.playing != playing
        {
            state.playing = playing;
            self.condvar.notify_all();
        }
    }

    pub(crate) fn shutdown(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.shutdown = true;
            self.condvar.notify_all();
        }
    }

    pub(crate) fn is_aborted(&self, generation: u64) -> bool {
        self.state
            .lock()
            .map(|state| state.shutdown || state.generation != generation)
            .unwrap_or(true)
    }

    pub(crate) fn wait_timeout(&self, duration: Duration) {
        if let Ok(state) = self.state.lock() {
            let _ = self.condvar.wait_timeout(state, duration);
        }
    }
}

pub(crate) enum VideoMessage {
    Frame { generation: u64, frame: VideoFrame },
    End { generation: u64 },
    StepEdge { generation: u64 },
}

pub(crate) struct VideoWorker {
    pub(crate) rx: Receiver<VideoMessage>,
    pub(crate) control: Arc<VideoControl>,
    pub(crate) errors: ErrorSlot,
    join: Option<JoinHandle<()>>,
}

impl VideoWorker {
    pub(crate) fn spawn(mut decoder: VideoDecoder, playing: bool) -> Self {
        let control = Arc::new(VideoControl::new(playing));
        let (tx, rx) = mpsc::sync_channel(8);
        let errors: ErrorSlot = Arc::new(Mutex::new(None));
        let thread_control = Arc::clone(&control);
        let thread_errors = Arc::clone(&errors);
        let join = thread::spawn(move || {
            loop {
                match next_action(&thread_control) {
                    Action::Shutdown => return,
                    Action::Seek { generation, target } => {
                        if let Err(error) = decoder.seek(target) {
                            set_error(&thread_errors, format!("video seek: {error}"));
                            return;
                        }
                        match decoder.next_frame() {
                            Ok(Some(frame)) => {
                                let message = VideoMessage::Frame { generation, frame };
                                let _ = send_message(&tx, &thread_control, generation, message);
                            }
                            Ok(None) => {
                                let message = VideoMessage::End { generation };
                                if send_message(&tx, &thread_control, generation, message) {
                                    wait_for_request(&thread_control, generation);
                                }
                            }
                            Err(error) => {
                                set_error(&thread_errors, format!("video decode: {error}"));
                                return;
                            }
                        }
                    }
                    Action::Step {
                        generation,
                        direction,
                        from,
                    } => {
                        let result = if direction < 0 {
                            decoder.frame_before(from)
                        } else {
                            decoder.frame_after(from)
                        };
                        match result {
                            Ok(Some(frame)) => {
                                let message = VideoMessage::Frame { generation, frame };
                                let _ = send_message(&tx, &thread_control, generation, message);
                            }
                            Ok(None) => {
                                let message = VideoMessage::StepEdge { generation };
                                let _ = send_message(&tx, &thread_control, generation, message);
                            }
                            Err(error) => {
                                set_error(&thread_errors, format!("video step: {error}"));
                                return;
                            }
                        }
                    }
                    Action::Frame { generation } => match decoder.next_frame() {
                        Ok(Some(frame)) => {
                            let message = VideoMessage::Frame { generation, frame };
                            let _ = send_message(&tx, &thread_control, generation, message);
                        }
                        Ok(None) => {
                            let message = VideoMessage::End { generation };
                            if send_message(&tx, &thread_control, generation, message) {
                                wait_for_request(&thread_control, generation);
                            }
                        }
                        Err(error) => {
                            set_error(&thread_errors, format!("video decode: {error}"));
                            return;
                        }
                    },
                }
            }
        });
        Self {
            rx,
            control,
            errors,
            join: Some(join),
        }
    }

    pub(crate) fn take_error(&self) -> Option<String> {
        self.errors.lock().ok().and_then(|mut slot| slot.take())
    }

    pub(crate) fn shutdown(&mut self) {
        self.control.shutdown();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for VideoWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

enum Action {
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

fn next_action(control: &VideoControl) -> Action {
    let Ok(mut state) = control.state.lock() else {
        return Action::Shutdown;
    };
    loop {
        if state.shutdown {
            return Action::Shutdown;
        }
        if let Some(target) = state.seek.take() {
            return Action::Seek {
                generation: state.generation,
                target,
            };
        }
        if let Some((direction, from)) = state.step.take() {
            return Action::Step {
                generation: state.generation,
                direction,
                from,
            };
        }
        if state.playing {
            return Action::Frame {
                generation: state.generation,
            };
        }
        state = control
            .condvar
            .wait(state)
            .unwrap_or_else(|error| error.into_inner());
    }
}

fn send_message(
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

fn wait_for_request(control: &VideoControl, generation: u64) {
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

pub(crate) fn set_error(slot: &ErrorSlot, message: String) {
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(message);
    }
}
