use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use lapcraft_app::{
    CaptureConfig, CaptureEvent, Catalog, LibrarySort, PlaybackClock, TelemetryUiState,
    capture_save_lap, fastest_per_track, interpolate_sample, sort_summaries, start_capture,
    stats_at,
};
use lapcraft_domain::Sample;
use lapcraft_domain::lap::{LapBoundary, LapTimeSource};
use lapcraft_domain::protocol::{Gt7PacketFormat, KEY};
use lapcraft_domain::salsa20::apply_xor;
use lapcraft_formats::TyreCompound;
use lapcraft_storage::{LapStore, LapSummary};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> std::path::PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path =
        std::env::temp_dir().join(format!("lapcraft-app-{name}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn encrypted_packet(lap_count: i16, packet_id: i32, last_lap_ms: i32) -> Vec<u8> {
    let format = Gt7PacketFormat::A;
    let mut plain = vec![0u8; format.size()];
    plain[0..4].copy_from_slice(&lapcraft_domain::protocol::MAGIC.to_le_bytes());
    plain[0x4C..0x50].copy_from_slice(&42.5f32.to_le_bytes());
    plain[0x70..0x74].copy_from_slice(&packet_id.to_le_bytes());
    plain[0x74..0x76].copy_from_slice(&lap_count.to_le_bytes());
    plain[0x7C..0x80].copy_from_slice(&last_lap_ms.to_le_bytes());
    let iv1: u32 = 0x1122_3344;
    let iv2 = iv1 ^ format.xor();
    let mut nonce = [0u8; 8];
    nonce[0..4].copy_from_slice(&iv2.to_le_bytes());
    nonce[4..8].copy_from_slice(&iv1.to_le_bytes());
    let mut encrypted = apply_xor(KEY, &nonce, &plain);
    encrypted[0x40..0x44].copy_from_slice(&iv1.to_le_bytes());
    encrypted
}

fn free_udp_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

fn wait_for_state(
    handle: &lapcraft_app::CaptureHandle,
    timeout: Duration,
    predicate: impl Fn(&TelemetryUiState) -> bool,
) -> TelemetryUiState {
    let deadline = std::time::Instant::now() + timeout;
    let mut last = TelemetryUiState::default();
    while std::time::Instant::now() < deadline {
        if let Ok(event) = handle.events.recv_timeout(Duration::from_millis(50)) {
            match event {
                CaptureEvent::State(state) => {
                    last = state;
                    if predicate(&last) {
                        return last;
                    }
                }
                CaptureEvent::Error(error) => panic!("capture error: {error}"),
                _ => {}
            }
        }
    }
    panic!("timed out waiting for capture state; last: {last:?}");
}

#[test]
fn live_capture_connects_reports_packets_and_controls_capture() {
    let root = temp_root("live");
    let receive_port = free_udp_port();
    let fake_ps5 = UdpSocket::bind("127.0.0.1:0").unwrap();
    fake_ps5
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let send_port = fake_ps5.local_addr().unwrap().port();
    let catalog = Arc::new(Catalog::new());
    let config = CaptureConfig {
        receive_port,
        send_port,
        ..CaptureConfig::new("127.0.0.1".parse().unwrap(), &root, catalog)
    };
    let handle = start_capture(config).unwrap();

    let mut heartbeat = [0u8; 16];
    let (length, source) = fake_ps5.recv_from(&mut heartbeat).unwrap();
    assert_eq!(&heartbeat[..length], b"C");
    assert_eq!(source.port(), receive_port);

    let from_other = UdpSocket::bind("127.0.0.2:0").unwrap();
    from_other
        .send_to(&encrypted_packet(0, 1, 0), ("127.0.0.1", receive_port))
        .unwrap();
    let foreign = wait_for_state(&handle, Duration::from_secs(2), |state| {
        state.foreign_packets >= 1
    });
    assert!(!foreign.connected);
    assert!(!foreign.last_foreign_source.is_empty());
    assert_eq!(foreign.raw_packets, 1);

    fake_ps5
        .send_to(&encrypted_packet(1, 1, 0), ("127.0.0.1", receive_port))
        .unwrap();
    let connected = wait_for_state(&handle, Duration::from_secs(2), |state| state.connected);
    assert!(connected.accepted_packets >= 1);
    assert_eq!(connected.lap_count, 1);
    assert_eq!(connected.packet_id, 1);
    assert!(!connected.lap_start_observed);

    fake_ps5
        .send_to(&encrypted_packet(2, 2, 0), ("127.0.0.1", receive_port))
        .unwrap();
    let crossed = wait_for_state(&handle, Duration::from_secs(2), |state| {
        state.lap_start_observed
    });
    assert_eq!(crossed.lap_count, 2);
    assert!(crossed.current_lap_start_nanos.is_some());

    handle.request_capture().unwrap();
    let capturing = wait_for_state(&handle, Duration::from_secs(2), |state| {
        matches!(
            state.capture_state,
            lapcraft_domain::CaptureState::Capturing
        )
    });
    assert!(capturing.lap_start_observed);

    handle.cancel_capture().unwrap();
    wait_for_state(&handle, Duration::from_secs(2), |state| {
        state.capture_state == lapcraft_domain::CaptureState::Idle
    });
    handle.stop();
}

#[test]
fn capture_command_is_rejected_before_a_line_crossing() {
    let root = temp_root("reject");
    let receive_port = free_udp_port();
    let fake_ps5 = UdpSocket::bind("127.0.0.1:0").unwrap();
    let send_port = fake_ps5.local_addr().unwrap().port();
    let config = CaptureConfig {
        receive_port,
        send_port,
        ..CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &root,
            Arc::new(Catalog::new()),
        )
    };
    let handle = start_capture(config).unwrap();
    let mut buffer = [0u8; 16];
    fake_ps5.recv_from(&mut buffer).unwrap();
    fake_ps5
        .send_to(&encrypted_packet(1, 1, 0), ("127.0.0.1", receive_port))
        .unwrap();
    wait_for_state(&handle, Duration::from_secs(2), |state| state.connected);
    handle.request_capture().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let mut rejected = false;
    while std::time::Instant::now() < deadline && !rejected {
        if let Ok(CaptureEvent::Error(message)) =
            handle.events.recv_timeout(Duration::from_millis(100))
        {
            rejected = message.contains("Cross the start line");
        }
    }
    assert!(rejected);
    handle.stop();
}

#[test]
fn malformed_packet_increments_decode_errors() {
    let root = temp_root("malformed");
    let receive_port = free_udp_port();
    let fake_ps5 = UdpSocket::bind("127.0.0.1:0").unwrap();
    let send_port = fake_ps5.local_addr().unwrap().port();
    let config = CaptureConfig {
        receive_port,
        send_port,
        ..CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &root,
            Arc::new(Catalog::new()),
        )
    };
    let handle = start_capture(config).unwrap();
    let mut buffer = [0u8; 16];
    fake_ps5.recv_from(&mut buffer).unwrap();
    fake_ps5
        .send_to(&vec![0u8; 296], ("127.0.0.1", receive_port))
        .unwrap();
    let state = wait_for_state(&handle, Duration::from_secs(2), |state| {
        state.decode_errors >= 1
    });
    assert_eq!(state.accepted_packets, 0);
    assert!(!state.connected);
    assert_eq!(state.last_decode_failure, "296 decrypt-or-magic");
    handle.stop();
}

#[test]
fn capture_save_writes_record_and_trimmed_telemetry_window() {
    let root = temp_root("saving");
    let catalog = Arc::new(Catalog::new());
    let mut config = CaptureConfig::new("127.0.0.1".parse().unwrap(), &root, catalog);
    config.driver_psn_id = Some("  driver_1  ".to_owned());
    config.tyre = Some(TyreCompound::RacingSoft);
    config.tcs = Some(9);
    config.brake_balance = Some(-9);

    let start = 10_000_000_000i64;
    let end = start + 90_000_000_000i64;
    let mut samples = Vec::new();
    let mut too_early = Sample::test_sample(start - 3_000_000_000, 2, 1);
    too_early.car_code = 0;
    samples.push(too_early);
    let mut pre_roll = Sample::test_sample(start - 1_000_000_000, 2, 2);
    pre_roll.car_code = 0;
    samples.push(pre_roll);
    let mut inside = Sample::test_sample(start + 1_000_000_000, 2, 3);
    inside.car_code = 0;
    samples.push(inside);
    let mut post_roll = Sample::test_sample(end + 500_000_000, 2, 4);
    post_roll.car_code = 0;
    samples.push(post_roll);
    let mut too_late = Sample::test_sample(end + 2_000_000_000, 2, 5);
    too_late.car_code = 0;
    samples.push(too_late);

    let mut boundary = LapBoundary::new(1, start, end, 90_000);
    boundary.lap_time_source = LapTimeSource::Measured;
    let record = capture_save_lap(
        &config,
        "lap-test",
        "2026-11-22T10:00:00Z",
        &boundary,
        &samples,
    )
    .unwrap();
    assert_eq!(record.captured_at, "2026-11-22T10:00:00Z");
    assert_eq!(record.lap_time_ms, 90_000);
    assert_eq!(record.lap_time_source, LapTimeSource::Measured);
    assert_eq!(record.track_label, "Unknown");
    assert_eq!(record.track_id, "");
    assert_eq!(record.car_name, "Car #0");
    assert_eq!(record.driver_psn_id.as_deref(), Some("driver_1"));
    assert_eq!(record.tcs, Some(5));
    assert_eq!(record.brake_balance, Some(-5));
    assert_eq!(record.lap_count, 1);
    assert_eq!(
        (record.start_tick_nanos, record.end_tick_nanos),
        (start, end)
    );

    let store = LapStore::new(&root);
    assert_eq!(store.load("lap-test").unwrap(), record);
    let stored = store.read_samples("lap-test").unwrap();
    let times: Vec<i64> = stored.iter().map(|sample| sample.time_nanos).collect();
    assert_eq!(
        times,
        vec![
            start - 1_000_000_000,
            start + 1_000_000_000,
            end + 500_000_000
        ]
    );
    let summary = store.summaries().into_iter().next().unwrap();
    assert_eq!(summary.lap_id, "lap-test");
    assert_eq!(summary.tyre, Some(TyreCompound::RacingSoft));
    assert_eq!(summary.car_name, "Car #0");
}

#[test]
fn library_sorting_and_fastest_marker_follow_android_rules() {
    let mut first = LapSummary {
        lap_id: "a".to_owned(),
        lap_time_ms: 90_000,
        created_at: "2026-11-21T10:00:00Z".to_owned(),
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka".to_owned(),
        car_name: "Car".to_owned(),
        car_code: 1,
        has_replay: false,
        replay_pending: false,
        driver_psn_id: None,
        driver_country: None,
        event: None,
        tyre: None,
        tcs: None,
        brake_balance: None,
        video_bytes: 0,
        telemetry_bytes: 0,
        pending_bytes: 0,
        lap_count: 1,
        origin: lapcraft_formats::LapOrigin::Captured,
        published: None,
    };
    let second = LapSummary {
        lap_id: "b".to_owned(),
        lap_time_ms: 91_000,
        created_at: "2026-11-22T10:00:00Z".to_owned(),
        ..first.clone()
    };
    let third = LapSummary {
        lap_id: "c".to_owned(),
        lap_time_ms: 89_000,
        created_at: "2026-11-20T10:00:00Z".to_owned(),
        ..first.clone()
    };
    let fastest = fastest_per_track(&[first.clone(), second.clone(), third.clone()]);
    assert!(fastest.contains("c"));
    assert_eq!(fastest.len(), 1);

    let summaries = vec![first.clone(), second.clone(), third.clone()];
    assert_eq!(
        sort_summaries(&summaries, LibrarySort::Newest)[0].lap_id,
        "b"
    );
    assert_eq!(
        sort_summaries(&summaries, LibrarySort::Fastest)[0].lap_id,
        "c"
    );

    first.event = Some(lapcraft_formats::EventTag {
        id: "daily-1".to_owned(),
        kind: lapcraft_formats::EventKind::Daily,
        label: "Daily".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: true,
        start_ms: None,
        end_ms: None,
    });
    let with_event = vec![first, second];
    assert_eq!(
        sort_summaries(&with_event, LibrarySort::Event)[0].lap_id,
        "b"
    );
}

#[test]
fn player_interpolates_stats_and_clocks() {
    let mut first = Sample::test_sample(1_000_000_000, 1, 0);
    first.time_nanos = 1_000_000_000;
    first.speed_mps = 10.0;
    first.throttle = 0;
    first.rpm = 1000.0;
    first.position_x = 0.0;
    first.steering = Some(-0.5);
    let mut second = Sample::test_sample(2_000_000_000, 1, 0);
    second.speed_mps = 20.0;
    second.throttle = 200;
    second.rpm = 3000.0;
    second.position_x = 10.0;
    second.steering = None;
    let samples = vec![first, second];

    let middle = interpolate_sample(&samples, 1_000_000_000, 500).unwrap();
    assert_eq!(middle.speed_mps, 15.0);
    assert_eq!(middle.throttle, 100);
    assert_eq!(middle.gear, 1);
    assert_eq!(middle.rpm, 2000.0);
    assert_eq!(middle.position_x, 5.0);
    assert_eq!(middle.steering, Some(-0.5));
    assert_eq!(
        interpolate_sample(&samples, 1_000_000_000, -100)
            .unwrap()
            .speed_mps,
        10.0
    );
    assert_eq!(
        interpolate_sample(&samples, 1_000_000_000, 5000)
            .unwrap()
            .speed_mps,
        20.0
    );

    let stats = stats_at(&samples, 1_000_000_000, 1000).unwrap();
    assert_eq!(stats.top_speed_mps, 20.0);
    assert_eq!(stats.min_speed_mps, 10.0);
    assert_eq!(stats.avg_speed_mps, 20.0);
    assert_eq!(stats.full_throttle_ms, 1000);
    assert_eq!(stats.brake_time_ms, 0);
    let line = lapcraft_app::lap_stats_line(&stats, false);
    assert_eq!(line, "Top 72 km/h · Min 36 · Avg 72");
    assert_eq!(lapcraft_app::speed_unit(true), "mph");
    assert_eq!(lapcraft_app::speed_value(10.0, false), 36.0);
    assert_eq!(lapcraft_app::format_lap_time(90_123), "1:30.123");

    let mut clock = PlaybackClock::new(1000);
    clock.toggle_play();
    clock.tick(500.0);
    assert_eq!(clock.lap_time_ms, 500);
    clock.speed = 2.0;
    clock.tick(300.0);
    assert_eq!(clock.lap_time_ms, 1000);
    assert!(!clock.playing);
    clock.step(-17);
    assert_eq!(clock.lap_time_ms, 983);
}
