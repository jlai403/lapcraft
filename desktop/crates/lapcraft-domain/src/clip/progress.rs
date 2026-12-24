use crate::Sample;

const MAX_STEP_M: f64 = 200.0;
const PATH_STEP_M: f64 = 2.5;
const WINDOW_BEHIND_M: f64 = 10.0;
const WINDOW_AHEAD_M: f64 = 30.0;
const OFF_PATH_M: f64 = 50.0;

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

#[derive(Clone, Debug, PartialEq)]
pub struct TrackAlignment {
    axis: Vec<f32>,
    times_ms: Vec<i32>,
}

impl TrackAlignment {
    pub fn axis_percent_of_sample(&self, index: usize) -> f32 {
        self.axis[index.min(self.axis.len() - 1)]
    }

    pub fn reference_time_at(&self, percent: f32, lap_time_ms: i32) -> i32 {
        if self.axis.is_empty() {
            return 0;
        }
        if percent <= self.axis[0] {
            return self.times_ms[0];
        }
        if percent >= *self.axis.last().unwrap() {
            return lap_time_ms;
        }
        let mut low = 0;
        let mut high = self.axis.len() - 1;
        while low < high {
            let mid = (low + high) / 2;
            if self.axis[mid] < percent {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let span = self.axis[low] - self.axis[low - 1];
        if span <= 0.0 {
            return self.times_ms[low];
        }
        let fraction = (percent - self.axis[low - 1]) / span;
        let ms = f64::from(self.times_ms[low - 1])
            + f64::from(self.times_ms[low] - self.times_ms[low - 1]) * f64::from(fraction);
        round_f64_to_i32(ms).clamp(0, lap_time_ms)
    }
}

struct TrackPath {
    xs: Vec<f64>,
    zs: Vec<f64>,
    metres: Vec<f64>,
}

impl TrackPath {
    fn of(samples: &[Sample]) -> Option<Self> {
        if samples.len() < 2 {
            return None;
        }
        let xs: Vec<f64> = samples
            .iter()
            .map(|sample| f64::from(sample.position_x))
            .collect();
        let zs: Vec<f64> = samples
            .iter()
            .map(|sample| f64::from(sample.position_z))
            .collect();
        let mut cumulative = vec![0.0; samples.len()];
        let mut total = 0.0;
        for index in 1..samples.len() {
            let step = (xs[index] - xs[index - 1]).hypot(zs[index] - zs[index - 1]);
            if step > MAX_STEP_M {
                return None;
            }
            total += step;
            cumulative[index] = total;
        }
        if total <= 0.0 {
            return None;
        }
        let limit = (total / PATH_STEP_M) as usize + 2;
        let mut vertex_x = vec![0.0; limit];
        let mut vertex_z = vec![0.0; limit];
        let mut vertex_m = vec![0.0; limit];
        vertex_x[0] = xs[0];
        vertex_z[0] = zs[0];
        let mut count = 1;
        let mut target = PATH_STEP_M;
        for index in 1..samples.len() {
            let start = cumulative[index - 1];
            let span = cumulative[index] - start;
            if span <= 0.0 {
                continue;
            }
            while target <= cumulative[index] && count < limit {
                let fraction = (target - start) / span;
                vertex_x[count] = xs[index - 1] + (xs[index] - xs[index - 1]) * fraction;
                vertex_z[count] = zs[index - 1] + (zs[index] - zs[index - 1]) * fraction;
                vertex_m[count] = target;
                count += 1;
                target += PATH_STEP_M;
            }
        }
        if vertex_m[count - 1] < total {
            vertex_x[count] = *xs.last().unwrap();
            vertex_z[count] = *zs.last().unwrap();
            vertex_m[count] = total;
            count += 1;
        }
        vertex_x.truncate(count);
        vertex_z.truncate(count);
        vertex_m.truncate(count);
        Some(Self {
            xs: vertex_x,
            zs: vertex_z,
            metres: vertex_m,
        })
    }

    fn total(&self) -> f64 {
        *self.metres.last().unwrap()
    }

    fn project(&self, x: f64, z: f64, from_metres: f64, advance: f64) -> f64 {
        let near = self.nearest(
            x,
            z,
            from_metres - WINDOW_BEHIND_M,
            from_metres + WINDOW_AHEAD_M + 2.0 * advance,
        );
        if near.0 <= OFF_PATH_M {
            return near.1;
        }
        let anywhere = self.nearest(x, z, 0.0, self.total());
        if anywhere.0 * 2.0 <= near.0 {
            anywhere.1
        } else {
            near.1
        }
    }

    fn nearest(&self, x: f64, z: f64, from: f64, to: f64) -> (f64, f64) {
        let first = self.segment_at(from.clamp(0.0, self.total()));
        let last = self.segment_at(to.clamp(0.0, self.total()));
        let mut best = (f64::MAX, self.metres[first]);
        for index in first..=last {
            let start_x = self.xs[index];
            let start_z = self.zs[index];
            let delta_x = self.xs[index + 1] - start_x;
            let delta_z = self.zs[index + 1] - start_z;
            let span = delta_x * delta_x + delta_z * delta_z;
            let t = if span <= 0.0 {
                0.0
            } else {
                (((x - start_x) * delta_x + (z - start_z) * delta_z) / span).clamp(0.0, 1.0)
            };
            let distance = (x - (start_x + delta_x * t)).hypot(z - (start_z + delta_z * t));
            if distance < best.0 {
                best = (
                    distance,
                    self.metres[index] + (self.metres[index + 1] - self.metres[index]) * t,
                );
            }
        }
        best
    }

    fn segment_at(&self, at: f64) -> usize {
        let mut low = 0;
        let mut high = self.xs.len() - 2;
        while low < high {
            let mid = (low + high) / 2;
            if self.metres[mid + 1] <= at {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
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

    pub fn align(
        primary: &[Sample],
        reference: &[Sample],
        reference_start: i64,
    ) -> Option<TrackAlignment> {
        let path = TrackPath::of(primary)?;
        if reference.len() < 2 {
            return None;
        }
        let mut axis = Vec::with_capacity(reference.len());
        let mut times_ms = Vec::with_capacity(reference.len());
        let mut previous_metres = 0.0;
        for (index, sample) in reference.iter().enumerate() {
            times_ms.push(((sample.time_nanos - reference_start) / 1_000_000) as i32);
            let advance = if index == 0 {
                0.0
            } else {
                let previous = &reference[index - 1];
                let step = f64::from(sample.position_x - previous.position_x)
                    .hypot(f64::from(sample.position_z - previous.position_z));
                if step <= MAX_STEP_M { step } else { 0.0 }
            };
            let metres = path
                .project(
                    f64::from(sample.position_x),
                    f64::from(sample.position_z),
                    previous_metres,
                    advance,
                )
                .max(previous_metres);
            previous_metres = metres;
            axis.push(((metres / path.total()) * 100.0).clamp(0.0, 100.0) as f32);
        }
        Some(TrackAlignment { axis, times_ms })
    }
}

fn round_f64_to_i32(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}
