use crate::lap::{CurrentLap, LapBoundary};

pub enum DecodeOutcome {
    Success {
        sample: crate::model::Sample,
        boundary: Option<LapBoundary>,
    },
    Invalid(String),
}

pub enum CaptureDecision {
    Keep,
    Save {
        boundary: LapBoundary,
        samples: Vec<crate::model::Sample>,
    },
    Rejected(String),
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub struct TelemetrySession {
    session: lapcraft_blood::Session,
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
impl TelemetrySession {
    pub fn new() -> Self {
        Self {
            session: lapcraft_blood::Session::new(),
        }
    }

    pub fn datagram(&mut self, bytes: &[u8], received_at_nanos: i64) -> DecodeOutcome {
        match self.session.datagram(bytes, received_at_nanos) {
            lapcraft_blood::DecodeOutcome::Success { sample, boundary } => DecodeOutcome::Success {
                sample: crate::model::sample_from_out(sample),
                boundary: boundary.map(|value| crate::lap::boundary_from_out(&value)),
            },
            lapcraft_blood::DecodeOutcome::Invalid(reason) => DecodeOutcome::Invalid(reason),
        }
    }

    pub fn current_lap(&self) -> CurrentLap {
        match self.session.current_lap() {
            1 => CurrentLap::FromLine {
                start_nanos: self.session.current_lap_start(),
            },
            2 => CurrentLap::MidLap {
                start_nanos: self.session.current_lap_start(),
            },
            _ => CurrentLap::None,
        }
    }

    pub fn request_capture(&mut self, expected_start_nanos: i64) {
        self.session.request_capture(expected_start_nanos);
    }

    pub fn cancel_capture(&mut self) {
        self.session.cancel_capture();
    }

    pub fn disconnect(&mut self) {
        self.session.disconnect();
    }

    pub fn handle_boundary(&mut self, boundary: &LapBoundary) -> CaptureDecision {
        match self
            .session
            .handle_boundary(&crate::lap::boundary_to_out(boundary))
        {
            lapcraft_blood::CaptureDecision::Keep => CaptureDecision::Keep,
            lapcraft_blood::CaptureDecision::Save { samples, .. } => CaptureDecision::Save {
                boundary: boundary.clone(),
                samples: samples
                    .into_iter()
                    .map(crate::model::sample_from_out)
                    .collect(),
            },
            lapcraft_blood::CaptureDecision::Rejected(reason) => CaptureDecision::Rejected(reason),
        }
    }

    pub fn packets_per_second(&self, now_nanos: i64) -> u64 {
        self.session.pps(now_nanos)
    }

    pub fn accepted_packets(&self) -> u64 {
        self.session.accepted_packets()
    }

    pub fn decode_errors(&self) -> u64 {
        self.session.decode_errors()
    }

    pub fn last_failure(&self) -> Option<String> {
        self.session.last_failure()
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
impl Default for TelemetrySession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub struct TelemetrySession {
    detector: crate::lap::LapDetector,
    buffer: crate::capture::LapSampleBuffer,
    failures: crate::protocol::DecodeFailureLog,
    last_failure: String,
    packets: std::collections::VecDeque<i64>,
    accepted: u64,
    errors: u64,
    expected_start_nanos: Option<i64>,
    state: NativeCaptureState,
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum NativeCaptureState {
    Idle,
    Capturing,
    Saved,
    Rejected,
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
impl TelemetrySession {
    pub fn new() -> Self {
        Self {
            detector: crate::lap::LapDetector::new(),
            buffer: crate::capture::LapSampleBuffer::new(),
            failures: crate::protocol::DecodeFailureLog::new(5),
            last_failure: String::new(),
            packets: std::collections::VecDeque::new(),
            accepted: 0,
            errors: 0,
            expected_start_nanos: None,
            state: NativeCaptureState::Idle,
        }
    }

    pub fn datagram(&mut self, bytes: &[u8], received_at_nanos: i64) -> DecodeOutcome {
        use crate::protocol::{DecodeResult, Gt7Decoder, TelemetryDecoder};

        match Gt7Decoder.decode(bytes, received_at_nanos) {
            DecodeResult::Success(sample) => {
                self.accepted += 1;
                self.packets.push_back(received_at_nanos);
                self.prune(received_at_nanos);
                self.buffer.add(sample.clone());
                let boundary = self.detector.on_sample(&sample);
                DecodeOutcome::Success { sample, boundary }
            }
            DecodeResult::Invalid(reason) => {
                self.errors += 1;
                if self.failures.record(bytes.len(), &reason) {
                    self.last_failure = format!("{} {reason}", bytes.len());
                }
                DecodeOutcome::Invalid(format!("{} {reason}", bytes.len()))
            }
        }
    }

    pub fn current_lap(&self) -> CurrentLap {
        self.detector.current_lap()
    }

    pub fn request_capture(&mut self, expected_start_nanos: i64) {
        self.expected_start_nanos = Some(expected_start_nanos);
        self.state = NativeCaptureState::Capturing;
    }

    pub fn cancel_capture(&mut self) {
        self.expected_start_nanos = None;
        self.state = NativeCaptureState::Idle;
    }

    pub fn disconnect(&mut self) {
        self.expected_start_nanos = None;
        self.buffer.clear();
        if self.state == NativeCaptureState::Capturing {
            self.state = NativeCaptureState::Idle;
        }
    }

    pub fn handle_boundary(&mut self, boundary: &LapBoundary) -> CaptureDecision {
        if self.state != NativeCaptureState::Capturing {
            self.buffer.trim_before(boundary.end_nanos - 3_000_000_000);
            return CaptureDecision::Keep;
        }
        if Some(boundary.start_nanos) != self.expected_start_nanos || !self.buffer.covers(boundary)
        {
            self.expected_start_nanos = None;
            self.state = NativeCaptureState::Rejected;
            self.buffer.trim_before(boundary.end_nanos - 3_000_000_000);
            return CaptureDecision::Rejected("Lap started before the app connected".to_owned());
        }
        let samples = self.buffer.samples_for(boundary, 2_000_000_000);
        self.expected_start_nanos = None;
        self.state = NativeCaptureState::Saved;
        self.buffer.trim_before(boundary.end_nanos - 3_000_000_000);
        CaptureDecision::Save {
            boundary: boundary.clone(),
            samples,
        }
    }

    pub fn packets_per_second(&self, now_nanos: i64) -> u64 {
        let mut count = 0;
        for time in self.packets.iter() {
            if now_nanos - time <= 1_000_000_000 {
                count += 1;
            }
        }
        count
    }

    pub fn accepted_packets(&self) -> u64 {
        self.accepted
    }

    pub fn decode_errors(&self) -> u64 {
        self.errors
    }

    pub fn last_failure(&self) -> Option<String> {
        if self.last_failure.is_empty() {
            None
        } else {
            Some(self.last_failure.clone())
        }
    }

    fn prune(&mut self, now_nanos: i64) {
        while self
            .packets
            .front()
            .is_some_and(|time| now_nanos - time > 1_000_000_000)
        {
            self.packets.pop_front();
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
impl Default for TelemetrySession {
    fn default() -> Self {
        Self::new()
    }
}
