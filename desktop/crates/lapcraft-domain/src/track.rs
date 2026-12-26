use std::collections::HashMap;

use crate::model::Sample;

pub const MIN_SAMPLES: usize = 60;
pub const MAX_STEP_M: f64 = 200.0;
pub const LENGTH_TOLERANCE: f64 = 0.04;
pub const CENTRE_TOLERANCE_M: f64 = 120.0;
pub const EXTENT_TOLERANCE: f64 = 0.20;
pub const PATH_CELL_M: f64 = 20.0;
pub const COVERAGE_RADIUS_M: f64 = 25.0;
pub const MIN_COVERAGE: f64 = 0.90;
pub const COVERAGE_MARGIN: f64 = 0.005;
pub const DIRECTION_MIN: f64 = 0.5;
pub const DIRECTION_SAMPLES: usize = 80;
pub const MAX_CANDIDATES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackPoint {
    pub x: f64,
    pub z: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackSignature {
    pub official_id: String,
    pub name: String,
    pub length_m: f64,
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
    pub path: Vec<TrackPoint>,
    pub reverse_name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackCandidate {
    pub name: String,
    pub official_id: String,
    pub coverage: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackMatch {
    pub name: Option<String>,
    pub official_id: Option<String>,
    pub candidates: Vec<TrackCandidate>,
}

impl TrackSignature {
    pub fn signature_from_samples(samples: &[Sample]) -> Option<Self> {
        if samples.len() < MIN_SAMPLES {
            return None;
        }
        let mut length = 0.0;
        let mut min_x = f64::MAX;
        let mut max_x = f64::MIN;
        let mut min_z = f64::MAX;
        let mut max_z = f64::MIN;
        let mut path = Vec::with_capacity(samples.len());
        for (index, sample) in samples.iter().enumerate() {
            let x = f64::from(sample.position_x);
            let z = f64::from(sample.position_z);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_z = min_z.min(z);
            max_z = max_z.max(z);
            if index > 0 {
                let previous = &samples[index - 1];
                let step =
                    (x - f64::from(previous.position_x)).hypot(z - f64::from(previous.position_z));
                if step <= MAX_STEP_M {
                    length += step;
                }
            }
            path.push(TrackPoint { x, z });
        }
        if length <= 0.0 {
            return None;
        }
        Some(Self {
            official_id: String::new(),
            name: String::new(),
            length_m: length,
            min_x,
            max_x,
            min_z,
            max_z,
            path,
            reverse_name: String::new(),
        })
    }

    pub fn match_against(&self, candidates: &[TrackSignature]) -> TrackMatch {
        if self.path.len() < 2 {
            return match_by_box_only(self, candidates);
        }
        let gated: Vec<&TrackSignature> = candidates
            .iter()
            .filter(|candidate| matches(self, candidate))
            .collect();
        let with_path: Vec<&TrackSignature> = gated
            .iter()
            .copied()
            .filter(|candidate| candidate.path.len() >= 8)
            .collect();
        let pool = if with_path.is_empty() {
            gated
        } else {
            with_path
        };
        let mut scored: HashMap<String, Scored> = HashMap::new();
        for candidate in pool {
            let Some(resolved) = resolve(self, candidate) else {
                continue;
            };
            let replace = scored
                .get(&resolved.name)
                .is_none_or(|previous| resolved.coverage > previous.coverage);
            if replace {
                scored.insert(resolved.name.clone(), resolved);
            }
        }
        if scored.is_empty() {
            return TrackMatch {
                name: None,
                official_id: None,
                candidates: Vec::new(),
            };
        }
        let mut ranked: Vec<Scored> = scored.into_values().collect();
        ranked.sort_by(|left, right| {
            right
                .coverage
                .partial_cmp(&left.coverage)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let offered: Vec<TrackCandidate> = ranked
            .iter()
            .filter(|entry| entry.coverage >= MIN_COVERAGE)
            .take(MAX_CANDIDATES)
            .map(|entry| TrackCandidate {
                name: entry.name.clone(),
                official_id: entry.official_id.clone(),
                coverage: entry.coverage as f32,
            })
            .collect();
        let best = &ranked[0];
        let runner_up = ranked.get(1).map_or(0.0, |entry| entry.coverage);
        let name = (best.coverage >= MIN_COVERAGE && best.coverage - runner_up >= COVERAGE_MARGIN)
            .then(|| best.name.clone());
        let official_id = name.as_ref().map(|_| best.official_id.clone());
        TrackMatch {
            name,
            official_id,
            candidates: offered,
        }
    }
}

#[derive(Clone, Debug)]
struct Scored {
    name: String,
    official_id: String,
    coverage: f64,
}

fn match_by_box_only(lap: &TrackSignature, candidates: &[TrackSignature]) -> TrackMatch {
    let gated: Vec<&TrackSignature> = candidates
        .iter()
        .filter(|candidate| matches(lap, candidate))
        .collect();
    let mut names: Vec<String> = Vec::new();
    for candidate in &gated {
        if !names.contains(&candidate.name) {
            names.push(candidate.name.clone());
        }
    }
    let offered = names
        .iter()
        .map(|name| TrackCandidate {
            name: name.clone(),
            official_id: gated
                .iter()
                .find(|candidate| &candidate.name == name)
                .map_or(String::new(), |candidate| candidate.official_id.clone()),
            coverage: 1.0,
        })
        .collect();
    let name = (names.len() == 1).then(|| names[0].clone());
    let official_id = name.as_ref().and_then(|name| {
        gated
            .iter()
            .find(|candidate| &candidate.name == name)
            .map(|candidate| candidate.official_id.clone())
    });
    TrackMatch {
        name,
        official_id,
        candidates: offered,
    }
}

fn resolve(lap: &TrackSignature, candidate: &TrackSignature) -> Option<Scored> {
    if candidate.path.is_empty() {
        return Some(Scored {
            name: candidate.name.clone(),
            official_id: candidate.official_id.clone(),
            coverage: 1.0,
        });
    }
    let direction = direction(&lap.path, &candidate.path);
    let name = if direction >= DIRECTION_MIN {
        candidate.name.clone()
    } else if direction <= -DIRECTION_MIN && !candidate.reverse_name.is_empty() {
        candidate.reverse_name.clone()
    } else {
        return None;
    };
    Some(Scored {
        name,
        official_id: candidate.official_id.clone(),
        coverage: coverage(&lap.path, &candidate.path),
    })
}

pub fn coverage(lap: &[TrackPoint], path: &[TrackPoint]) -> f64 {
    if lap.is_empty() {
        return 0.0;
    }
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (index, point) in path.iter().enumerate() {
        grid.entry(cell(*point)).or_default().push(index);
    }
    let radius_squared = COVERAGE_RADIUS_M * COVERAGE_RADIUS_M;
    let mut covered = 0usize;
    for point in lap {
        let (cx, cz) = cell(*point);
        let mut hit = false;
        'search: for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(indices) = grid.get(&(cx + dx, cz + dz)) {
                    for &index in indices {
                        if squared_distance(*point, path[index]) <= radius_squared {
                            hit = true;
                            break 'search;
                        }
                    }
                }
            }
        }
        if hit {
            covered += 1;
        }
    }
    covered as f64 / lap.len() as f64
}

pub fn direction(lap: &[TrackPoint], path: &[TrackPoint]) -> f64 {
    if lap.len() < 2 || path.len() < 8 {
        return 0.0;
    }
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (index, point) in path.iter().enumerate() {
        grid.entry(cell(*point)).or_default().push(index);
    }
    let sample_step = (lap.len() / DIRECTION_SAMPLES).max(1);
    let mut found = Vec::new();
    for point in lap.iter().step_by(sample_step) {
        let (cx, cz) = cell(*point);
        let mut nearest: Option<usize> = None;
        let mut nearest_distance = f64::MAX;
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(indices) = grid.get(&(cx + dx, cz + dz)) {
                    for &index in indices {
                        let distance = squared_distance(*point, path[index]);
                        if distance < nearest_distance {
                            nearest_distance = distance;
                            nearest = Some(index);
                        }
                    }
                }
            }
        }
        if let Some(index) = nearest {
            found.push(index);
        }
    }
    let mut forward = 0i32;
    let mut backward = 0i32;
    for pair in found.windows(2) {
        let size = path.len() as i32;
        let advance = (pair[1] as i32 - pair[0] as i32 + size) % size;
        if advance == 0 {
            continue;
        }
        if advance < size / 2 {
            forward += 1;
        } else {
            backward += 1;
        }
    }
    let tested = forward + backward;
    if tested == 0 {
        0.0
    } else {
        f64::from(forward - backward) / f64::from(tested)
    }
}

fn cell(point: TrackPoint) -> (i32, i32) {
    (
        (point.x / PATH_CELL_M) as i32,
        (point.z / PATH_CELL_M) as i32,
    )
}

fn squared_distance(a: TrackPoint, b: TrackPoint) -> f64 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    dx * dx + dz * dz
}

fn matches(lap: &TrackSignature, candidate: &TrackSignature) -> bool {
    if candidate.length_m <= 0.0 {
        return false;
    }
    if (lap.length_m - candidate.length_m).abs() / candidate.length_m > LENGTH_TOLERANCE {
        return false;
    }
    if (centre_x(lap) - centre_x(candidate)).abs() > CENTRE_TOLERANCE_M {
        return false;
    }
    if (centre_z(lap) - centre_z(candidate)).abs() > CENTRE_TOLERANCE_M {
        return false;
    }
    within_extent(extent_x(lap), extent_x(candidate))
        && within_extent(extent_z(lap), extent_z(candidate))
}

fn centre_x(signature: &TrackSignature) -> f64 {
    (signature.min_x + signature.max_x) / 2.0
}

fn centre_z(signature: &TrackSignature) -> f64 {
    (signature.min_z + signature.max_z) / 2.0
}

fn extent_x(signature: &TrackSignature) -> f64 {
    signature.max_x - signature.min_x
}

fn extent_z(signature: &TrackSignature) -> f64 {
    signature.max_z - signature.min_z
}

fn within_extent(lap: f64, candidate: f64) -> bool {
    candidate > 0.0 && (lap - candidate).abs() / candidate <= EXTENT_TOLERANCE
}
