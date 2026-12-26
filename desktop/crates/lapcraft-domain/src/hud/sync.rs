#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudRead {
    pub clip_ms: i64,
    pub timer_ms: i32,
    pub margin: f32,
    pub score: f32,
}

impl HudRead {
    pub fn new(clip_ms: i64, timer_ms: i32) -> Self {
        Self {
            clip_ms,
            timer_ms,
            margin: 0.0,
            score: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HudFit {
    pub start_ms: i64,
    pub slope: f64,
    pub rms_residual_ms: f64,
    pub reads: Vec<HudRead>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HudVote {
    pub start_ms: i64,
    pub inliers: usize,
    pub total: usize,
    pub rms_ms: f64,
    pub slope: f64,
}

pub struct HudSync;

impl HudSync {
    pub fn implied_start_ms(read: HudRead, lap_time_ms: i32, span_ms: i32) -> i64 {
        if lap_time_ms <= 0 || span_ms <= 0 {
            return read.clip_ms;
        }
        let value = read.clip_ms as f64
            - f64::from(read.timer_ms) * f64::from(span_ms) / f64::from(lap_time_ms);
        round_half_up(value)
    }

    pub fn keyframe_probes(
        positions_ms: &[i64],
        keyframes_ms: &[i64],
        lap_start_ms: i64,
        lap_end_ms: i64,
        min_probes: usize,
    ) -> Vec<i64> {
        if positions_ms.is_empty() || keyframes_ms.is_empty() || lap_start_ms > lap_end_ms {
            return Vec::new();
        }
        let in_lap: Vec<i64> = keyframes_ms
            .iter()
            .copied()
            .filter(|keyframe| *keyframe >= lap_start_ms && *keyframe <= lap_end_ms)
            .collect();
        if in_lap.len() < min_probes {
            return Vec::new();
        }
        let mut picked: Vec<i64> = positions_ms
            .iter()
            .filter_map(|position| {
                in_lap
                    .iter()
                    .copied()
                    .min_by_key(|keyframe| (keyframe - position).abs())
            })
            .collect();
        picked.sort_unstable();
        picked.dedup();
        if picked.len() >= min_probes {
            picked
        } else {
            Vec::new()
        }
    }

    pub fn fit(reads: &[HudRead], lap_time_ms: i32, span_ms: i32, frame_ms: f64) -> Option<HudFit> {
        if reads.len() < 3 {
            return None;
        }
        let xs: Vec<f64> = reads.iter().map(|read| read.clip_ms as f64).collect();
        let ys: Vec<f64> = reads.iter().map(|read| f64::from(read.timer_ms)).collect();
        let n = xs.len() as f64;
        let x_mean = xs.iter().sum::<f64>() / n;
        let y_mean = ys.iter().sum::<f64>() / n;
        let mut sxx = 0.0;
        let mut sxy = 0.0;
        for (x, y) in xs.iter().zip(ys.iter()) {
            let dx = x - x_mean;
            sxx += dx * dx;
            sxy += dx * (y - y_mean);
        }
        if sxx <= 1e-9 {
            return None;
        }
        let b = sxy / sxx;
        let a = y_mean - b * x_mean;
        if !(0.995..=1.005).contains(&b) {
            return None;
        }
        let expected_slope = f64::from(lap_time_ms) / f64::from(span_ms);
        if (b - expected_slope).abs() > 0.0005 {
            return None;
        }
        let mut sse = 0.0;
        for (x, y) in xs.iter().zip(ys.iter()) {
            let predicted = a + b * x;
            let error = y - predicted;
            sse += error * error;
        }
        let rms = (sse / n).sqrt();
        let max_rms = 1.5 * frame_ms * b;
        if rms > max_rms {
            return None;
        }
        let start_ms = round_half_up(-a / b);
        Some(HudFit {
            start_ms,
            slope: b,
            rms_residual_ms: rms,
            reads: reads.to_vec(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn vote(
        reads: &[HudRead],
        lap_time_ms: i32,
        span_ms: i32,
        tolerance_ms: f64,
        step_ms: f64,
        start_min_ms: f64,
        start_max_ms: Option<f64>,
        min_margin: Option<f32>,
        drop_stalled: bool,
    ) -> Option<HudVote> {
        if lap_time_ms <= 0 || span_ms <= 0 {
            return None;
        }
        let ratio = f64::from(lap_time_ms) / f64::from(span_ms);
        let mut list: Vec<HudRead> = reads
            .iter()
            .copied()
            .filter(|read| min_margin.is_none_or(|margin| read.margin >= margin))
            .collect();
        list.sort_by_key(|read| read.clip_ms);
        if drop_stalled {
            let mut kept: Vec<HudRead> = Vec::with_capacity(list.len());
            for read in list {
                if let Some(previous) = kept.last().copied()
                    && (read.clip_ms - previous.clip_ms) as f64 * ratio > 100.0
                    && (read.timer_ms - previous.timer_ms).abs() < 10
                {
                    continue;
                }
                kept.push(read);
            }
            list = kept;
        }
        if let Some(start_max_ms) = start_max_ms {
            list.retain(|read| {
                let start = read.clip_ms as f64
                    - f64::from(read.timer_ms) * f64::from(span_ms) / f64::from(lap_time_ms);
                start >= start_min_ms && start <= start_max_ms
            });
        }
        if list.len() < 3 {
            return None;
        }
        let starts: Vec<f64> = list
            .iter()
            .map(|read| {
                read.clip_ms as f64
                    - f64::from(read.timer_ms) * f64::from(span_ms) / f64::from(lap_time_ms)
            })
            .collect();
        let lo = starts.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = starts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut best_mask: Option<Vec<bool>> = None;
        let mut best_count: i32 = -1;
        let mut best_spread = f64::MAX;
        let mut center = lo;
        while center <= hi {
            let mask: Vec<bool> = starts
                .iter()
                .map(|start| (start - center).abs() <= tolerance_ms)
                .collect();
            let count = mask.iter().filter(|value| **value).count() as i32;
            let mut spread = f64::MAX;
            if count > 0 {
                let mut min_s = f64::MAX;
                let mut max_s = f64::NEG_INFINITY;
                for (index, included) in mask.iter().enumerate() {
                    if *included {
                        min_s = min_s.min(starts[index]);
                        max_s = max_s.max(starts[index]);
                    }
                }
                spread = max_s - min_s;
            }
            if count > best_count || (count == best_count && spread < best_spread) {
                best_count = count;
                best_spread = spread;
                best_mask = Some(mask);
            }
            center += step_ms;
        }
        let mask = best_mask?;
        if best_count < 3 {
            return None;
        }
        let mut in_starts: Vec<f64> = starts
            .iter()
            .enumerate()
            .filter(|(index, _)| mask[*index])
            .map(|(_, value)| *value)
            .collect();
        in_starts.sort_by(|left, right| left.partial_cmp(right).unwrap());
        let k = if in_starts.len() >= 5 {
            (in_starts.len() / 10).max(1)
        } else {
            0
        };
        let trimmed = &in_starts[k..in_starts.len() - k];
        let start = trimmed.iter().sum::<f64>() / trimmed.len() as f64;
        let mut sse = 0.0;
        let mut n = 0usize;
        for (index, read) in list.iter().enumerate() {
            if !mask[index] {
                continue;
            }
            let predicted = (read.clip_ms as f64 - start) * ratio;
            let error = f64::from(read.timer_ms) - predicted;
            sse += error * error;
            n += 1;
        }
        let rms = if n > 0 {
            (sse / n as f64).sqrt()
        } else {
            f64::MAX
        };
        Some(HudVote {
            start_ms: round_half_up(start),
            inliers: best_count as usize,
            total: list.len(),
            rms_ms: rms,
            slope: ratio,
        })
    }
}

pub fn probe_positions(clip_duration_ms: i64, span_ms: i32, count: usize) -> Vec<i64> {
    if count == 0 {
        return Vec::new();
    }
    let lap_start = (clip_duration_ms - i64::from(span_ms)).max(0);
    let lap_end = clip_duration_ms.min(lap_start + i64::from(span_ms));
    let strata = 4usize.min(count);
    let stratum_ms = (lap_end - lap_start) as f64 / strata as f64;
    let slots = count.div_ceil(strata);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let stratum = index * strata / count;
        let within = index % slots.max(1);
        let fraction = if slots <= 1 {
            0.5
        } else {
            0.1 + 0.8 * within as f64 / (slots - 1) as f64
        };
        let ms = lap_start as f64 + (stratum as f64 + fraction) * stratum_ms;
        let upper = (clip_duration_ms - 1).max(0);
        out.push(round_half_up(ms).clamp(0, upper));
    }
    out
}

fn round_half_up(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}
