use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use lapcraft_playback::{PlaybackEngine, PlaybackOptions, PlaybackTick};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lapcraft-media/tests/fixtures")
        .join(name)
}

fn clip() -> PathBuf {
    fixture("color_bars_320x180_30fps.mp4")
}

fn wait_for(
    engine: &mut PlaybackEngine,
    timeout: Duration,
    mut ready: impl FnMut(&PlaybackEngine, &PlaybackTick) -> bool,
) -> PlaybackTick {
    let deadline = Instant::now() + timeout;
    loop {
        let tick = engine.tick(Instant::now());
        if ready(engine, &tick) {
            return tick;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for playback error={:?} position={:?}",
            engine.error(),
            engine.position()
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn opens_and_presents_the_first_frame_at_the_start_bound() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            start: Duration::from_millis(500),
            end: Some(Duration::from_millis(1500)),
            audio: false,
            speed: 1.0,
            looping: false,
        },
    )
    .unwrap();
    assert!(!engine.is_playing());
    assert_eq!(
        engine.bounds(),
        (Duration::from_millis(500), Duration::from_millis(1500))
    );
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    let frame = tick.frame.unwrap();
    assert_eq!((frame.width, frame.height), (320, 180));
    assert_eq!(frame.data.len(), 320 * 180 * 4);
    assert!(frame.timestamp >= Duration::from_millis(500));
    assert!(frame.timestamp <= Duration::from_millis(535));
}

#[test]
fn play_advances_clock_and_frame_then_pause_holds() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            audio: false,
            ..Default::default()
        },
    )
    .unwrap();
    wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    engine.play();
    assert!(engine.is_playing());
    let started = Instant::now();
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame
            .as_ref()
            .is_some_and(|frame| frame.timestamp >= Duration::from_millis(180))
    });
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(150));
    assert!(tick.position >= Duration::from_millis(180));
    let frame = tick.frame.unwrap();
    assert!(frame.timestamp >= Duration::from_millis(180));
    engine.pause();
    let paused_at = engine.position();
    thread::sleep(Duration::from_millis(80));
    engine.tick(Instant::now());
    assert!((engine.position().as_secs_f64() - paused_at.as_secs_f64()).abs() < 0.002);
    assert!(!engine.is_playing());
}

#[test]
fn seek_is_latest_wins_and_exact_frames_step_forward_and_back() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            audio: false,
            ..Default::default()
        },
    )
    .unwrap();
    wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    engine.seek(Duration::from_millis(1200));
    engine.seek(Duration::from_millis(200));
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame
            .as_ref()
            .is_some_and(|frame| frame.timestamp < Duration::from_millis(300))
    });
    let frame = tick.frame.unwrap();
    let initial = frame.timestamp;
    assert!(initial >= Duration::from_millis(200));
    assert!(initial <= Duration::from_millis(235));

    engine.step_frame(1);
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame
            .as_ref()
            .is_some_and(|frame| frame.timestamp > initial)
    });
    let forward = tick.frame.unwrap().timestamp;
    let advance = forward.saturating_sub(initial);
    assert!(advance >= Duration::from_millis(20) && advance <= Duration::from_millis(60));

    engine.step_frame(-1);
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame
            .as_ref()
            .is_some_and(|frame| frame.timestamp < forward)
    });
    let back = tick.frame.unwrap().timestamp;
    assert!(back.abs_diff(initial) <= Duration::from_millis(2));
}

#[test]
fn non_looping_playback_stops_at_the_end_bound() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            start: Duration::from_millis(100),
            end: Some(Duration::from_millis(350)),
            audio: false,
            speed: 1.0,
            looping: false,
        },
    )
    .unwrap();
    wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    engine.play();
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| tick.ended);
    assert!(!engine.is_playing());
    assert_eq!(tick.position, Duration::from_millis(350));
    assert!(!tick.looped);
}

#[test]
fn looping_returns_to_the_start_bound() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            start: Duration::from_millis(100),
            end: Some(Duration::from_millis(300)),
            audio: false,
            speed: 1.0,
            looping: true,
        },
    )
    .unwrap();
    wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    engine.play();
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| tick.looped);
    assert!(engine.is_playing());
    assert_eq!(tick.position, Duration::from_millis(100));
    let tick = wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    let frame = tick.frame.unwrap();
    assert!(frame.timestamp >= Duration::from_millis(100));
    assert!(frame.timestamp <= Duration::from_millis(150));
}

#[test]
fn speed_changes_advance_the_clock_faster() {
    let mut engine = PlaybackEngine::open(
        &clip(),
        PlaybackOptions {
            audio: false,
            speed: 2.0,
            ..Default::default()
        },
    )
    .unwrap();
    wait_for(&mut engine, Duration::from_secs(2), |_, tick| {
        tick.frame.is_some()
    });
    engine.play();
    let started = Instant::now();
    let position = engine.position_at(started + Duration::from_millis(100));
    assert!(
        position >= Duration::from_millis(150) && position <= Duration::from_millis(350),
        "position={position:?}"
    );
    assert_eq!(engine.speed(), 2.0);
}

#[test]
fn missing_audio_track_is_silent_without_error() {
    let engine = PlaybackEngine::open(
        &fixture("solid_red_16x16_30fps.mp4"),
        PlaybackOptions {
            audio: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!engine.has_audio());
    assert!(engine.audio_error().is_none());
    assert!(engine.error().is_none());
}
