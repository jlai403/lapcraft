use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lapcraft_domain::capture::CaptureState;
use lapcraft_domain::lap::{CurrentLap, LapBoundary};
use lapcraft_domain::protocol::Gt7Protocol;
use lapcraft_domain::{CaptureDecision, DecodeOutcome, LapSink, Sample, TelemetrySession};
use lapcraft_formats::{LapRecord, TyreCompound};
use lapcraft_storage::{LapStore, Settings};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::Catalog;

const PUBLISH_INTERVAL_NANOS: i64 = 100_000_000;
const HEARTBEAT_INTERVAL_NANOS: i64 = 100_000_000;
const CONNECTION_TIMEOUT_NANOS: i64 = 2_000_000_000;
const HEARTBEAT: &[u8] = b"C";
const STORED_PRE_ROLL_NANOS: i64 = 2_000_000_000;
const STORED_POST_ROLL_NANOS: i64 = 1_000_000_000;
pub const PS5_ADDRESS_NOTICE: &str = "Set the PS5 address in Settings first";

#[derive(Clone, Debug)]
pub struct CaptureConfig {
    pub host: Ipv4Addr,
    pub receive_port: u16,
    pub send_port: u16,
    pub data_dir: PathBuf,
    pub driver_psn_id: Option<String>,
    pub tyre: Option<TyreCompound>,
    pub tcs: Option<i32>,
    pub brake_balance: Option<i32>,
    pub catalog: Arc<Catalog>,
}

impl CaptureConfig {
    pub fn new(host: Ipv4Addr, data_dir: impl Into<PathBuf>, catalog: Arc<Catalog>) -> Self {
        Self {
            host,
            receive_port: Gt7Protocol::PORT_RECEIVE,
            send_port: Gt7Protocol::PORT_SEND,
            data_dir: data_dir.into(),
            driver_psn_id: None,
            tyre: None,
            tcs: None,
            brake_balance: None,
            catalog,
        }
    }
}

pub fn ps5_configured(settings: &Settings) -> bool {
    lapcraft_domain::normalize_ipv4(&settings.ps5_ip).is_some()
}

pub fn capture_config_from_settings(
    settings: &Settings,
    data_dir: &Path,
    catalog: Arc<Catalog>,
    driver_psn_id: Option<String>,
) -> Option<CaptureConfig> {
    let host = settings.ps5_ip.trim().parse::<Ipv4Addr>().ok()?;
    let mut config = CaptureConfig::new(host, data_dir, catalog);
    config.driver_psn_id = driver_psn_id;
    config.tcs = settings.current_tcs;
    config.brake_balance = settings.current_brake_balance;
    Some(config)
}

#[derive(Clone, Debug, PartialEq)]
pub struct TelemetryUiState {
    pub connected: bool,
    pub packets_per_second: f64,
    pub decode_errors: u64,
    pub accepted_packets: u64,
    pub raw_packets: u64,
    pub foreign_packets: u64,
    pub last_foreign_source: String,
    pub last_decode_failure: String,
    pub last_packet_age_ms: i64,
    pub lap_start_observed: bool,
    pub lap_count: i32,
    pub speed_mps: f32,
    pub gear: i32,
    pub throttle: i32,
    pub brake: i32,
    pub rpm: f32,
    pub packet_id: i32,
    pub car_code: i32,
    pub flags: i32,
    pub last_lap_time_ms: i32,
    pub capture_state: CaptureState,
    pub current_lap_start_nanos: Option<i64>,
    pub running: bool,
}

impl Default for TelemetryUiState {
    fn default() -> Self {
        Self {
            connected: false,
            packets_per_second: 0.0,
            decode_errors: 0,
            accepted_packets: 0,
            raw_packets: 0,
            foreign_packets: 0,
            last_foreign_source: String::new(),
            last_decode_failure: String::new(),
            last_packet_age_ms: -1,
            lap_start_observed: false,
            lap_count: 0,
            speed_mps: 0.0,
            gear: 0,
            throttle: 0,
            brake: 0,
            rpm: 0.0,
            packet_id: 0,
            car_code: 0,
            flags: 0,
            last_lap_time_ms: 0,
            capture_state: CaptureState::Idle,
            current_lap_start_nanos: None,
            running: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaptureEvent {
    State(TelemetryUiState),
    LapSaved { lap_id: String, lap_time_ms: i32 },
    Error(String),
    Stopped,
}

enum CaptureCommand {
    RequestCapture,
    CancelCapture,
}

pub struct CaptureHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    commands: Sender<CaptureCommand>,
    pub events: Receiver<CaptureEvent>,
}

impl CaptureHandle {
    pub fn request_capture(&self) -> Result<(), String> {
        self.commands
            .send(CaptureCommand::RequestCapture)
            .map_err(|_| "Capture is not running".to_owned())
    }

    pub fn cancel_capture(&self) -> Result<(), String> {
        self.commands
            .send(CaptureCommand::CancelCapture)
            .map_err(|_| "Capture is not running".to_owned())
    }

    pub fn detached(events: Receiver<CaptureEvent>) -> Self {
        let (commands, _commands) = channel();
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            join: None,
            commands,
            events,
        }
    }

    pub fn stop(self) {
        let _ = self.stop_and_collect();
    }

    pub(crate) fn stop_and_collect(mut self) -> Vec<CaptureEvent> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn start_capture(config: CaptureConfig) -> Result<CaptureHandle, String> {
    let socket = UdpSocket::bind(("0.0.0.0", config.receive_port))
        .map_err(|_| "Could not open UDP 33740. Another app may be using it.".to_owned())?;
    socket
        .set_nonblocking(true)
        .map_err(|error| format!("Could not configure telemetry socket: {error}"))?;
    let target = SocketAddr::new(config.host.into(), config.send_port);
    let stop = Arc::new(AtomicBool::new(false));
    let (event_sender, events) = channel();
    let (command_sender, commands) = channel();
    let thread_stop = stop.clone();
    let join = thread::spawn(move || {
        run_capture(config, socket, target, thread_stop, commands, event_sender)
    });
    Ok(CaptureHandle {
        stop,
        join: Some(join),
        commands: command_sender,
        events,
    })
}

struct CaptureSink {
    config: CaptureConfig,
    error: Option<String>,
}

impl LapSink for CaptureSink {
    fn save(&mut self, boundary: &LapBoundary, samples: &[Sample]) -> String {
        let id = format!("lap-{}", Uuid::new_v4());
        let captured_at = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned());
        if let Err(error) = capture_save_lap(&self.config, &id, &captured_at, boundary, samples) {
            self.error = Some(error);
        }
        id
    }
}

pub fn capture_save_lap(
    config: &CaptureConfig,
    id: &str,
    captured_at: &str,
    boundary: &LapBoundary,
    samples: &[Sample],
) -> Result<LapRecord, String> {
    let lap_samples: Vec<Sample> = samples
        .iter()
        .filter(|sample| {
            sample.time_nanos >= boundary.start_nanos && sample.time_nanos <= boundary.end_nanos
        })
        .cloned()
        .collect();
    let track_match = config.catalog.identify(&lap_samples);
    let track_label = track_match.name.unwrap_or_else(|| "Unknown".to_owned());
    let track_id = track_match.official_id.unwrap_or_default();
    let car_code = samples.last().map_or(0, |sample| sample.car_code);
    let car_name = config
        .catalog
        .car_name(car_code)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Car #{car_code}"));
    let mut record = LapRecord::new(captured_at, boundary.lap_time_ms);
    record.lap_time_source = boundary.lap_time_source;
    record.track_id = track_id;
    record.track_label = track_label;
    record.car_code = car_code;
    record.car_name = car_name;
    record.start_tick_nanos = boundary.start_nanos;
    record.end_tick_nanos = boundary.end_nanos;
    record.driver_psn_id = config
        .driver_psn_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    record.tyre = config.tyre;
    record.tcs = config.tcs.map(|value| value.clamp(0, 5));
    record.brake_balance = config.brake_balance.map(|value| value.clamp(-5, 5));
    record.lap_count = boundary.lap_number;

    let stored: Vec<Sample> = samples
        .iter()
        .filter(|sample| {
            sample.time_nanos >= boundary.start_nanos - STORED_PRE_ROLL_NANOS
                && sample.time_nanos <= boundary.end_nanos + STORED_POST_ROLL_NANOS
        })
        .cloned()
        .collect();
    let store = LapStore::new(&config.data_dir);
    store
        .save(id, &record)
        .map_err(|error| format!("Could not save lap: {error}"))?;
    store
        .write_samples(id, &stored)
        .map_err(|error| format!("Could not save telemetry: {error}"))?;
    Ok(record)
}

fn run_capture(
    config: CaptureConfig,
    socket: UdpSocket,
    target: SocketAddr,
    stop: Arc<AtomicBool>,
    commands: Receiver<CaptureCommand>,
    events: Sender<CaptureEvent>,
) {
    let origin = Instant::now();
    let now_nanos = || origin.elapsed().as_nanos() as i64;
    let mut session = TelemetrySession::new();
    let mut sink = CaptureSink {
        config,
        error: None,
    };
    let mut capture_state = CaptureState::Idle;
    let mut raw_packets: u64 = 0;
    let mut foreign_packets: u64 = 0;
    let mut last_foreign_source = String::new();
    let mut last_decode_failure = String::new();
    let mut last_packet_nanos: Option<i64> = None;
    let mut last_sample: Option<Sample> = None;
    let mut last_heartbeat_nanos = i64::MIN / 2;
    let mut last_publish_nanos = i64::MIN / 2;
    let mut buffer = [0u8; 2048];

    while !stop.load(Ordering::SeqCst) {
        let now = now_nanos();
        while let Ok(command) = commands.try_recv() {
            match command {
                CaptureCommand::RequestCapture => {
                    let connected =
                        last_packet_nanos.is_some_and(|last| now - last < CONNECTION_TIMEOUT_NANOS);
                    match session.current_lap() {
                        CurrentLap::FromLine { start_nanos } if connected => {
                            session.request_capture(start_nanos);
                            capture_state = CaptureState::Capturing;
                        }
                        _ => {
                            let _ = events
                                .send(CaptureEvent::Error("Cross the start line first".to_owned()));
                        }
                    }
                }
                CaptureCommand::CancelCapture => {
                    session.cancel_capture();
                    capture_state = CaptureState::Idle;
                }
            }
        }

        if now - last_heartbeat_nanos >= HEARTBEAT_INTERVAL_NANOS {
            if let Err(error) = socket.send_to(HEARTBEAT, target) {
                let _ = events.send(CaptureEvent::Error(format!("Heartbeat failed: {error}")));
            }
            last_heartbeat_nanos = now;
        }

        loop {
            match socket.recv_from(&mut buffer) {
                Ok((length, source)) => {
                    raw_packets += 1;
                    let received_at = now_nanos();
                    if source.ip() != target.ip() {
                        foreign_packets += 1;
                        last_foreign_source = source.ip().to_string();
                        continue;
                    }
                    match session.datagram(&buffer[..length], received_at) {
                        DecodeOutcome::Success { sample, boundary } => {
                            last_packet_nanos = Some(received_at);
                            last_sample = Some(sample);
                            if let Some(boundary) = boundary {
                                let before = capture_state.clone();
                                match session.handle_boundary(&boundary) {
                                    CaptureDecision::Keep => {}
                                    CaptureDecision::Save { samples, .. } => {
                                        let lap_id = sink.save(&boundary, &samples);
                                        if let Some(error) = sink.error.take() {
                                            let _ = events.send(CaptureEvent::Error(error));
                                        }
                                        capture_state = CaptureState::Saved {
                                            lap_id,
                                            lap_time_ms: boundary.lap_time_ms,
                                        };
                                    }
                                    CaptureDecision::Rejected(reason) => {
                                        capture_state = CaptureState::Rejected(reason);
                                    }
                                }
                                if capture_state != before
                                    && let CaptureState::Saved {
                                        lap_id,
                                        lap_time_ms,
                                    } = &capture_state
                                {
                                    let _ = events.send(CaptureEvent::LapSaved {
                                        lap_id: lap_id.clone(),
                                        lap_time_ms: *lap_time_ms,
                                    });
                                }
                            }
                        }
                        DecodeOutcome::Invalid(_) => {
                            if let Some(failure) = session.last_failure()
                                && failure != last_decode_failure
                            {
                                last_decode_failure = failure;
                            }
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(error) => {
                    let _ = events.send(CaptureEvent::Error(format!(
                        "Telemetry socket error: {error}"
                    )));
                    break;
                }
            }
        }

        let now = now_nanos();
        if now - last_publish_nanos >= PUBLISH_INTERVAL_NANOS {
            last_publish_nanos = now;
            let connected =
                last_packet_nanos.is_some_and(|last| now - last < CONNECTION_TIMEOUT_NANOS);
            let (lap_start_observed, current_lap_start_nanos) = match session.current_lap() {
                CurrentLap::FromLine { start_nanos } => (true, Some(start_nanos)),
                _ => (false, None),
            };
            let sample = last_sample
                .clone()
                .unwrap_or_else(|| Sample::test_sample(0, 0, 0));
            let state = TelemetryUiState {
                connected,
                packets_per_second: session.packets_per_second(now) as f64,
                decode_errors: session.decode_errors(),
                accepted_packets: session.accepted_packets(),
                raw_packets,
                foreign_packets,
                last_foreign_source: last_foreign_source.clone(),
                last_decode_failure: last_decode_failure.clone(),
                last_packet_age_ms: last_packet_nanos.map_or(-1, |last| (now - last) / 1_000_000),
                lap_start_observed,
                lap_count: sample.lap_count,
                speed_mps: sample.speed_mps,
                gear: sample.gear,
                throttle: sample.throttle,
                brake: sample.brake,
                rpm: sample.rpm,
                packet_id: sample.packet_id,
                car_code: sample.car_code,
                flags: sample.flags,
                last_lap_time_ms: sample.last_lap_time_ms,
                capture_state: capture_state.clone(),
                current_lap_start_nanos,
                running: true,
            };
            let _ = events.send(CaptureEvent::State(state));
        }
        thread::sleep(Duration::from_millis(4));
    }

    session.disconnect();
    let final_state = TelemetryUiState {
        running: false,
        ..Default::default()
    };
    let _ = events.send(CaptureEvent::State(final_state));
    let _ = events.send(CaptureEvent::Stopped);
}
