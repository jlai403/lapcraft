use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lapcraft_app::{
    CaptureConfig, CaptureEvent, CaptureHandle, CaptureRuntime, Catalog, TelemetryUiState,
};
use lapcraft_domain::protocol::{Gt7PacketFormat, KEY};
use lapcraft_domain::salsa20::apply_xor;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> std::path::PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-runtime-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn free_udp_port() -> u16 {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    socket.local_addr().unwrap().port()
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

struct Fixture {
    receive_port: u16,
    fake_ps5: UdpSocket,
    config: CaptureConfig,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = temp_root(name);
        let receive_port = free_udp_port();
        let fake_ps5 = UdpSocket::bind("127.0.0.1:0").unwrap();
        fake_ps5
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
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
        Self {
            receive_port,
            fake_ps5,
            config,
        }
    }

    fn expect_heartbeat(&self) {
        let mut heartbeat = [0u8; 16];
        let (length, source) = self.fake_ps5.recv_from(&mut heartbeat).unwrap();
        assert_eq!(&heartbeat[..length], b"C");
        assert_eq!(source.port(), self.receive_port);
    }

    fn send_packet(&self, lap_count: i16, packet_id: i32) {
        self.fake_ps5
            .send_to(
                &encrypted_packet(lap_count, packet_id, 0),
                ("127.0.0.1", self.receive_port),
            )
            .unwrap();
    }
}

fn wait_for_state(
    runtime: &CaptureRuntime,
    timeout: Duration,
    predicate: impl Fn(&TelemetryUiState) -> bool,
) -> TelemetryUiState {
    let deadline = Instant::now() + timeout;
    loop {
        runtime.poll_events();
        let state = runtime.snapshot();
        if predicate(&state) {
            return state;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for capture state; last: {state:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn runtime_starts_controls_capture_and_stops_cleanly() {
    let fixture = Fixture::new("control");
    let runtime = CaptureRuntime::new();
    assert!(!runtime.is_running());
    assert_eq!(runtime.snapshot(), TelemetryUiState::default());
    assert!(runtime.request_capture().is_err());
    assert!(runtime.cancel_capture().is_err());

    runtime.start(fixture.config.clone()).unwrap();
    assert!(runtime.is_running());
    fixture.expect_heartbeat();
    assert!(runtime.start(fixture.config.clone()).is_err());

    fixture.send_packet(1, 1);
    let connected = wait_for_state(&runtime, Duration::from_secs(2), |state| state.connected);
    assert!(connected.accepted_packets >= 1);
    assert_eq!(connected.foreign_packets, 0);
    assert_eq!(connected.raw_packets, 1);
    assert_eq!(connected.lap_count, 1);
    assert_eq!(connected.packet_id, 1);

    fixture.send_packet(2, 2);
    let crossed = wait_for_state(&runtime, Duration::from_secs(2), |state| {
        state.lap_start_observed
    });
    assert_eq!(crossed.lap_count, 2);
    assert!(crossed.current_lap_start_nanos.is_some());

    runtime.request_capture().unwrap();
    let capturing = wait_for_state(&runtime, Duration::from_secs(2), |state| {
        matches!(
            state.capture_state,
            lapcraft_domain::CaptureState::Capturing
        )
    });
    assert!(capturing.lap_start_observed);

    runtime.cancel_capture().unwrap();
    wait_for_state(&runtime, Duration::from_secs(2), |state| {
        state.capture_state == lapcraft_domain::CaptureState::Idle
    });

    runtime.stop();
    assert!(!runtime.is_running());
    assert!(!runtime.snapshot().running);
    assert!(!runtime.snapshot().connected);
    assert_eq!(
        runtime.snapshot(),
        TelemetryUiState {
            running: false,
            ..Default::default()
        }
    );
    assert!(runtime.request_capture().is_err());
    let rebound = UdpSocket::bind(("0.0.0.0", fixture.receive_port)).unwrap();
    drop(rebound);

    runtime.start(fixture.config.clone()).unwrap();
    assert!(runtime.is_running());
    fixture.expect_heartbeat();
}

#[test]
fn runtime_clones_share_state_and_last_clone_stops_listener() {
    let fixture = Fixture::new("clones");
    let runtime = CaptureRuntime::new();
    runtime.start(fixture.config.clone()).unwrap();
    fixture.expect_heartbeat();

    let clone = runtime.clone();
    fixture.send_packet(1, 1);
    wait_for_state(&clone, Duration::from_secs(2), |state| state.connected);
    assert!(runtime.snapshot().connected);

    drop(runtime);
    assert!(clone.is_running());
    fixture.send_packet(1, 2);
    wait_for_state(&clone, Duration::from_secs(2), |state| {
        state.accepted_packets >= 2
    });

    drop(clone);
    let rebound = UdpSocket::bind(("0.0.0.0", fixture.receive_port)).unwrap();
    drop(rebound);
}

#[test]
fn runtime_coalesces_errors_and_folds_state_events() {
    let fixture = Fixture::new("coalesce-errors");
    let runtime = CaptureRuntime::new();
    let (sender, receiver) = mpsc::channel();
    runtime
        .start_with(fixture.config.clone(), |_| {
            Ok(CaptureHandle::detached(receiver))
        })
        .unwrap();
    sender
        .send(CaptureEvent::LapSaved {
            lap_id: "lap-one".to_owned(),
            lap_time_ms: 90_000,
        })
        .unwrap();
    sender
        .send(CaptureEvent::Error("first error".to_owned()))
        .unwrap();
    sender
        .send(CaptureEvent::Error("second error".to_owned()))
        .unwrap();
    sender
        .send(CaptureEvent::LapSaved {
            lap_id: "lap-two".to_owned(),
            lap_time_ms: 91_000,
        })
        .unwrap();
    sender
        .send(CaptureEvent::Error("latest error".to_owned()))
        .unwrap();
    sender
        .send(CaptureEvent::State(TelemetryUiState {
            connected: true,
            ..Default::default()
        }))
        .unwrap();
    sender
        .send(CaptureEvent::State(TelemetryUiState {
            connected: false,
            ..Default::default()
        }))
        .unwrap();

    let events = runtime.poll_events();
    let saved: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            CaptureEvent::LapSaved { lap_id, .. } => Some(lap_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(saved, vec!["lap-one", "lap-two"]);
    let errors: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            CaptureEvent::Error(message) => Some(message.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(errors, vec!["latest error"]);
    let states: Vec<&TelemetryUiState> = events
        .iter()
        .filter_map(|event| match event {
            CaptureEvent::State(state) => Some(state),
            _ => None,
        })
        .collect();
    assert_eq!(states.len(), 1);
    assert!(!states[0].connected);
    assert!(!runtime.snapshot().connected);

    sender.send(CaptureEvent::Stopped).unwrap();
    let events = runtime.poll_events();
    assert!(matches!(events.as_slice(), [CaptureEvent::Stopped]));
    assert!(!runtime.snapshot().running);
}

#[test]
fn runtime_stop_leaves_stopped_snapshot_and_start_drops_stale_terminal_events() {
    let fixture = Fixture::new("stop-start-events");
    let runtime = CaptureRuntime::new();
    let (sender, receiver) = mpsc::channel();
    runtime
        .start_with(fixture.config.clone(), |_| {
            Ok(CaptureHandle::detached(receiver))
        })
        .unwrap();
    sender
        .send(CaptureEvent::LapSaved {
            lap_id: "lap-before-stop".to_owned(),
            lap_time_ms: 90_000,
        })
        .unwrap();
    sender
        .send(CaptureEvent::Error("stale error".to_owned()))
        .unwrap();
    sender
        .send(CaptureEvent::State(TelemetryUiState {
            running: false,
            ..Default::default()
        }))
        .unwrap();
    sender.send(CaptureEvent::Stopped).unwrap();

    runtime.stop();
    assert!(!runtime.is_running());
    assert!(!runtime.snapshot().running);
    assert!(!runtime.snapshot().connected);

    let (_new_sender, new_receiver) = mpsc::channel();
    runtime
        .start_with(fixture.config.clone(), |_| {
            Ok(CaptureHandle::detached(new_receiver))
        })
        .unwrap();
    let events = runtime.poll_events();
    assert!(matches!(
        events.as_slice(),
        [CaptureEvent::LapSaved { lap_id, lap_time_ms }]
            if lap_id == "lap-before-stop" && *lap_time_ms == 90_000
    ));
    assert!(runtime.snapshot().running);
    runtime.stop();
}
