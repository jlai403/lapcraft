use crate::Sample;

const MAX_STEP_M: f64 = 200.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TrackProgressTable {
    times_ms: Vec<i32>,
    cumulative: Vec<f64>,
    total_meters: f64,
}

impl TrackProgressTable {
    pub fn percent_of_sample(&self, index: usize) -> f32 {
        let index = index.min(self.cumulative.len() - 1);
        ((self.cumulative[index] / self.total_meters) * 100.0).clamp(0.0, 100.0) as f32
    }

    pub fn percent_at(&self, time_ms: i32) -> f32 {
        if time_ms <= self.times_ms[0] {
            return 0.0;
        }
        if time_ms >= *self.times_ms.last().unwrap() {
            return 100.0;
        }
        let index = self.insertion_index(time_ms);
        self.percent_at_distance(self.distance_at(index, time_ms))
    }

    pub fn time_at_percent(&self, percent: f32, lap_time_ms: i32) -> i32 {
        if percent <= 0.0 {
            return 0;
        }
        if percent >= 100.0 {
            return lap_time_ms;
        }
        let target = f64::from(percent) / 100.0 * self.total_meters;
        let high = self.insertion_distance(target);
        let prev = high - 1;
        let span = self.cumulative[high] - self.cumulative[prev];
        let fraction = if span <= 0.0 {
            0.0
        } else {
            (target - self.cumulative[prev]) / span
        };
        let ms = f64::from(self.times_ms[prev])
            + f64::from(self.times_ms[high] - self.times_ms[prev]) * fraction;
        round_f64_to_i32(ms).clamp(0, lap_time_ms)
    }

    fn insertion_index(&self, time_ms: i32) -> usize {
        self.times_ms
            .partition_point(|existing| *existing < time_ms)
    }

    fn distance_at(&self, high: usize, time_ms: i32) -> f64 {
        let prev = high - 1;
        let span = self.times_ms[high] - self.times_ms[prev];
        if span <= 0 {
            return self.cumulative[prev];
        }
        let fraction = f64::from(time_ms - self.times_ms[prev]) / f64::from(span);
        self.cumulative[prev] + (self.cumulative[high] - self.cumulative[prev]) * fraction
    }

    fn insertion_distance(&self, target: f64) -> usize {
        let index = self.cumulative.partition_point(|value| *value < target);
        index.clamp(1, self.cumulative.len() - 1)
    }

    fn percent_at_distance(&self, distance: f64) -> f32 {
        ((distance / self.total_meters) * 100.0).clamp(0.0, 100.0) as f32
    }
}

pub struct TrackProgress;

impl TrackProgress {
    pub fn table(samples: &[Sample], lap_start_nanos: i64) -> Option<TrackProgressTable> {
        if samples.len() < 2 {
            return None;
        }
        let mut times_ms = Vec::with_capacity(samples.len());
        let mut cumulative = vec![0.0; samples.len()];
        let mut total = 0.0;
        for (index, sample) in samples.iter().enumerate() {
            times_ms.push(((sample.time_nanos - lap_start_nanos) / 1_000_000) as i32);
            if index == 0 {
                continue;
            }
            let previous = &samples[index - 1];
            let step = f64::from(sample.position_x - previous.position_x)
                .hypot(f64::from(sample.position_z - previous.position_z));
            if step <= MAX_STEP_M {
                total += step;
            }
            cumulative[index] = total;
        }
        if total <= 0.0 {
            return None;
        }
        Some(TrackProgressTable {
            times_ms,
            cumulative,
            total_meters: total,
        })
    }

    pub fn percent_at(samples: &[Sample], lap_start_nanos: i64, time_ms: i32) -> f32 {
        Self::table(samples, lap_start_nanos)
            .map(|table| table.percent_at(time_ms))
            .unwrap_or(0.0)
    }

    pub fn time_at_percent(
        samples: &[Sample],
        lap_start_nanos: i64,
        percent: f32,
        lap_time_ms: i32,
    ) -> i32 {
        Self::table(samples, lap_start_nanos)
            .map(|table| table.time_at_percent(percent, lap_time_ms))
            .unwrap_or(0)
    }
}

fn round_f64_to_i32(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}
