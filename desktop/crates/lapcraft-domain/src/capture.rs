use crate::lap::LapBoundary;
use crate::model::Sample;

pub struct LapSampleBuffer {
    samples: Vec<Sample>,
}

impl Default for LapSampleBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LapSampleBuffer {
    pub fn new() -> Self {
        Self {
            samples: Vec::new(),
        }
    }

    pub fn add(&mut self, sample: Sample) {
        self.samples.push(sample);
        let Some(latest) = self.samples.last() else {
            return;
        };
        let cutoff = latest.time_nanos - MAX_AGE_NANOS;
        self.samples.retain(|sample| sample.time_nanos >= cutoff);
    }

    pub fn samples_for(&self, boundary: &LapBoundary, pre_roll_nanos: i64) -> Vec<Sample> {
        let start = boundary.start_nanos - pre_roll_nanos;
        self.samples
            .iter()
            .filter(|sample| sample.time_nanos >= start && sample.time_nanos <= boundary.end_nanos)
            .cloned()
            .collect()
    }

    pub fn covers(&self, boundary: &LapBoundary) -> bool {
        self.samples
            .first()
            .is_some_and(|sample| sample.time_nanos < boundary.start_nanos)
    }

    pub fn trim_before(&mut self, nanos: i64) {
        self.samples.retain(|sample| sample.time_nanos >= nanos);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

const MAX_AGE_NANOS: i64 = 15 * 60 * 1_000_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureState {
    Idle,
    Capturing,
    Saved { lap_id: String, lap_time_ms: i32 },
    Rejected(String),
}

pub trait LapSink {
    fn save(&mut self, boundary: &LapBoundary, samples: &[Sample]) -> String;
}

impl<F> LapSink for F
where
    F: FnMut(&LapBoundary, &[Sample]) -> String,
{
    fn save(&mut self, boundary: &LapBoundary, samples: &[Sample]) -> String {
        self(boundary, samples)
    }
}

pub struct LapCaptureCoordinator<S: LapSink> {
    buffer: LapSampleBuffer,
    sink: S,
    state: CaptureState,
    expected_start_nanos: Option<i64>,
}

impl<S: LapSink> LapCaptureCoordinator<S> {
    pub fn new(sink: S) -> Self {
        Self {
            buffer: LapSampleBuffer::new(),
            sink,
            state: CaptureState::Idle,
            expected_start_nanos: None,
        }
    }

    pub fn state(&self) -> &CaptureState {
        &self.state
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    pub fn request_capture(&mut self, expected_lap_start_nanos: i64) {
        self.expected_start_nanos = Some(expected_lap_start_nanos);
        self.state = CaptureState::Capturing;
    }

    pub fn cancel_capture(&mut self) {
        self.expected_start_nanos = None;
        self.state = CaptureState::Idle;
    }

    pub fn on_sample(&mut self, sample: Sample) {
        self.buffer.add(sample);
    }

    pub fn on_boundary(&mut self, boundary: &LapBoundary) {
        let expected = self.expected_start_nanos;
        if self.state != CaptureState::Capturing {
            self.buffer.trim_before(boundary.end_nanos - KEEP_NANOS);
            return;
        }
        if Some(boundary.start_nanos) != expected || !self.buffer.covers(boundary) {
            self.expected_start_nanos = None;
            self.state = CaptureState::Rejected("Lap started before the app connected".to_owned());
            self.buffer.trim_before(boundary.end_nanos - KEEP_NANOS);
            return;
        }
        let samples = self.buffer.samples_for(boundary, DEFAULT_PRE_ROLL_NANOS);
        let saved = self.sink.save(boundary, &samples);
        self.expected_start_nanos = None;
        self.state = CaptureState::Saved {
            lap_id: saved,
            lap_time_ms: boundary.lap_time_ms,
        };
        self.buffer.trim_before(boundary.end_nanos - KEEP_NANOS);
    }

    pub fn on_disconnect(&mut self) {
        self.expected_start_nanos = None;
        self.buffer.clear();
        if self.state == CaptureState::Capturing {
            self.state = CaptureState::Idle;
        }
    }
}

const KEEP_NANOS: i64 = 3_000_000_000;
const DEFAULT_PRE_ROLL_NANOS: i64 = 2_000_000_000;
