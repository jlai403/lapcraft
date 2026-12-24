use lapcraft_domain::Sample;
use lapcraft_domain::clip::trim::TrimTicks;
use lapcraft_domain::clip::{
    FrameTimeline, LapClock, SyncCheck, TrimTail, check_sync, sync_trim_plan,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct ClipRules {
    lap_clock: Vec<LapClockCase>,
    trim_plan: Vec<TrimPlanCase>,
    trim_tail: Vec<TrimTailCase>,
    frame_timeline: Vec<TimelineCase>,
    trim_ticks: Vec<TicksCase>,
    sync_validator: Vec<ValidatorCase>,
}

#[derive(Deserialize)]
struct LapClockCase {
    lead_in_ms: i32,
    lap_time_ms: i32,
    span_ms: i32,
    trim_in_ms: i64,
    trim_out_ms: i64,
    end_clip_ms: i64,
    telemetry: Vec<ClockValue>,
    lap: Vec<ClockValue>,
    clip: Vec<LapValue>,
}

#[derive(Deserialize)]
struct ClockValue {
    clip_ms: i64,
    value: i32,
}

#[derive(Deserialize)]
struct LapValue {
    lap_ms: i32,
    value: i64,
}

#[derive(Deserialize)]
struct TrimPlanCase {
    lead_in_ms: i64,
    lap_time_ms: i32,
    span_ms: i32,
    source_duration_ms: i64,
    measured_end_ms: Option<i64>,
    frame_pts_us: Option<Vec<i64>>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
}

#[derive(Deserialize)]
struct TrimTailCase {
    end_us: i64,
    steps: Vec<TailStep>,
}

#[derive(Deserialize)]
struct TailStep {
    video: bool,
    time_us: i64,
    stop: bool,
}

#[derive(Deserialize)]
struct TimelineCase {
    pts_us: Vec<i64>,
    queries: Vec<TimelineQuery>,
    mid_us: Vec<i64>,
}

#[derive(Deserialize)]
struct TimelineQuery {
    us: i64,
    index_at: usize,
    frame_at: i64,
    target_minus_1: Option<i64>,
    target_0: Option<i64>,
    target_1: Option<i64>,
    target_2: Option<i64>,
}

#[derive(Deserialize)]
struct TicksCase {
    duration_ms: i64,
    width_px: f32,
    min_spacing_px: f32,
    interval_ms: i64,
    x_at: Vec<TickX>,
    time_at: Vec<TickTime>,
    snap_ms: Vec<SnapMs>,
    clamp_start: Vec<ClampStart>,
}

#[derive(Deserialize)]
struct TickX {
    ms: i64,
    x: f32,
}

#[derive(Deserialize)]
struct TickTime {
    x: f32,
    time_ms: i64,
}

#[derive(Deserialize)]
struct SnapMs {
    ms: i64,
    value: i64,
}

#[derive(Deserialize)]
struct ClampStart {
    ms: i64,
    span_ms: i64,
    value: i64,
}

#[derive(Deserialize)]
struct ValidatorCase {
    lead_in_ms: i64,
    lap_time_ms: i32,
    span_ms: i32,
    source_duration_ms: i64,
    end_track_percent: f32,
    tolerance_percent: f32,
    kind: String,
    missing_ms: Option<i64>,
    track_percent: Option<f32>,
}

fn fixture() -> ClipRules {
    let bytes = lapcraft_conformance::fixture_bytes("replay/clip-rules").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn lap_clock_matches_android_rules() {
    let rules = fixture();
    assert!(!rules.lap_clock.is_empty());
    for case in rules.lap_clock {
        let clock = LapClock::for_trimmed_lap(case.lead_in_ms, case.lap_time_ms, case.span_ms);
        assert_eq!(clock.trim_in_ms(), case.trim_in_ms);
        assert_eq!(clock.trim_out_ms(), case.trim_out_ms);
        assert_eq!(clock.end_clip_ms(), case.end_clip_ms);
        for entry in case.telemetry {
            assert_eq!(clock.telemetry_ms(entry.clip_ms), entry.value);
        }
        for entry in case.lap {
            assert_eq!(clock.lap_ms(entry.clip_ms), entry.value);
        }
        for entry in case.clip {
            assert_eq!(clock.clip_at_lap_ms(entry.lap_ms), entry.value);
        }
    }
}

#[test]
fn trim_plan_matches_android_rules() {
    let rules = fixture();
    assert!(!rules.trim_plan.is_empty());
    for case in rules.trim_plan {
        let clock = LapClock::for_lap_start(case.lead_in_ms, case.lap_time_ms, case.span_ms);
        let frames = case
            .frame_pts_us
            .as_deref()
            .map(|pts| FrameTimeline::of(pts).unwrap());
        let plan = sync_trim_plan(
            clock,
            case.source_duration_ms,
            frames.as_ref(),
            case.measured_end_ms,
        );
        assert_eq!(plan.map(|range| range.start_ms), case.start_ms);
        assert_eq!(plan.map(|range| range.end_ms), case.end_ms);
    }
}

#[test]
fn trim_tail_guards_b_frames_like_android() {
    let rules = fixture();
    for case in rules.trim_tail {
        let mut tail = TrimTail::new(case.end_us);
        for step in case.steps {
            assert_eq!(tail.on_sample(step.video, step.time_us), step.stop);
        }
    }
}

#[test]
fn frame_timeline_matches_android_rules() {
    let rules = fixture();
    for case in rules.frame_timeline {
        let timeline = FrameTimeline::of(&case.pts_us).unwrap();
        for (fixture_index, expected) in case.mid_us.iter().enumerate() {
            let raw = fixture_index as i64 - 1;
            let index = raw.clamp(0, timeline.size() as i64 - 1) as usize;
            assert_eq!(timeline.mid_us(index), *expected);
        }
        for query in case.queries {
            assert_eq!(timeline.index_at(query.us), query.index_at);
            assert_eq!(timeline.frame_at(query.us), query.frame_at);
            assert_eq!(timeline.target_us(query.us, -1), query.target_minus_1);
            assert_eq!(timeline.target_us(query.us, 0), query.target_0);
            assert_eq!(timeline.target_us(query.us, 1), query.target_1);
            assert_eq!(timeline.target_us(query.us, 2), query.target_2);
        }
    }
}

#[test]
fn trim_ticks_match_android_rules() {
    let rules = fixture();
    for case in rules.trim_ticks {
        assert_eq!(
            TrimTicks::interval_ms(case.duration_ms, case.width_px, case.min_spacing_px),
            case.interval_ms
        );
        for entry in case.x_at {
            let value = TrimTicks::x_at(entry.ms, case.duration_ms, case.width_px);
            assert!((value - entry.x).abs() <= 0.001, "{value} vs {}", entry.x);
        }
        for entry in case.time_at {
            assert_eq!(
                TrimTicks::time_at(entry.x, case.duration_ms, case.width_px),
                entry.time_ms
            );
        }
        let frames = FrameTimeline::of(&[0, 16_683, 33_366, 50_049, 66_732, 83_415, 100_098]);
        for entry in case.snap_ms {
            assert_eq!(TrimTicks::snap_ms(entry.ms, frames.as_ref()), entry.value);
        }
        for entry in case.clamp_start {
            assert_eq!(
                TrimTicks::clamp_start_ms(entry.ms, entry.span_ms, case.duration_ms),
                entry.value
            );
        }
    }
}

#[test]
fn sync_validator_matches_android_rules() {
    let rules = fixture();
    for case in rules.sync_validator {
        let clock = LapClock::for_lap_start(case.lead_in_ms, case.lap_time_ms, case.span_ms);
        let check = check_sync(
            clock,
            case.source_duration_ms,
            case.end_track_percent,
            case.tolerance_percent,
        );
        match case.kind.as_str() {
            "ok" => assert_eq!(check, SyncCheck::Ok),
            "start_after_line" => assert_eq!(
                check,
                SyncCheck::StartAfterLine {
                    missing_ms: case.missing_ms.unwrap()
                }
            ),
            "end_before_line" => assert_eq!(
                check,
                SyncCheck::EndBeforeLine {
                    missing_ms: case.missing_ms.unwrap()
                }
            ),
            "clip_too_short" => assert_eq!(
                check,
                SyncCheck::ClipTooShort {
                    missing_ms: case.missing_ms.unwrap()
                }
            ),
            "end_not_at_line" => match check {
                SyncCheck::EndNotAtLine { track_percent } => {
                    assert!((track_percent - case.track_percent.unwrap()).abs() < 0.001)
                }
                other => panic!("unexpected check {other:?}"),
            },
            other => panic!("unknown check kind {other}"),
        }
    }
}

#[test]
fn track_progress_matches_android_round_trip() {
    let samples = straight_samples();
    let start = 0;
    let table = lapcraft_domain::clip::TrackProgress::table(&samples, start).unwrap();
    assert!((table.percent_at(0) - 0.0).abs() < 0.001);
    assert!((table.percent_at(500) - 50.0).abs() < 0.001);
    assert!((table.percent_at(1_000) - 100.0).abs() < 0.001);
    let mid = table.time_at_percent(50.0, 1_000);
    assert!((mid - 500).abs() <= 2);
    assert!(
        (lapcraft_domain::clip::TrackProgress::percent_at(&samples, start, 250) - 25.0).abs()
            < 0.001
    );
}

fn straight_samples() -> Vec<Sample> {
    let mut samples = Vec::new();
    for index in 0..=20 {
        let mut sample = Sample::test_sample(index * 50_000_000, 1, index as i32);
        sample.position_x = index as f32 * 10.0;
        samples.push(sample);
    }
    samples
}

#[test]
fn track_alignment_maps_reference_progress_to_primary_path() {
    let primary = straight_samples();
    let mut reference = Vec::new();
    for index in 0..=10 {
        let mut sample = Sample::test_sample(index * 200_000_000, 1, index as i32);
        sample.position_x = index as f32 * 20.0;
        reference.push(sample);
    }
    let alignment = lapcraft_domain::clip::TrackProgress::align(&primary, &reference, 0).unwrap();
    assert!((alignment.axis_percent_of_sample(0) - 0.0).abs() < 0.001);
    assert!((alignment.axis_percent_of_sample(10) - 100.0).abs() < 0.001);
    let mid = alignment.reference_time_at(50.0, 2_000);
    assert!((mid - 1_000).abs() <= 25);
    assert_eq!(alignment.reference_time_at(0.0, 2_000), 0);
    assert_eq!(alignment.reference_time_at(100.0, 2_000), 2_000);
}

#[test]
fn track_alignment_rejects_a_broken_primary_path() {
    let mut primary = straight_samples();
    primary[10].position_x += 500.0;
    let reference = straight_samples();
    assert!(lapcraft_domain::clip::TrackProgress::align(&primary, &reference, 0).is_none());
}

fn positioned_sample(x: f64, z: f64, time_ms: i64) -> Sample {
    let mut sample = Sample::test_sample(time_ms * 1_000_000, 1, 0);
    sample.position_x = x as f32;
    sample.position_z = z as f32;
    sample
}

fn lap_along(points: &[(f64, f64)], step_m: f64) -> Vec<Sample> {
    let lengths: Vec<f64> = points
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
        .collect();
    let total: f64 = lengths.iter().sum();
    let mut out = vec![positioned_sample(points[0].0, points[0].1, 0)];
    let mut next = step_m;
    while next <= total {
        let mut segment = 0;
        let mut base = 0.0;
        while base + lengths[segment] < next {
            base += lengths[segment];
            segment += 1;
        }
        let t = (next - base) / lengths[segment];
        let start = points[segment];
        let end = points[segment + 1];
        out.push(positioned_sample(
            start.0 + (end.0 - start.0) * t,
            start.1 + (end.1 - start.1) * t,
            next.round() as i64,
        ));
        next += step_m;
    }
    out
}

fn straight_line(from_x: f64, to_x: f64, z: f64) -> Vec<Sample> {
    lap_along(&[(from_x, z), (to_x, z)], 1.0)
}

#[test]
fn track_alignment_lands_detours_on_place_not_own_distance() {
    let primary = straight_line(0.0, 1_000.0, 0.0);
    let detour = [
        (0.0, 0.0),
        (400.0, 0.0),
        (600.0, 200.0),
        (800.0, 0.0),
        (1_000.0, 0.0),
    ];
    let reference = lap_along(&detour, 1.0);
    let index = reference
        .iter()
        .position(|sample| sample.position_x >= 200.0)
        .unwrap();
    let aligned = lapcraft_domain::clip::TrackProgress::align(&primary, &reference, 0).unwrap();
    let axis = aligned.axis_percent_of_sample(index);
    assert!((axis - 20.0).abs() <= 1.0, "axis={axis}");
    let own = lapcraft_domain::clip::TrackProgress::percent_at(
        &reference,
        0,
        (reference[index].time_nanos / 1_000_000) as i32,
    );
    assert!((own - axis).abs() > 2.0);
    assert_eq!(
        aligned.reference_time_at(20.0, 1_166),
        (reference[index].time_nanos / 1_000_000) as i32
    );
}

#[test]
fn track_alignment_follows_crossing_tracks_monotonically() {
    let points: Vec<(f64, f64)> = (0..=1_000)
        .map(|step| {
            let t = step as f64 / 1_000.0 * 2.0 * std::f64::consts::PI;
            (100.0 * t.sin(), 100.0 * (2.0 * t).sin())
        })
        .collect();
    let lap = lap_along(&points, 1.0);
    let alignment = lapcraft_domain::clip::TrackProgress::align(&lap, &lap, 0).unwrap();
    let mut previous = 0.0f32;
    for index in 0..lap.len() {
        let actual = alignment.axis_percent_of_sample(index);
        assert!(actual >= previous, "axis went backwards at {index}");
        assert!(actual - previous < 5.0, "axis jumped at {index}");
        previous = actual;
    }
    assert!((previous - 100.0).abs() <= 0.5);
}

#[test]
fn track_alignment_handles_spin_and_teleport() {
    let primary = straight_line(0.0, 1_000.0, 0.0);
    let spin = vec![
        positioned_sample(0.0, 0.0, 0),
        positioned_sample(250.0, 0.0, 250),
        positioned_sample(500.0, 0.0, 500),
        positioned_sample(480.0, 0.0, 516),
        positioned_sample(400.0, 0.0, 532),
        positioned_sample(520.0, 0.0, 548),
        positioned_sample(750.0, 0.0, 764),
        positioned_sample(1_000.0, 0.0, 1_014),
    ];
    let alignment = lapcraft_domain::clip::TrackProgress::align(&primary, &spin, 0).unwrap();
    let mut previous = 0.0f32;
    for index in 0..spin.len() {
        let actual = alignment.axis_percent_of_sample(index);
        assert!(actual >= previous);
        previous = actual;
    }
    assert!((previous - 100.0).abs() <= 0.5);

    let teleport = vec![
        positioned_sample(0.0, 0.0, 0),
        positioned_sample(250.0, 0.0, 250),
        positioned_sample(500.0, 0.0, 500),
        positioned_sample(900.0, 0.0, 516),
        positioned_sample(1_000.0, 0.0, 616),
    ];
    let aligned = lapcraft_domain::clip::TrackProgress::align(&primary, &teleport, 0).unwrap();
    assert!((aligned.axis_percent_of_sample(1) - 25.0).abs() <= 1.0);
    assert!((aligned.axis_percent_of_sample(3) - 90.0).abs() <= 1.0);
    assert!((aligned.axis_percent_of_sample(4) - 100.0).abs() <= 0.5);
}

#[test]
fn track_alignment_rejects_stationary_and_empty_laps() {
    let primary = straight_line(0.0, 1_000.0, 0.0);
    let stationary = vec![
        positioned_sample(10.0, 10.0, 0),
        positioned_sample(10.0, 10.0, 16),
    ];
    assert!(lapcraft_domain::clip::TrackProgress::align(&stationary, &primary, 0).is_none());
    assert!(lapcraft_domain::clip::TrackProgress::align(&primary, &[], 0).is_none());
}
