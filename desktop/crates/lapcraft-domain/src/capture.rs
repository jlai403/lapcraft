use crate::lap::LapBoundary;
use crate::model::Sample;

pub struct LapSampleBuffer {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    session: lapcraft_blood::Session,
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    samples: Vec<Sample>,
}

impl Default for LapSampleBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LapSampleBuffer {
    pub fn new() -> Self {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            Self {
                session: lapcraft_blood::Session::new(),
            }
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            Self {
                samples: Vec::new(),
            }
        }
    }

    pub fn add(&mut self, sample: Sample) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session
                .buffer_add(&crate::model::sample_to_out(&sample));
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.samples.push(sample);
            let Some(latest) = self.samples.last() else {
                return;
            };
            let cutoff = latest.time_nanos - MAX_AGE_NANOS;
            self.samples.retain(|sample| sample.time_nanos >= cutoff);
        }
    }

    pub fn samples_for(&self, boundary: &LapBoundary, pre_roll_nanos: i64) -> Vec<Sample> {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let out = crate::lap::boundary_to_out(boundary);
            self.session
                .buffer_samples_for(&out, pre_roll_nanos)
                .into_iter()
                .map(crate::model::sample_from_out)
                .collect()
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            let start = boundary.start_nanos - pre_roll_nanos;
            self.samples
                .iter()
                .filter(|sample| {
                    sample.time_nanos >= start && sample.time_nanos <= boundary.end_nanos
                })
                .cloned()
                .collect()
        }
    }

    pub fn covers(&self, boundary: &LapBoundary) -> bool {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session
                .buffer_covers(&crate::lap::boundary_to_out(boundary))
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.samples
                .first()
                .is_some_and(|sample| sample.time_nanos < boundary.start_nanos)
        }
    }

    pub fn trim_before(&mut self, nanos: i64) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session.buffer_trim_before(nanos);
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.samples.retain(|sample| sample.time_nanos >= nanos);
        }
    }

    pub fn clear(&mut self) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session.buffer_clear();
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.samples.clear();
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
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
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    session: lapcraft_blood::Session,
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    buffer: LapSampleBuffer,
    sink: S,
    state: CaptureState,
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    expected_start_nanos: Option<i64>,
}

impl<S: LapSink> LapCaptureCoordinator<S> {
    pub fn new(sink: S) -> Self {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            Self {
                session: lapcraft_blood::Session::new(),
                sink,
                state: CaptureState::Idle,
            }
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            Self {
                buffer: LapSampleBuffer::new(),
                sink,
                state: CaptureState::Idle,
                expected_start_nanos: None,
            }
        }
    }

    pub fn state(&self) -> &CaptureState {
        &self.state
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    pub fn request_capture(&mut self, expected_lap_start_nanos: i64) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session.request_capture(expected_lap_start_nanos);
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.expected_start_nanos = Some(expected_lap_start_nanos);
        }
        self.state = CaptureState::Capturing;
    }

    pub fn cancel_capture(&mut self) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session.cancel_capture();
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.expected_start_nanos = None;
        }
        self.state = CaptureState::Idle;
    }

    pub fn on_sample(&mut self, sample: Sample) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session
                .buffer_add(&crate::model::sample_to_out(&sample));
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.buffer.add(sample);
        }
    }

    pub fn on_boundary(&mut self, boundary: &LapBoundary) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            match self
                .session
                .handle_boundary(&crate::lap::boundary_to_out(boundary))
            {
                lapcraft_blood::CaptureDecision::Keep => {}
                lapcraft_blood::CaptureDecision::Save { samples, .. } => {
                    let samples: Vec<Sample> = samples
                        .into_iter()
                        .map(crate::model::sample_from_out)
                        .collect();
                    let saved = self.sink.save(boundary, &samples);
                    self.state = CaptureState::Saved {
                        lap_id: saved,
                        lap_time_ms: boundary.lap_time_ms,
                    };
                }
                lapcraft_blood::CaptureDecision::Rejected(reason) => {
                    self.state = CaptureState::Rejected(reason);
                }
            }
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            let expected = self.expected_start_nanos;
            if self.state != CaptureState::Capturing {
                self.buffer.trim_before(boundary.end_nanos - KEEP_NANOS);
                return;
            }
            if Some(boundary.start_nanos) != expected || !self.buffer.covers(boundary) {
                self.expected_start_nanos = None;
                self.state =
                    CaptureState::Rejected("Lap started before the app connected".to_owned());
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
    }

    pub fn on_disconnect(&mut self) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            self.session.disconnect();
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            self.expected_start_nanos = None;
            self.buffer.clear();
        }
        if self.state == CaptureState::Capturing {
            self.state = CaptureState::Idle;
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const KEEP_NANOS: i64 = 3_000_000_000;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const DEFAULT_PRE_ROLL_NANOS: i64 = 2_000_000_000;
