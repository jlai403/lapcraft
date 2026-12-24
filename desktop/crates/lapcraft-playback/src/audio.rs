use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lapcraft_media::{AudioChunk, AudioDecoder};

use crate::video::{ErrorSlot, set_error};

pub(crate) struct AudioControlState {
    generation: u64,
    seek: Option<Duration>,
    speed: f32,
    shutdown: bool,
}

pub(crate) struct AudioControl {
    state: Mutex<AudioControlState>,
    condvar: Condvar,
}

impl AudioControl {
    fn new(speed: f32) -> Self {
        Self {
            state: Mutex::new(AudioControlState {
                generation: 0,
                seek: None,
                speed: normalized_speed(speed),
                shutdown: false,
            }),
            condvar: Condvar::new(),
        }
    }

    pub(crate) fn request_seek(&self, generation: u64, target: Duration) {
        if let Ok(mut state) = self.state.lock() {
            state.generation = generation;
            state.seek = Some(target);
            self.condvar.notify_all();
        }
    }

    pub(crate) fn set_speed(&self, speed: f32) {
        if let Ok(mut state) = self.state.lock() {
            state.speed = normalized_speed(speed);
            self.condvar.notify_all();
        }
    }

    pub(crate) fn shutdown(&self) {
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

pub(crate) struct AudioMessage {
    pub(crate) generation: u64,
    pub(crate) chunk: AudioChunk,
}

pub(crate) struct AudioWorker {
    pub(crate) rx: Receiver<AudioMessage>,
    pub(crate) control: Arc<AudioControl>,
    pub(crate) errors: ErrorSlot,
    join: Option<JoinHandle<()>>,
}

impl AudioWorker {
    pub(crate) fn spawn(mut decoder: AudioDecoder, speed: f32) -> Self {
        let control = Arc::new(AudioControl::new(speed));
        let (tx, rx) = mpsc::sync_channel(8);
        let errors: ErrorSlot = Arc::new(Mutex::new(None));
        let thread_control = Arc::clone(&control);
        let thread_errors = Arc::clone(&errors);
        let join = thread::spawn(move || {
            loop {
                let (generation, speed) = {
                    let Ok(mut state) = thread_control.state.lock() else {
                        return;
                    };
                    if state.shutdown {
                        return;
                    }
                    if let Some(target) = state.seek.take() {
                        let generation = state.generation;
                        let speed = state.speed;
                        drop(state);
                        if let Err(error) = decoder.seek(target) {
                            set_error(&thread_errors, format!("audio seek: {error}"));
                            return;
                        }
                        (generation, speed)
                    } else {
                        let generation = state.generation;
                        let speed = state.speed;
                        drop(state);
                        (generation, speed)
                    }
                };
                match decoder.next_chunk() {
                    Ok(Some(chunk)) => {
                        let Some(chunk) = speed_adjust(chunk, speed) else {
                            continue;
                        };
                        let message = AudioMessage { generation, chunk };
                        if !send_message(&tx, &thread_control, generation, message) {
                            continue;
                        }
                    }
                    Ok(None) => wait_for_request(&thread_control, generation),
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

impl Drop for AudioWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn normalized_speed(speed: f32) -> f32 {
    if speed.is_finite() && speed > 0.0 {
        speed.clamp(0.25, 4.0)
    } else {
        1.0
    }
}

fn speed_adjust(chunk: AudioChunk, speed: f32) -> Option<AudioChunk> {
    if (speed - 1.0).abs() < 1e-3 {
        return Some(chunk);
    }
    let input_frames = chunk.samples.len() / 2;
    if input_frames == 0 {
        return None;
    }
    let output_frames = ((input_frames as f64) / f64::from(speed)).round().max(1.0) as usize;
    let mut samples = Vec::with_capacity(output_frames * 2);
    for frame in 0..output_frames {
        let source = frame as f64 * f64::from(speed);
        let low = source.floor() as usize;
        let high = (low + 1).min(input_frames - 1);
        let fraction = (source - low as f64) as f32;
        for channel in 0..2 {
            let left = chunk.samples[low * 2 + channel];
            let right = chunk.samples[high * 2 + channel];
            samples.push(left + (right - left) * fraction);
        }
    }
    Some(AudioChunk {
        timestamp: chunk.timestamp,
        sample_rate: chunk.sample_rate,
        channels: 2,
        samples,
    })
}

fn send_message(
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

fn wait_for_request(control: &AudioControl, generation: u64) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(frames: usize, timestamp_ms: u64) -> AudioChunk {
        AudioChunk {
            timestamp: Duration::from_millis(timestamp_ms),
            sample_rate: 48_000,
            channels: 2,
            samples: (0..frames * 2).map(|index| index as f32 / 100.0).collect(),
        }
    }

    #[test]
    fn speed_adjust_scales_frame_count_and_keeps_media_timestamp() {
        let source = chunk(100, 250);
        let faster = speed_adjust(source.clone(), 2.0).unwrap();
        assert_eq!(faster.samples.len() / 2, 50);
        assert_eq!(faster.timestamp, Duration::from_millis(250));
        assert_eq!(faster.sample_rate, 48_000);
        assert_eq!(faster.channels, 2);
        let slower = speed_adjust(source.clone(), 0.5).unwrap();
        assert_eq!(slower.samples.len() / 2, 200);
        assert_eq!(slower.timestamp, Duration::from_millis(250));
        assert_eq!(speed_adjust(source, 1.0).unwrap().samples.len() / 2, 100);
    }
}
