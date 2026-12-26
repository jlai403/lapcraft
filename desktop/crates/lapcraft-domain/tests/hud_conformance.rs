use std::path::Path;

use lapcraft_domain::hud::{
    CELL_H, CELL_W, HudGlyphs, HudRead, HudSync, TIMER_CELLS, calibrate, cell_blocks, format_timer,
    gray_from_rgba, hole_count, prepare, read, read_near,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct ConfFrame {
    file: String,
    #[serde(rename = "bandW")]
    band_w: i32,
    #[serde(rename = "bandH")]
    band_h: i32,
    ink: i32,
    #[serde(rename = "box")]
    bounds: Option<Vec<i32>>,
    #[serde(rename = "cellCount")]
    cell_count: Option<i32>,
    cells: Vec<Vec<i32>>,
    blocks: Vec<Vec<f32>>,
    place: Vec<Vec<i32>>,
    aspects: Vec<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameFixture {
    file: String,
    clip_ms: i64,
    timer_ms: i32,
    lap_time_ms: i32,
    span_ms: i32,
    lead_in_ms: i64,
}

fn glyphs() -> HudGlyphs {
    let bytes = lapcraft_conformance::fixture_bytes("hud/atlas").unwrap();
    HudGlyphs::from_bytes(&bytes).unwrap()
}

fn json_fixture<T: for<'de> Deserialize<'de>>(id: &str) -> T {
    let bytes = lapcraft_conformance::fixture_bytes(id).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn load_gray(folder: &str, file: &str) -> (Vec<i32>, i32, i32) {
    let path = Path::new(lapcraft_conformance::conformance_root())
        .join(folder)
        .join(file);
    let image = image::open(&path).unwrap().to_rgba8();
    let width = image.width() as i32;
    let height = image.height() as i32;
    let gray = gray_from_rgba(image.as_raw(), width, height);
    (gray, width, height)
}

#[test]
fn atlas_loads_the_ported_templates() {
    let glyphs = glyphs();
    assert_eq!(glyphs.cell_width(), CELL_W);
    assert_eq!(glyphs.cell_height(), CELL_H);
    assert!(glyphs.class_count() >= 12);
    for ch in "0123456789:.".chars() {
        assert!(glyphs.index_of(ch).is_some(), "missing glyph {ch}");
    }
}

#[test]
fn format_timer_pads_fields() {
    assert_eq!(format_timer(0), "0:00.000");
    assert_eq!(format_timer(95_842), "1:35.842");
    assert_eq!(format_timer(12_345), "0:12.345");
    assert_eq!(format_timer(659_999), "10:59.999");
}

#[test]
fn hole_count_separates_0_8_and_open_digits() {
    let w = CELL_W as usize;
    let h = CELL_H as usize;
    let ring = |holes: usize| {
        let mut img = vec![0.0f32; w * h];
        for y in 8..40 {
            for x in 8..32 {
                let edge = x == 8 || x == 31 || y == 8 || y == 39;
                if edge {
                    img[y * w + x] = 1.0;
                }
            }
        }
        if holes >= 2 {
            for y in 9..=38 {
                img[y * w + 20] = 1.0;
            }
        }
        img
    };
    assert_eq!(hole_count(&ring(1), CELL_W, CELL_H, 0.3), 1);
    assert_eq!(hole_count(&ring(2), CELL_W, CELL_H, 0.3), 2);
    assert_eq!(hole_count(&vec![0.0; w * h], CELL_W, CELL_H, 0.3), 0);
}

#[test]
fn matches_the_harness_preprocessing() {
    let frames: Vec<ConfFrame> = json_fixture("hud/conformance");
    assert!(!frames.is_empty());
    let mut worst_box = 0i32;
    let mut worst_ink = 0.0f32;
    let mut worst_block = 0.0f32;
    let mut worst_mean = 0.0f32;
    let mut worst_aspect = 0.0f32;
    for case in frames {
        let (gray, width, height) = load_gray("hud", &case.file);
        let prep = prepare(&gray, width, height, None, None)
            .unwrap_or_else(|| panic!("could not prepare {}", case.file));
        assert_eq!(prep.band_width, case.band_w, "{} band width", case.file);
        assert_eq!(prep.band_height, case.band_h, "{} band height", case.file);
        let ink_delta = (prep.band_ink - case.ink).abs();
        worst_ink = worst_ink.max(ink_delta as f32 / case.ink.max(1) as f32);
        assert!(
            ink_delta <= 40.max(case.ink * 4 / 100),
            "{} ink {} vs {}",
            case.file,
            prep.band_ink,
            case.ink
        );
        let reference = case.bounds.as_ref().expect("fixture box");
        let bounds = prep.bounds;
        let box_delta = (bounds.x0 - reference[0])
            .abs()
            .max((bounds.y0 - reference[1]).abs())
            .max((bounds.x1 - reference[2]).abs())
            .max((bounds.y1 - reference[3]).abs());
        worst_box = worst_box.max(box_delta);
        assert!(
            box_delta <= 2,
            "{} box {:?} vs {:?}",
            case.file,
            bounds,
            reference
        );
        assert_eq!(
            case.cell_count,
            Some(prep.cell_count as i32),
            "{} cell count",
            case.file
        );
        assert_eq!(
            prep.cells.len(),
            case.cells.len(),
            "{} timer cells",
            case.file
        );
        for (j, expected) in case.cells.iter().enumerate() {
            let got = prep.cells[j];
            let delta = (got.x0 - expected[0])
                .abs()
                .max((got.y0 - expected[1]).abs())
                .max((got.x1 - expected[2]).abs())
                .max((got.y1 - expected[3]).abs());
            worst_box = worst_box.max(delta);
            assert!(delta <= 2, "{} cell {j} {got:?} vs {expected:?}", case.file);
            let aspect_delta = (prep.cell_aspects[j] - case.aspects[j]).abs();
            worst_aspect = worst_aspect.max(aspect_delta);
            assert!(
                aspect_delta <= 0.15,
                "{} cell {j} aspect {} vs {}",
                case.file,
                prep.cell_aspects[j],
                case.aspects[j]
            );
            if j != 0 && j != 2 && j != 3 {
                continue;
            }
            let placement = prep.placements[j];
            let values = [
                placement.min_x,
                placement.min_y,
                placement.max_x,
                placement.max_y,
                placement.nw,
                placement.nh,
                placement.ox,
                placement.oy,
            ];
            for (index, value) in values.iter().enumerate() {
                let difference = (*value - case.place[j][index]).abs();
                worst_box = worst_box.max(difference);
                assert!(
                    difference <= 2,
                    "{} cell {j} placement {values:?} vs {:?}",
                    case.file,
                    case.place[j]
                );
            }
            let blocks = cell_blocks(&prep.cell_imgs[j], 8, CELL_W, CELL_H);
            assert_eq!(blocks.len(), 64);
            assert_eq!(blocks.len(), case.blocks[j].len());
            let mut sum = 0.0f32;
            for (index, block) in blocks.iter().enumerate() {
                let block_delta = (*block - case.blocks[j][index]).abs();
                worst_block = worst_block.max(block_delta);
                sum += block_delta;
                assert!(
                    block_delta <= 0.18,
                    "{} cell {j} block {index} {block} vs {}",
                    case.file,
                    case.blocks[j][index]
                );
            }
            let mean = sum / blocks.len() as f32;
            worst_mean = worst_mean.max(mean);
            assert!(
                mean <= 0.05,
                "{} cell {j} mean block delta {mean}",
                case.file
            );
        }
    }
    println!(
        "conformance worst: box={worst_box}px ink={worst_ink:.3} block={worst_block:.3} mean={worst_mean:.4} aspect={worst_aspect:.3}"
    );
}

#[test]
fn calibrates_slots_and_reads_with_them() {
    let glyphs = glyphs();
    let fixtures: Vec<FrameFixture> = json_fixture("hud/frames");
    assert!(!fixtures.is_empty());
    let fixture = &fixtures[0];
    let (gray, width, height) = load_gray("hud", &fixture.file);
    let calibration = calibrate(&gray, width, height).expect("could not calibrate");
    assert_eq!(TIMER_CELLS, calibration.slots.len());
    let prep = prepare(
        &gray,
        width,
        height,
        Some(calibration.bounds),
        Some(&calibration.slots),
    )
    .expect("could not prepare with slots");
    assert_eq!(TIMER_CELLS, prep.cell_imgs.len());
    let found = read(
        &prep,
        &glyphs,
        fixture.lap_time_ms,
        fixture.span_ms,
        fixture.clip_ms,
        1_200,
        500,
    );
    assert!(found.is_some(), "could not read with calibrated slots");
}

#[test]
fn read_near_recovers_the_exact_timer() {
    let glyphs = glyphs();
    let fixtures: Vec<FrameFixture> = json_fixture("hud/frames");
    let fixture = &fixtures[0];
    let (gray, width, height) = load_gray("hud", &fixture.file);
    let prep = prepare(&gray, width, height, None, None).expect("could not prepare");
    let found = read_near(&prep, &glyphs, fixture.timer_ms, 30).expect("could not verify");
    assert!(
        (found.timer_ms - fixture.timer_ms).abs() <= 40,
        "narrow read {} vs {}",
        found.timer_ms,
        fixture.timer_ms
    );
}

#[test]
fn reads_clean_1080p_frames_and_recovers_the_start() {
    let glyphs = glyphs();
    let fixtures: Vec<FrameFixture> = json_fixture("hud1080/frames");
    assert!(fixtures.len() >= 8);
    let mut calibration = None;
    for fixture in &fixtures {
        let (gray, width, height) = load_gray("hud1080", &fixture.file);
        calibration = calibrate(&gray, width, height);
        if calibration.is_some() {
            break;
        }
    }
    let calibration = calibration.expect("could not calibrate any 1080p frame");
    let mut reads = Vec::new();
    for fixture in &fixtures {
        let (gray, width, height) = load_gray("hud1080", &fixture.file);
        let prep = prepare(
            &gray,
            width,
            height,
            Some(calibration.bounds),
            Some(&calibration.slots),
        )
        .unwrap_or_else(|| panic!("could not prepare {}", fixture.file));
        let found = read(
            &prep,
            &glyphs,
            fixture.lap_time_ms,
            fixture.span_ms,
            fixture.clip_ms,
            2_000,
            500,
        )
        .unwrap_or_else(|| panic!("could not read {}", fixture.file));
        assert!(
            (found.timer_ms - fixture.timer_ms).abs() <= 15,
            "{}: {} vs {}",
            fixture.file,
            found.timer_ms,
            fixture.timer_ms
        );
        reads.push(HudRead {
            clip_ms: fixture.clip_ms,
            timer_ms: found.timer_ms,
            margin: found.margin,
            score: found.score,
        });
    }
    let vote = HudSync::vote(
        &reads,
        fixtures[0].lap_time_ms,
        fixtures[0].span_ms,
        40.0,
        5.0,
        -1_000.0,
        Some(2_000.0),
        None,
        true,
    )
    .expect("vote failed on 1080p");
    let error = (vote.start_ms - fixtures[0].lead_in_ms).abs();
    assert!(
        error <= 25,
        "start {} vs {} ({error} ms)",
        vote.start_ms,
        fixtures[0].lead_in_ms
    );
}

#[test]
fn a_calibrated_box_maps_back_inside_the_timer_band() {
    let (gray, width, height) = load_gray("hud1080", "frame1080_15232.jpg");
    let calibration = calibrate(&gray, width, height).expect("fixture did not calibrate");
    let rect = lapcraft_domain::hud::frame_rect(calibration.bounds, width, height);
    let band_x0 = (width as f32 * 0.36) as i32;
    let band_x1 = (width as f32 * 0.64) as i32;
    let band_y0 = (height as f32 * 0.16) as i32;
    let band_y1 = (height as f32 * 0.32) as i32;
    assert!(rect.x0 >= band_x0 && rect.x1 <= band_x1);
    assert!(rect.y0 >= band_y0 && rect.y1 <= band_y1);
    let w = rect.x1 - rect.x0 + 1;
    let h = rect.y1 - rect.y0 + 1;
    assert!((100..=400).contains(&w), "crop width {w}");
    assert!((12..=80).contains(&h), "crop height {h}");
}

#[test]
fn reads_real_frames_and_recovers_the_lap_start() {
    let glyphs = glyphs();
    let fixtures: Vec<FrameFixture> = json_fixture("hud/frames");
    assert!(!fixtures.is_empty());
    let mut reads = Vec::new();
    let mut raw = Vec::new();
    for fixture in &fixtures {
        let (gray, width, height) = load_gray("hud", &fixture.file);
        let prep = prepare(&gray, width, height, None, None)
            .unwrap_or_else(|| panic!("could not find the timer in {}", fixture.file));
        let found = read(
            &prep,
            &glyphs,
            fixture.lap_time_ms,
            fixture.span_ms,
            fixture.clip_ms,
            1_200,
            500,
        )
        .unwrap_or_else(|| panic!("could not read {}", fixture.file));
        raw.push((found.timer_ms, fixture.timer_ms));
        reads.push(HudRead {
            clip_ms: fixture.clip_ms,
            timer_ms: found.timer_ms,
            margin: found.margin,
            score: found.score,
        });
    }
    let close = raw
        .iter()
        .filter(|(found, truth)| (found - truth).abs() <= 50)
        .count();
    assert!(
        close >= 4,
        "only {close} of {} frames read within 3 frames",
        raw.len()
    );
    let vote = HudSync::vote(
        &reads,
        fixtures[0].lap_time_ms,
        fixtures[0].span_ms,
        40.0,
        5.0,
        -1_000.0,
        None,
        None,
        true,
    )
    .expect("vote failed");
    let error = (vote.start_ms - fixtures[0].lead_in_ms).abs();
    assert!(
        error <= 40,
        "start {} vs {} ({error} ms)",
        vote.start_ms,
        fixtures[0].lead_in_ms
    );
}

#[derive(Deserialize)]
struct HudSyncFixture {
    implied_start: Vec<ImpliedCase>,
    keyframe_probes: Vec<ProbeCase>,
    fit: Vec<FitCase>,
    vote: Vec<VoteCase>,
}

#[derive(Deserialize)]
struct ImpliedCase {
    clip_ms: i64,
    timer_ms: i32,
    lap_time_ms: i32,
    span_ms: i32,
    expected: i64,
}

#[derive(Deserialize)]
struct ProbeCase {
    positions: Vec<i64>,
    keyframes: Vec<i64>,
    lap_start_ms: i64,
    lap_end_ms: i64,
    min_probes: usize,
    expected: Vec<i64>,
}

#[derive(Deserialize)]
struct FitCase {
    reads: Vec<ReadFixture>,
    lap_time_ms: i32,
    span_ms: i32,
    frame_ms: f64,
    expected: Option<FitExpected>,
}

#[derive(Debug, Deserialize)]
struct FitExpected {
    start_ms: i64,
    slope: f64,
    rms_residual_ms: f64,
}

#[derive(Deserialize)]
struct VoteCase {
    reads: Vec<ReadFixture>,
    lap_time_ms: i32,
    span_ms: i32,
    tolerance_ms: f64,
    step_ms: f64,
    start_min_ms: f64,
    start_max_ms: Option<f64>,
    min_margin: Option<f32>,
    drop_stalled: bool,
    expected: Option<VoteExpected>,
}

#[derive(Debug, Deserialize)]
struct VoteExpected {
    start_ms: i64,
    inliers: usize,
    total: usize,
    rms_ms: f64,
    slope: f64,
}

#[derive(Deserialize)]
struct ReadFixture {
    clip_ms: i64,
    timer_ms: i32,
    margin: f32,
    score: f32,
}

fn read_from(fixtures: &[ReadFixture]) -> Vec<HudRead> {
    fixtures
        .iter()
        .map(|fixture| HudRead {
            clip_ms: fixture.clip_ms,
            timer_ms: fixture.timer_ms,
            margin: fixture.margin,
            score: fixture.score,
        })
        .collect()
}

#[test]
fn hud_sync_matches_android_fixtures() {
    let fixtures: HudSyncFixture = json_fixture("replay/hud-sync");
    assert!(!fixtures.implied_start.is_empty());
    for case in fixtures.implied_start {
        let read = HudRead::new(case.clip_ms, case.timer_ms);
        assert_eq!(
            HudSync::implied_start_ms(read, case.lap_time_ms, case.span_ms),
            case.expected
        );
    }
    assert!(!fixtures.keyframe_probes.is_empty());
    for case in fixtures.keyframe_probes {
        let probes = HudSync::keyframe_probes(
            &case.positions,
            &case.keyframes,
            case.lap_start_ms,
            case.lap_end_ms,
            case.min_probes,
        );
        assert_eq!(probes, case.expected);
    }
    assert!(!fixtures.fit.is_empty());
    for case in fixtures.fit {
        let reads = read_from(&case.reads);
        let fit = HudSync::fit(&reads, case.lap_time_ms, case.span_ms, case.frame_ms);
        match (&case.expected, fit) {
            (None, None) => {}
            (Some(expected), Some(fit)) => {
                assert_eq!(fit.start_ms, expected.start_ms);
                assert!((fit.slope - expected.slope).abs() < 0.000001);
                assert!((fit.rms_residual_ms - expected.rms_residual_ms).abs() < 0.000001);
            }
            (expected, fit) => panic!("fit mismatch: expected {expected:?}, got {fit:?}"),
        }
    }
    assert!(!fixtures.vote.is_empty());
    for case in fixtures.vote {
        let reads = read_from(&case.reads);
        let vote = HudSync::vote(
            &reads,
            case.lap_time_ms,
            case.span_ms,
            case.tolerance_ms,
            case.step_ms,
            case.start_min_ms,
            case.start_max_ms,
            case.min_margin,
            case.drop_stalled,
        );
        match (&case.expected, vote) {
            (None, None) => {}
            (Some(expected), Some(vote)) => {
                assert_eq!(vote.start_ms, expected.start_ms);
                assert_eq!(vote.inliers, expected.inliers);
                assert_eq!(vote.total, expected.total);
                assert!((vote.rms_ms - expected.rms_ms).abs() < 0.000001);
                assert!((vote.slope - expected.slope).abs() < 0.000001);
            }
            (expected, vote) => panic!("vote mismatch: expected {expected:?}, got {vote:?}"),
        }
    }
}

#[test]
fn probe_positions_cover_the_lap_in_four_strata() {
    let positions = lapcraft_domain::hud::probe_positions(80_000, 79_000, 20);
    assert_eq!(positions.len(), 20);
    let mut sorted = positions.clone();
    sorted.sort_unstable();
    assert_eq!(positions, sorted);
    assert!(positions[0] >= 1_000);
    assert!(*positions.last().unwrap() < 80_000);
    let lap_start = 1_000i64;
    let quarter = 79_000.0 / 4.0;
    let mut counts = [0i32; 4];
    for position in positions {
        let index = (((position - lap_start) as f64) / quarter).floor() as usize;
        counts[index.min(3)] += 1;
    }
    assert_eq!(counts, [5, 5, 5, 5]);
    let clamped = lapcraft_domain::hud::probe_positions(50_000, 60_000, 8);
    assert_eq!(clamped.len(), 8);
    assert!(clamped.iter().all(|value| (0..50_000).contains(value)));
    let middle = lapcraft_domain::hud::probe_positions(80_000, 79_000, 1);
    assert_eq!(middle.len(), 1);
    assert!((middle[0] - (1_000 + 79_000 / 2)).abs() <= 1);
}
