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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LapEventType {
    Brake,
    Throttle,
    Apex,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LapEvent {
    pub kind: LapEventType,
    pub time_ms: i32,
}

const MIN_EVENT_GAP_MS: i32 = 600;
const BRAKE_ON: i32 = 1;
const THROTTLE_ON: i32 = 60;
const TURN_STEERING: f32 = 0.35;
const TURN_CURVATURE: f32 = 0.08;
const TURN_WINDOW_MS: i32 = 250;

pub fn lap_events(samples: &[Sample], start_nanos: i64) -> Vec<LapEvent> {
    if samples.is_empty() {
        return Vec::new();
    }
    let times: Vec<i32> = samples
        .iter()
        .map(|sample| lap_time_ms(sample, start_nanos))
        .collect();
    let mut events = Vec::new();
    let mut last_time: [Option<i32>; 4] = [None; 4];
    let mut add = |kind: LapEventType, time_ms: i32| {
        let slot = &mut last_time[event_index(kind)];
        if slot.is_some_and(|previous| time_ms - previous < MIN_EVENT_GAP_MS) {
            return;
        }
        *slot = Some(time_ms);
        events.push(LapEvent { kind, time_ms });
    };

    let mut previous: Option<&Sample> = None;
    for sample in samples {
        let time_ms = lap_time_ms(sample, start_nanos);
        if sample.brake >= BRAKE_ON && previous.is_none_or(|before| before.brake < BRAKE_ON) {
            add(LapEventType::Brake, time_ms);
        }
        if sample.throttle >= THROTTLE_ON
            && previous.is_none_or(|before| before.throttle < THROTTLE_ON)
        {
            add(LapEventType::Throttle, time_ms);
        }
        previous = Some(sample);
    }

    let steering_available = samples.iter().any(|sample| sample.steering.is_some());
    let curvature = if steering_available {
        None
    } else {
        Some(curvature_at(samples, &times))
    };
    let threshold = if steering_available {
        TURN_STEERING
    } else {
        TURN_CURVATURE
    };
    let signal_at = |index: usize| -> f32 {
        if steering_available {
            samples[index].steering.unwrap_or(0.0).abs()
        } else {
            curvature.as_ref().map_or(0.0, |values| values[index].abs())
        }
    };

    let mut in_corner = false;
    let mut apex_index = 0;
    let mut apex_value = 0.0f32;
    for index in 0..samples.len() {
        let value = signal_at(index);
        if !in_corner {
            if value >= threshold {
                in_corner = true;
                apex_index = index;
                apex_value = value;
            }
            continue;
        }
        if value > apex_value {
            apex_value = value;
            apex_index = index;
        }
        if value < threshold {
            add(LapEventType::Apex, times[apex_index]);
            add(LapEventType::Exit, times[index]);
            in_corner = false;
        }
    }
    if in_corner {
        add(LapEventType::Apex, times[apex_index]);
        add(LapEventType::Exit, *times.last().unwrap());
    }
    events.sort_by_key(|event| event.time_ms);
    events
}

fn event_index(kind: LapEventType) -> usize {
    match kind {
        LapEventType::Brake => 0,
        LapEventType::Throttle => 1,
        LapEventType::Apex => 2,
        LapEventType::Exit => 3,
    }
}

fn curvature_at(samples: &[Sample], times: &[i32]) -> Vec<f32> {
    let heading = |from: usize, to: usize| -> f32 {
        (samples[to].position_z - samples[from].position_z)
            .atan2(samples[to].position_x - samples[from].position_x)
    };
    let index_at = |time: i32| -> usize {
        match times.binary_search(&time) {
            Ok(index) => index,
            Err(index) => index.min(times.len() - 1),
        }
    };
    (0..samples.len())
        .map(|index| {
            let before = index_at(times[index] - TURN_WINDOW_MS);
            let after = index_at(times[index] + TURN_WINDOW_MS);
            if before == index || after == index {
                0.0
            } else {
                wrap_angle(heading(index, after) - heading(before, index))
            }
        })
        .collect()
}

fn wrap_angle(angle: f32) -> f32 {
    let pi = std::f32::consts::PI;
    let two_pi = pi * 2.0;
    let mut wrapped = angle;
    while wrapped > pi {
        wrapped -= two_pi;
    }
    while wrapped < -pi {
        wrapped += two_pi;
    }
    wrapped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event_sample(time_nanos: i64, throttle: i32, brake: i32) -> Sample {
        let mut sample = Sample::test_sample(time_nanos, 1, 0);
        sample.throttle = throttle;
        sample.brake = brake;
        sample
    }

    #[test]
    fn lap_events_finds_brake_and_throttle_transitions_with_minimum_gap() {
        let samples = vec![
            event_sample(0, 0, 0),
            event_sample(100_000_000, 200, 0),
            event_sample(200_000_000, 200, 120),
            event_sample(300_000_000, 0, 120),
            event_sample(400_000_000, 0, 0),
            event_sample(800_000_000, 0, 80),
        ];
        let events = lap_events(&samples, 0);
        let brakes: Vec<i32> = events
            .iter()
            .filter(|event| event.kind == LapEventType::Brake)
            .map(|event| event.time_ms)
            .collect();
        assert_eq!(brakes, vec![200, 800]);
        let throttles: Vec<i32> = events
            .iter()
            .filter(|event| event.kind == LapEventType::Throttle)
            .map(|event| event.time_ms)
            .collect();
        assert_eq!(throttles, vec![100]);
    }

    #[test]
    fn lap_events_uses_steering_for_apex_and_exit_when_recorded() {
        let mut samples = Vec::new();
        for (index, steering) in [0.0, 0.0, 0.5, 0.8, 0.4, 0.0, 0.0].into_iter().enumerate() {
            let mut sample = Sample::test_sample(index as i64 * 100_000_000, 1, index as i32);
            sample.throttle = 200;
            sample.steering = Some(steering);
            samples.push(sample);
        }
        let events = lap_events(&samples, 0);
        let apex: Vec<i32> = events
            .iter()
            .filter(|event| event.kind == LapEventType::Apex)
            .map(|event| event.time_ms)
            .collect();
        let exit: Vec<i32> = events
            .iter()
            .filter(|event| event.kind == LapEventType::Exit)
            .map(|event| event.time_ms)
            .collect();
        assert_eq!(apex, vec![300]);
        assert_eq!(exit, vec![500]);
    }
}
