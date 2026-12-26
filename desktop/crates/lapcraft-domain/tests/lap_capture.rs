use lapcraft_domain::{
    CaptureState, CurrentLap, LapBoundary, LapCaptureCoordinator, LapDetector, LapSampleBuffer,
    LapTimeSource, Sample,
};

fn sample(at_ms: i64, lap_count: i32, last_lap_ms: i32, packet_id: i32) -> Sample {
    let mut sample = Sample::test_sample(at_ms * 1_000_000, lap_count, packet_id);
    sample.last_lap_time_ms = last_lap_ms;
    sample
}

fn boundary(start_ms: i64, end_ms: i64) -> LapBoundary {
    LapBoundary::new(
        1,
        start_ms * 1_000_000,
        end_ms * 1_000_000,
        (end_ms - start_ms) as i32,
    )
}

#[test]
fn ignores_out_lap_and_emits_first_lap() {
    let mut detector = LapDetector::new();
    assert!(detector.on_sample(&sample(0, 0, 0, 1)).is_none());
    assert!(detector.on_sample(&sample(1_000, 1, 0, 2)).is_none());

    let mut detector = LapDetector::new();
    detector.on_sample(&sample(0, 1, 0, 1));
    let lap = detector.on_sample(&sample(90_000, 2, 90_000, 2)).unwrap();
    assert_eq!(lap.lap_number, 1);
    assert_eq!(lap.lap_time_ms, 90_000);
    assert_eq!(lap.start_nanos, 0);
    assert_eq!(lap.end_nanos, 90_000_000_000);
    assert_eq!(lap.lap_time_source, LapTimeSource::Reported);
}

#[test]
fn duplicate_packets_and_implausible_times() {
    let mut detector = LapDetector::new();
    detector.on_sample(&sample(0, 1, 0, 10));
    detector.on_sample(&sample(1_000, 1, 0, 10));
    assert_eq!(
        detector
            .on_sample(&sample(90_000, 2, 90_000, 11))
            .unwrap()
            .lap_number,
        1
    );

    let mut detector = LapDetector::new();
    detector.on_sample(&sample(0, 1, 0, 1));
    assert!(detector.on_sample(&sample(90_000, 2, 2_000, 2)).is_none());
    assert!(detector.on_sample(&sample(20_000, 2, 90_000, 3)).is_none());
}

#[test]
fn measures_missing_lap_time_and_tracks_line_crossings() {
    let mut detector = LapDetector::new();
    detector.on_sample(&sample(0, 1, 0, 1));
    let lap = detector.on_sample(&sample(75_000, 2, 0, 2)).unwrap();
    assert_eq!(lap.lap_time_ms, 75_000);
    assert_eq!(lap.lap_time_source, LapTimeSource::Measured);

    let mut detector = LapDetector::new();
    detector.on_sample(&sample(30_000, 1, 0, 1));
    assert!(matches!(detector.current_lap(), CurrentLap::MidLap { .. }));
    detector.on_sample(&sample(90_000, 2, 60_000, 2));
    assert!(matches!(
        detector.current_lap(),
        CurrentLap::FromLine { .. }
    ));

    detector.on_sample(&sample(100_000, 1, 0, 3));
    assert!(matches!(detector.current_lap(), CurrentLap::MidLap { .. }));
}

#[test]
fn sample_buffer_window_and_trim() {
    let mut buffer = LapSampleBuffer::new();
    for index in 0..=10 {
        buffer.add(sample(index * 1_000, 1, 0, 0));
    }
    let window = buffer.samples_for(&boundary(5_000, 8_000), 2_000_000_000);
    let times: Vec<i64> = window
        .iter()
        .map(|sample| sample.time_nanos / 1_000_000)
        .collect();
    assert_eq!(times, vec![3_000, 4_000, 5_000, 6_000, 7_000, 8_000]);

    let mut ordered = LapSampleBuffer::new();
    ordered.add(sample(0, 1, 0, 0));
    ordered.add(sample(1_000, 1, 0, 0));
    assert!(ordered.covers(&boundary(1_000, 2_000)));

    let mut from_line = LapSampleBuffer::new();
    from_line.add(sample(1_000, 1, 0, 0));
    assert!(!from_line.covers(&boundary(1_000, 2_000)));

    from_line.trim_before(1_000_000_000);
    assert_eq!(from_line.samples_for(&boundary(0, 2_000), 0).len(), 1);

    let mut old = LapSampleBuffer::new();
    old.add(sample(0, 1, 0, 0));
    old.add(sample(16 * 60_000, 1, 0, 0));
    assert_eq!(old.samples_for(&boundary(0, 16 * 60_000), 0).len(), 1);
}

#[test]
fn coordinator_saves_requested_lap_only() {
    let saved = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let saved_by_sink = saved.clone();
    let mut coordinator =
        LapCaptureCoordinator::new(move |boundary: &LapBoundary, samples: &[Sample]| {
            saved_by_sink
                .borrow_mut()
                .push((boundary.clone(), samples.len()));
            "s1".to_owned()
        });
    coordinator.request_capture(1_000_000_000);
    for index in 0..=120 {
        coordinator.on_sample(sample(index * 1_000, 1, 0, 0));
    }
    coordinator.on_boundary(&boundary(1_000, 120_000));
    assert_eq!(saved.borrow().len(), 1);
    assert_eq!(
        coordinator.state(),
        &CaptureState::Saved {
            lap_id: "s1".to_owned(),
            lap_time_ms: 119_000
        }
    );

    let saved = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let saved_by_sink = saved.clone();
    let mut coordinator = LapCaptureCoordinator::new(move |_: &LapBoundary, _: &[Sample]| {
        saved_by_sink.borrow_mut().push(());
        "s2".to_owned()
    });
    coordinator.on_sample(sample(30_000, 1, 0, 0));
    coordinator.request_capture(30_000_000_000);
    coordinator.on_sample(sample(31_000, 1, 0, 0));
    coordinator.on_boundary(&boundary(30_000, 31_000));
    assert!(saved.borrow().is_empty());
    assert!(matches!(coordinator.state(), CaptureState::Rejected(_)));

    let saved = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let saved_by_sink = saved.clone();
    let mut coordinator = LapCaptureCoordinator::new(move |_: &LapBoundary, _: &[Sample]| {
        saved_by_sink.borrow_mut().push(());
        String::new()
    });
    coordinator.request_capture(999_000_000);
    coordinator.on_sample(sample(1_000, 1, 0, 0));
    coordinator.on_boundary(&boundary(1_000, 60_000));
    assert!(saved.borrow().is_empty());
    assert!(matches!(coordinator.state(), CaptureState::Rejected(_)));

    coordinator.request_capture(2_000_000_000);
    coordinator.cancel_capture();
    coordinator.on_sample(sample(2_000, 1, 0, 0));
    coordinator.on_boundary(&boundary(2_000, 3_000));
    assert!(saved.borrow().is_empty());

    coordinator.request_capture(2_000_000_000);
    coordinator.on_disconnect();
    assert_eq!(coordinator.state(), &CaptureState::Idle);
}
