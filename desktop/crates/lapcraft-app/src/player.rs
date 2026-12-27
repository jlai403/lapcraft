use lapcraft_domain::Sample;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LapStats {
    pub lap_time_ms: i32,
    pub top_speed_mps: f32,
    pub min_speed_mps: f32,
    pub avg_speed_mps: f32,
    pub brake_time_ms: i32,
    pub full_throttle_ms: i32,
}

pub type PlayerSample = Sample;

pub fn lap_time_ms(sample: &Sample, start_nanos: i64) -> i32 {
    ((sample.time_nanos - start_nanos) / 1_000_000) as i32
}

pub fn lap_samples(samples: &[Sample], start_nanos: i64, end_nanos: i64) -> Vec<Sample> {
    samples
        .iter()
        .filter(|sample| sample.time_nanos >= start_nanos && sample.time_nanos <= end_nanos)
        .cloned()
        .collect()
}

pub fn interpolate_sample(samples: &[Sample], start_nanos: i64, time_ms: i32) -> Option<Sample> {
    if samples.is_empty() {
        return None;
    }
    let mut ordered: Vec<&Sample> = samples.iter().collect();
    ordered.sort_by_key(|sample| lap_time_ms(sample, start_nanos));
    match ordered.binary_search_by_key(&time_ms, |sample| lap_time_ms(sample, start_nanos)) {
        Ok(index) => Some(ordered[index].clone()),
        Err(insert) => {
            if insert == 0 {
                return Some(ordered[0].clone());
            }
            if insert >= ordered.len() {
                return Some(ordered[ordered.len() - 1].clone());
            }
            let a = ordered[insert - 1];
            let b = ordered[insert];
            let a_ms = lap_time_ms(a, start_nanos);
            let b_ms = lap_time_ms(b, start_nanos);
            if b_ms <= a_ms {
                return Some(a.clone());
            }
            let t = (time_ms - a_ms) as f32 / (b_ms - a_ms) as f32;
            let lerp = |start: f32, end: f32| start + (end - start) * t;
            let round =
                |start: i32, end: i32| (start as f32 + (end - start) as f32 * t).round() as i32;
            Some(Sample {
                time_nanos: a.time_nanos
                    + ((b.time_nanos - a.time_nanos) as f64 * f64::from(t)).round() as i64,
                speed_mps: lerp(a.speed_mps, b.speed_mps),
                throttle: round(a.throttle, b.throttle),
                brake: round(a.brake, b.brake),
                gear: if t < 0.5 { a.gear } else { b.gear },
                rpm: lerp(a.rpm, b.rpm),
                position_x: lerp(a.position_x, b.position_x),
                position_y: lerp(a.position_y, b.position_y),
                position_z: lerp(a.position_z, b.position_z),
                steering: match (a.steering, b.steering) {
                    (Some(left), Some(right)) => Some(lerp(left, right)),
                    (Some(left), None) => Some(left),
                    (None, Some(right)) => Some(right),
                    (None, None) => None,
                },
                fuel: lerp(a.fuel, b.fuel),
                tyre_temp_fl: lerp(a.tyre_temp_fl, b.tyre_temp_fl),
                tyre_temp_fr: lerp(a.tyre_temp_fr, b.tyre_temp_fr),
                tyre_temp_rl: lerp(a.tyre_temp_rl, b.tyre_temp_rl),
                tyre_temp_rr: lerp(a.tyre_temp_rr, b.tyre_temp_rr),
                ..a.clone()
            })
        }
    }
}

pub fn stats_at(
    samples: &[Sample],
    start_nanos: i64,
    reported_lap_time_ms: i32,
) -> Option<LapStats> {
    if samples.len() < 2 {
        return None;
    }
    let mut ordered: Vec<&Sample> = samples.iter().collect();
    ordered.sort_by_key(|sample| lap_time_ms(sample, start_nanos));
    let mut top = ordered[0].speed_mps;
    let mut min = top;
    let mut weighted = 0.0f64;
    let mut total = 0i64;
    let mut brake_time = 0i64;
    let mut full_throttle = 0i64;
    for pair in ordered.windows(2) {
        let dt =
            i64::from(lap_time_ms(pair[1], start_nanos) - lap_time_ms(pair[0], start_nanos)).max(0);
        let speed = pair[1].speed_mps;
        top = top.max(speed);
        min = min.min(speed);
        weighted += f64::from(speed) * dt as f64;
        total += dt;
        if pair[1].brake > 0 {
            brake_time += dt;
        }
        if pair[1].throttle >= 200 {
            full_throttle += dt;
        }
    }
    if total == 0 {
        return None;
    }
    Some(LapStats {
        lap_time_ms: reported_lap_time_ms,
        top_speed_mps: top,
        min_speed_mps: min,
        avg_speed_mps: (weighted / total as f64) as f32,
        brake_time_ms: brake_time as i32,
        full_throttle_ms: full_throttle as i32,
    })
}

pub fn speed_unit(imperial: bool) -> &'static str {
    if imperial { "mph" } else { "km/h" }
}

pub fn speed_value(mps: f32, imperial: bool) -> f32 {
    mps * if imperial { 2.23694 } else { 3.6 }
}

pub fn lap_stats_line(stats: &LapStats, imperial: bool) -> String {
    format!(
        "Top {:.0} {} · Min {:.0} · Avg {:.0}",
        speed_value(stats.top_speed_mps, imperial),
        speed_unit(imperial),
        speed_value(stats.min_speed_mps, imperial),
        speed_value(stats.avg_speed_mps, imperial),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackClock {
    pub lap_time_ms: i32,
    pub duration_ms: i32,
    pub playing: bool,
    pub speed: f32,
}

impl PlaybackClock {
    pub fn new(duration_ms: i32) -> Self {
        Self {
            lap_time_ms: 0,
            duration_ms: duration_ms.max(0),
            playing: false,
            speed: 1.0,
        }
    }

    pub fn toggle_play(&mut self) {
        if self.lap_time_ms >= self.duration_ms {
            self.lap_time_ms = 0;
        }
        self.playing = !self.playing;
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    pub fn seek(&mut self, time_ms: i32) {
        self.lap_time_ms = time_ms.clamp(0, self.duration_ms);
    }

    pub fn step(&mut self, delta_ms: i32) {
        self.playing = false;
        self.seek(self.lap_time_ms + delta_ms);
    }

    pub fn tick(&mut self, elapsed_ms: f32) {
        if !self.playing {
            return;
        }
        self.lap_time_ms = (self.lap_time_ms as f32 + elapsed_ms * self.speed).round() as i32;
        if self.lap_time_ms >= self.duration_ms {
            self.lap_time_ms = self.duration_ms;
            self.playing = false;
        }
    }
}

pub fn format_lap_time(ms: i32) -> String {
    if ms <= 0 {
        return "-".to_owned();
    }
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{minutes}:{seconds:02}.{millis:03}")
}
