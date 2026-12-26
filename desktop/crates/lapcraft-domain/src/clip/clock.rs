#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LapClock {
    pub start_frame_ms: i64,
    pub lap_time_ms: i32,
    pub span_ms: i32,
}

impl LapClock {
    pub fn for_trimmed_lap(lead_in_ms: i32, lap_time_ms: i32, span_ms: i32) -> Self {
        Self {
            start_frame_ms: i64::from(lead_in_ms),
            lap_time_ms,
            span_ms,
        }
    }

    pub fn for_lap_start(start_ms: i64, lap_time_ms: i32, span_ms: i32) -> Self {
        Self {
            start_frame_ms: start_ms,
            lap_time_ms,
            span_ms,
        }
    }

    fn span(&self) -> i32 {
        self.span_ms.max(1)
    }

    pub fn telemetry_ms(&self, clip_ms: i64) -> i32 {
        (clip_ms - self.start_frame_ms).clamp(0, i64::from(self.span())) as i32
    }

    pub fn lap_ms(&self, clip_ms: i64) -> i32 {
        let span = i64::from(self.span());
        let lap = (i64::from(self.telemetry_ms(clip_ms)) * i64::from(self.lap_time_ms)) / span;
        lap.clamp(0, i64::from(self.lap_time_ms)) as i32
    }

    pub fn clip_ms(&self, telemetry_ms: i32) -> i64 {
        i64::from(telemetry_ms) + self.start_frame_ms
    }

    pub fn clip_at_lap_ms(&self, lap_ms: i32) -> i64 {
        let span = i64::from(self.span());
        let lap_time = i64::from(self.lap_time_ms.max(1));
        self.start_frame_ms + i64::from(lap_ms) * span / lap_time
    }

    pub fn trim_in_ms(&self) -> i64 {
        self.start_frame_ms
    }

    pub fn trim_out_ms(&self) -> i64 {
        self.start_frame_ms + i64::from(self.span())
    }

    pub fn end_clip_ms(&self) -> i64 {
        self.trim_out_ms()
    }
}
