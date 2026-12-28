use crate::model::Sample;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LapTimeSource {
    Reported,
    Measured,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LapBoundary {
    pub lap_number: i32,
    pub start_nanos: i64,
    pub end_nanos: i64,
    pub lap_time_ms: i32,
    pub lap_time_source: LapTimeSource,
}

impl LapBoundary {
    pub fn new(lap_number: i32, start_nanos: i64, end_nanos: i64, lap_time_ms: i32) -> Self {
        Self {
            lap_number,
            start_nanos,
            end_nanos,
            lap_time_ms,
            lap_time_source: LapTimeSource::Reported,
        }
    }

    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    fn with_source(mut self, source: LapTimeSource) -> Self {
        self.lap_time_source = source;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CurrentLap {
    #[default]
    None,
    FromLine {
        start_nanos: i64,
    },
    MidLap {
        start_nanos: i64,
    },
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) fn boundary_from_out(b: &lapcraft_blood::LapBoundaryOut) -> LapBoundary {
    LapBoundary {
        lap_number: b.lap_number,
        start_nanos: b.start_nanos,
        end_nanos: b.end_nanos,
        lap_time_ms: b.lap_time_ms,
        lap_time_source: if b.source == 1 {
            LapTimeSource::Measured
        } else {
            LapTimeSource::Reported
        },
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) fn boundary_to_out(b: &LapBoundary) -> lapcraft_blood::LapBoundaryOut {
    lapcraft_blood::LapBoundaryOut {
        lap_number: b.lap_number,
        start_nanos: b.start_nanos,
        end_nanos: b.end_nanos,
        lap_time_ms: b.lap_time_ms,
        source: match b.lap_time_source {
            LapTimeSource::Reported => 0,
            LapTimeSource::Measured => 1,
        },
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub struct LapDetector {
    session: lapcraft_blood::Session,
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
impl LapDetector {
    pub fn new() -> Self {
        Self {
            session: lapcraft_blood::Session::new(),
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

    pub fn on_sample(&mut self, sample: &Sample) -> Option<LapBoundary> {
        let out = crate::model::sample_to_out(sample);
        self.session
            .detector_on_sample(&out)
            .map(|boundary| boundary_from_out(&boundary))
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
impl Default for LapDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
#[derive(Default)]
pub struct LapDetector {
    previous_lap_count: Option<i32>,
    last_packet_id: Option<i32>,
    last_time_nanos: Option<i64>,
    current_lap: CurrentLap,
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
impl LapDetector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_lap(&self) -> CurrentLap {
        self.current_lap
    }

    pub fn on_sample(&mut self, sample: &Sample) -> Option<LapBoundary> {
        if Some(sample.packet_id) == self.last_packet_id {
            return None;
        }
        if let Some(last) = self.last_time_nanos
            && sample.time_nanos <= last
        {
            return None;
        }
        let Some(previous) = self.previous_lap_count else {
            self.previous_lap_count = Some(sample.lap_count);
            self.current_lap = CurrentLap::MidLap {
                start_nanos: sample.time_nanos,
            };
            self.last_packet_id = Some(sample.packet_id);
            self.last_time_nanos = Some(sample.time_nanos);
            return None;
        };
        if sample.lap_count < previous {
            self.previous_lap_count = Some(sample.lap_count);
            self.current_lap = CurrentLap::MidLap {
                start_nanos: sample.time_nanos,
            };
            self.last_packet_id = Some(sample.packet_id);
            self.last_time_nanos = Some(sample.time_nanos);
            return None;
        }
        let mut boundary = None;
        if sample.lap_count > previous {
            let lap_number = sample.lap_count - 1;
            if lap_number > 0 {
                let start_nanos = match self.current_lap {
                    CurrentLap::MidLap { start_nanos } | CurrentLap::FromLine { start_nanos } => {
                        start_nanos
                    }
                    CurrentLap::None => sample.time_nanos,
                };
                let measured_ms = ((sample.time_nanos - start_nanos) / 1_000_000) as i32;
                let reported = sample.last_lap_time_ms;
                let lap_time_ms = if reported > 0 { reported } else { measured_ms };
                let source = if reported > 0 {
                    LapTimeSource::Reported
                } else {
                    LapTimeSource::Measured
                };
                let complete =
                    reported <= 0 || (measured_ms - reported).abs() <= LAP_SPAN_TOLERANCE_MS;
                if complete && (MIN_PLAUSIBLE_LAP_MS..=MAX_PLAUSIBLE_LAP_MS).contains(&lap_time_ms)
                {
                    boundary = Some(
                        LapBoundary::new(lap_number, start_nanos, sample.time_nanos, lap_time_ms)
                            .with_source(source),
                    );
                }
            }
            self.current_lap = CurrentLap::FromLine {
                start_nanos: sample.time_nanos,
            };
        }
        self.previous_lap_count = Some(sample.lap_count);
        self.last_packet_id = Some(sample.packet_id);
        self.last_time_nanos = Some(sample.time_nanos);
        boundary
    }
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const MIN_PLAUSIBLE_LAP_MS: i32 = 10_000;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const MAX_PLAUSIBLE_LAP_MS: i32 = 1_800_000;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const LAP_SPAN_TOLERANCE_MS: i32 = 2_000;
