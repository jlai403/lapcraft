use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lapcraft_media::{MediaError, probe};
use lapcraft_storage::Settings;
use ring::rand::{SecureRandom, SystemRandom};

use crate::secrets::SecretStore;

pub const RECEIVE_TOKEN_KEY: &str = "phone-receive-token";
pub const RECEIVE_PORT: u16 = 47321;
const MAX_CLIP_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(25);
const INCOMING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const PROGRESS_STEP_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiveConfig {
    pub data_dir: PathBuf,
    pub bind_addr: SocketAddr,
    pub advertised_host: String,
    pub token: String,
    pub max_bytes: u64,
}

impl ReceiveConfig {
    pub fn new(data_dir: PathBuf, token: String) -> Self {
        Self {
            data_dir,
            bind_addr: SocketAddr::from(([0, 0, 0, 0], RECEIVE_PORT)),
            advertised_host: stable_mdns_host().unwrap_or_else(|| {
                local_ipv4()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| "127.0.0.1".to_owned())
            }),
            token,
            max_bytes: MAX_CLIP_BYTES,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceiveSnapshot {
    pub running: bool,
    pub port: Option<u16>,
    pub host: String,
    pub error: Option<String>,
    pub uploading: bool,
    pub upload_bytes: u64,
    pub upload_total: u64,
}

impl ReceiveSnapshot {
    pub fn receive_url(&self, token: &str) -> Option<String> {
        let port = self.port?;
        Some(format!("http://{}:{port}/receive/{token}", self.host))
    }

    pub fn setup_url(&self, token: &str) -> Option<String> {
        let port = self.port?;
        Some(format!("http://{}:{port}/pair/{token}", self.host))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReceiveEvent {
    ClipReceived { path: PathBuf },
}

struct RuntimeInner {
    snapshot: ReceiveSnapshot,
    join: Option<JoinHandle<()>>,
    stop: Option<Arc<AtomicBool>>,
    events: VecDeque<ReceiveEvent>,
}

struct RuntimeShared {
    inner: Mutex<RuntimeInner>,
}

impl RuntimeShared {
    fn lock(&self) -> MutexGuard<'_, RuntimeInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for RuntimeShared {
    fn drop(&mut self) {
        let (stop, join) = {
            let mut inner = self.lock();
            (inner.stop.take(), inner.join.take())
        };
        if let Some(stop) = stop {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(join) = join {
            let _ = join.join();
        }
    }
}

#[derive(Clone)]
pub struct ReceiveRuntime {
    shared: Arc<RuntimeShared>,
}

impl Default for ReceiveRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl ReceiveRuntime {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(RuntimeShared {
                inner: Mutex::new(RuntimeInner {
                    snapshot: ReceiveSnapshot::default(),
                    join: None,
                    stop: None,
                    events: VecDeque::new(),
                }),
            }),
        }
    }

    pub fn start(&self, config: ReceiveConfig) -> Result<(), String> {
        self.stop();
        let _ = sweep_incoming(&config.data_dir, INCOMING_MAX_AGE);
        let listener = TcpListener::bind(config.bind_addr).map_err(|error| {
            let message = format!(
                "Could not listen on port {}: {error}",
                config.bind_addr.port()
            );
            self.shared.lock().snapshot = ReceiveSnapshot {
                error: Some(message.clone()),
                ..Default::default()
            };
            message
        })?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        {
            let mut inner = self.shared.lock();
            inner.snapshot = ReceiveSnapshot {
                running: true,
                port: Some(port),
                host: config.advertised_host.clone(),
                ..Default::default()
            };
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let weak = Arc::downgrade(&self.shared);
        let data_dir = config.data_dir.clone();
        let token = config.token.clone();
        let host = config.advertised_host;
        let max_bytes = config.max_bytes;
        let join = thread::spawn(move || {
            serve(
                weak,
                listener,
                stop_thread,
                data_dir,
                token,
                host,
                port,
                max_bytes,
            )
        });
        let mut inner = self.shared.lock();
        inner.stop = Some(stop);
        inner.join = Some(join);
        Ok(())
    }

    pub fn stop(&self) {
        let (stop, join) = {
            let mut inner = self.shared.lock();
            (inner.stop.take(), inner.join.take())
        };
        if let Some(stop) = stop {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(join) = join {
            let _ = join.join();
        }
        self.shared.lock().snapshot = ReceiveSnapshot::default();
    }

    pub fn snapshot(&self) -> ReceiveSnapshot {
        self.shared.lock().snapshot.clone()
    }

    pub fn take_events(&self) -> Vec<ReceiveEvent> {
        let mut inner = self.shared.lock();
        inner.events.drain(..).collect()
    }

    pub fn set_error(&self, message: impl Into<String>) {
        let mut inner = self.shared.lock();
        inner.snapshot = ReceiveSnapshot {
            error: Some(message.into()),
            ..Default::default()
        };
    }
}

pub fn start_receive(
    runtime: &ReceiveRuntime,
    data_dir: &Path,
    secrets: &dyn SecretStore,
) -> Result<(), String> {
    let token = ensure_receive_token(secrets)?;
    runtime.start(ReceiveConfig::new(data_dir.to_path_buf(), token))
}

pub fn sync_receive(
    runtime: &ReceiveRuntime,
    settings: &Settings,
    data_dir: &Path,
    secrets: &dyn SecretStore,
) {
    if settings.receive_from_iphone {
        if let Err(error) = start_receive(runtime, data_dir, secrets) {
            runtime.set_error(error);
        }
    } else {
        runtime.stop();
    }
}

pub fn ensure_receive_token(secrets: &dyn SecretStore) -> Result<String, String> {
    if let Ok(Some(token)) = secrets.get(RECEIVE_TOKEN_KEY) {
        let trimmed = token.trim();
        if valid_token(trimmed) {
            return Ok(trimmed.to_owned());
        }
    }
    let token = generate_receive_token()?;
    secrets
        .set(RECEIVE_TOKEN_KEY, &token)
        .map_err(|error| error.to_string())?;
    Ok(token)
}

pub fn reset_receive_token(secrets: &dyn SecretStore) -> Result<String, String> {
    let token = generate_receive_token()?;
    secrets
        .set(RECEIVE_TOKEN_KEY, &token)
        .map_err(|error| error.to_string())?;
    Ok(token)
}

pub fn generate_receive_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "Could not create a phone link".to_owned())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn valid_token(token: &str) -> bool {
    token.len() >= 16
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:80").ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(addr) if !addr.ip().is_unspecified() && !addr.ip().is_loopback() => {
            Some(*addr.ip())
        }
        _ => None,
    }
}

fn stable_mdns_host() -> Option<String> {
    let raw = if cfg!(target_os = "macos") {
        let output = Command::new("scutil")
            .args(["--get", "LocalHostName"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        String::from_utf8(output.stdout).ok()?
    } else if cfg!(target_os = "linux") {
        if !Path::new("/run/avahi-daemon/pid").exists() {
            return None;
        }
        fs::read_to_string("/etc/hostname").ok()?
    } else {
        return None;
    };
    mdns_host_from(&raw)
}

fn mdns_host_from(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('.');
    let label = trimmed.strip_suffix(".local").unwrap_or(trimmed);
    if label.is_empty()
        || label.len() > 63
        || label.starts_with('-')
        || label.ends_with('-')
        || !label
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return None;
    }
    Some(format!("{label}.local"))
}

fn sweep_incoming(data_dir: &Path, max_age: Duration) -> io::Result<()> {
    let incoming = data_dir.join("incoming");
    let entries = match fs::read_dir(&incoming) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_part = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".part"));
        let expired = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > max_age);
        if is_part || expired {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn serve(
    weak: Weak<RuntimeShared>,
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    data_dir: PathBuf,
    token: String,
    host: String,
    port: u16,
    max_bytes: u64,
) {
    let _ = fs::create_dir_all(data_dir.join("incoming"));
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                if !peer_allowed(peer.ip()) {
                    let mut stream = stream;
                    let _ = respond(
                        &mut stream,
                        403,
                        "text/plain; charset=utf-8",
                        "Local network only",
                    );
                    continue;
                }
                handle_connection(
                    weak.clone(),
                    stream,
                    &data_dir,
                    &token,
                    &host,
                    port,
                    max_bytes,
                    &stop,
                );
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(POLL_INTERVAL);
            }
            Err(_) => {
                thread::sleep(POLL_INTERVAL);
            }
        }
    }
}

fn peer_allowed(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        std::net::IpAddr::V6(ip) => {
            let Some(mapped) = ip.to_ipv4_mapped() else {
                return ip.is_loopback();
            };
            mapped.is_private() || mapped.is_loopback() || mapped.is_link_local()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    weak: Weak<RuntimeShared>,
    mut stream: TcpStream,
    data_dir: &Path,
    token: &str,
    host: &str,
    port: u16,
    max_bytes: u64,
    stop: &AtomicBool,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let (head, leftover) = match read_head(&mut stream) {
        Ok(value) => value,
        Err(_) => {
            let _ = respond(&mut stream, 400, "text/plain; charset=utf-8", "Bad request");
            return;
        }
    };
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let headers = parse_headers(lines);
    let path = target.split('?').next().unwrap_or(target);

    if let Some(candidate) = path.strip_prefix("/pair/") {
        if !tokens_match(candidate, token) {
            let _ = respond(&mut stream, 404, "text/plain; charset=utf-8", "Not found");
            return;
        }
        if method != "GET" && method != "HEAD" {
            let _ = respond(
                &mut stream,
                405,
                "text/plain; charset=utf-8",
                "Method not allowed",
            );
            return;
        }
        let html = setup_page(host, port, token);
        let body = if method == "HEAD" { "" } else { html.as_str() };
        let _ = respond(&mut stream, 200, "text/html; charset=utf-8", body);
        return;
    }

    let Some(candidate) = path.strip_prefix("/receive/") else {
        let _ = respond(&mut stream, 404, "text/plain; charset=utf-8", "Not found");
        return;
    };
    if !tokens_match(candidate, token) {
        let _ = respond(
            &mut stream,
            401,
            "text/plain; charset=utf-8",
            "Invalid link",
        );
        return;
    }
    if method != "PUT" && method != "POST" {
        let _ = respond(
            &mut stream,
            405,
            "text/plain; charset=utf-8",
            "Method not allowed",
        );
        return;
    }
    receive_upload(
        &weak,
        &mut stream,
        data_dir,
        &headers,
        leftover,
        max_bytes,
        stop,
    );
}

#[allow(clippy::too_many_arguments)]
fn receive_upload(
    weak: &Weak<RuntimeShared>,
    stream: &mut TcpStream,
    data_dir: &Path,
    headers: &HashMap<String, String>,
    leftover: Vec<u8>,
    max_bytes: u64,
    stop: &AtomicBool,
) {
    let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.parse::<u64>().ok())
    else {
        let _ = respond(
            stream,
            411,
            "text/plain; charset=utf-8",
            "Content-Length required",
        );
        return;
    };
    if length == 0 {
        let _ = respond(stream, 400, "text/plain; charset=utf-8", "Empty clip");
        return;
    }
    if length > max_bytes {
        let _ = respond(stream, 413, "text/plain; charset=utf-8", "Clip too large");
        return;
    }
    if headers
        .get("expect")
        .is_some_and(|value| value.eq_ignore_ascii_case("100-continue"))
        && stream
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .and_then(|()| stream.flush())
            .is_err()
    {
        return;
    }
    let incoming = data_dir.join("incoming");
    if fs::create_dir_all(&incoming).is_err() {
        let _ = respond(
            stream,
            500,
            "text/plain; charset=utf-8",
            "Could not save clip",
        );
        return;
    }
    let part_path = incoming.join(format!("{}.part", uuid::Uuid::new_v4()));
    let mut file = match fs::File::create(&part_path) {
        Ok(file) => file,
        Err(_) => {
            let _ = respond(
                stream,
                500,
                "text/plain; charset=utf-8",
                "Could not save clip",
            );
            return;
        }
    };
    set_upload_progress(weak, 0, length, true);
    let result = stream_to_file(stream, &mut file, length, leftover, stop, |written| {
        if written % PROGRESS_STEP_BYTES < 64 * 1024 {
            set_upload_progress(weak, written, length, true);
        }
    });
    let clean_failure = || {
        let _ = fs::remove_file(&part_path);
        set_upload_progress(weak, 0, 0, false);
    };
    match result {
        Ok(written) if written == length => {}
        Ok(_) => {
            clean_failure();
            let _ = respond(
                stream,
                400,
                "text/plain; charset=utf-8",
                "Upload incomplete",
            );
            return;
        }
        Err(UploadError::Stopped) => {
            clean_failure();
            return;
        }
        Err(UploadError::Timeout) => {
            clean_failure();
            let _ = respond(stream, 408, "text/plain; charset=utf-8", "Upload timed out");
            return;
        }
        Err(UploadError::Io) => {
            clean_failure();
            let _ = respond(stream, 400, "text/plain; charset=utf-8", "Upload failed");
            return;
        }
    }
    if let Err(error) = file.flush() {
        let _ = error;
        clean_failure();
        let _ = respond(
            stream,
            500,
            "text/plain; charset=utf-8",
            "Could not save clip",
        );
        return;
    }
    drop(file);
    if let Err(error) = validate_clip(&part_path) {
        let _ = error;
        clean_failure();
        let _ = respond(
            stream,
            422,
            "text/plain; charset=utf-8",
            "Not a readable video",
        );
        return;
    }
    let final_path = incoming.join(format!("{}.mp4", uuid::Uuid::new_v4()));
    if fs::rename(&part_path, &final_path).is_err() {
        clean_failure();
        let _ = respond(
            stream,
            500,
            "text/plain; charset=utf-8",
            "Could not save clip",
        );
        return;
    }
    set_upload_progress(weak, 0, 0, false);
    if let Some(shared) = weak.upgrade() {
        shared.lock().events.push_back(ReceiveEvent::ClipReceived {
            path: final_path.clone(),
        });
    }
    let body = format!("{{\"ok\":true,\"file\":\"{}\"}}", final_path.display());
    let _ = respond(stream, 200, "application/json", &body);
}

fn validate_clip(path: &Path) -> Result<(), MediaError> {
    let info = probe(path)?;
    if info.duration.is_none_or(|duration| duration.is_zero()) {
        return Err(MediaError::UnsupportedStream("empty video".to_owned()));
    }
    Ok(())
}

enum UploadError {
    Io,
    Timeout,
    Stopped,
}

fn stream_to_file(
    stream: &mut TcpStream,
    file: &mut fs::File,
    length: u64,
    leftover: Vec<u8>,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<u64, UploadError> {
    let mut remaining = length;
    let mut written = 0u64;
    let mut last_activity = Instant::now();
    if !leftover.is_empty() {
        if stop.load(Ordering::SeqCst) {
            return Err(UploadError::Stopped);
        }
        let count = (leftover.len() as u64).min(remaining) as usize;
        file.write_all(&leftover[..count])
            .map_err(|_| UploadError::Io)?;
        written += count as u64;
        remaining -= count as u64;
        progress(written);
    }
    let mut buffer = vec![0u8; 64 * 1024];
    while remaining > 0 {
        if stop.load(Ordering::SeqCst) {
            return Err(UploadError::Stopped);
        }
        let limit = remaining.min(buffer.len() as u64) as usize;
        match stream.read(&mut buffer[..limit]) {
            Ok(0) => return Ok(written),
            Ok(count) => {
                file.write_all(&buffer[..count])
                    .map_err(|_| UploadError::Io)?;
                written += count as u64;
                remaining -= count as u64;
                last_activity = Instant::now();
                progress(written);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                if last_activity.elapsed() > STREAM_IDLE_TIMEOUT {
                    return Err(UploadError::Timeout);
                }
            }
            Err(_) => return Err(UploadError::Io),
        }
    }
    Ok(written)
}

fn set_upload_progress(weak: &Weak<RuntimeShared>, bytes: u64, total: u64, uploading: bool) {
    if let Some(shared) = weak.upgrade() {
        let mut inner = shared.lock();
        inner.snapshot.uploading = uploading;
        inner.snapshot.upload_bytes = bytes;
        inner.snapshot.upload_total = total;
    }
}

fn read_head(stream: &mut TcpStream) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(position) = find_header_end(&buffer) {
            if position + 4 > MAX_HEADER_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "request headers too large",
                ));
            }
            let head = buffer[..position + 4].to_vec();
            let leftover = buffer[position + 4..].to_vec();
            return Ok((head, leftover));
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request headers too large",
            ));
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed before headers",
                ));
            }
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_headers<'a>(lines: impl Iterator<Item = &'a str>) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_owned();
        headers.insert(name, value);
    }
    headers
}

fn tokens_match(candidate: &str, token: &str) -> bool {
    if candidate.len() != token.len() {
        return false;
    }
    candidate
        .bytes()
        .zip(token.bytes())
        .fold(0u8, |acc, (left, right)| acc | (left ^ right))
        == 0
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Payload Too Large",
        422 => "Unprocessable Content",
        _ => "Internal Server Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn setup_page(host: &str, port: u16, token: &str) -> String {
    let link = format!("http://{host}:{port}/receive/{token}");
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Send clips to LapCraft</title>
<style>
body {{ margin: 0; padding: 24px; font: 16px/1.5 -apple-system, BlinkMacSystemFont, sans-serif; background: #f5f5f2; color: #111; }}
main {{ max-width: 560px; margin: 0 auto; }}
h1 {{ font-size: 24px; margin: 0 0 8px; }}
p, li {{ color: #444; }}
textarea {{ width: 100%; box-sizing: border-box; padding: 12px; font: 14px ui-monospace, Menlo, monospace; border: 1px solid #ccc; border-radius: 8px; background: #fff; resize: none; word-break: break-all; }}
button {{ margin-top: 10px; padding: 12px 18px; font: 600 16px -apple-system, BlinkMacSystemFont, sans-serif; color: #04130d; background: #34d399; border: 0; border-radius: 8px; }}
section {{ margin-top: 28px; }}
code {{ font: 14px ui-monospace, Menlo, monospace; }}
</style>
</head>
<body>
<main>
<h1>Send clips to LapCraft</h1>
<p>Copy this link and keep this phone and the computer on the same Wi-Fi. Use it with the iPhone Shortcut or with Send to computer on Android.</p>
<textarea id="link" readonly rows="2">{link}</textarea>
<button onclick="copyLink()">Copy link</button>
<p id="status" aria-live="polite"></p>
<section>
<h2>iPhone Shortcut</h2>
<ol>
<li>Open Shortcuts and create a new shortcut.</li>
<li>Open Details and turn on <strong>Show in Share Sheet</strong>. Allow Media and Files.</li>
<li>Add <strong>Get Contents of URL</strong>. Paste the link above.</li>
<li>Set Method to <strong>PUT</strong> and Request Body to <strong>File</strong>, using Shortcut Input.</li>
<li>Name it <strong>Send to LapCraft</strong>.</li>
</ol>
</section>
<section>
<h2>Android</h2>
<ol>
<li>Share a clip to <strong>LapCraft</strong>.</li>
<li>Tap <strong>Send</strong> in the <strong>Send to computer</strong> row above the laps.</li>
<li>Paste the link above and tap <strong>Send</strong>.</li>
</ol>
</section>
</main>
<script>
function copyLink() {{
  var input = document.getElementById('link');
  var status = document.getElementById('status');
  input.select();
  input.setSelectionRange(0, 99999);
  function done() {{ status.textContent = 'Copied'; }}
  if (navigator.clipboard) {{
    navigator.clipboard.writeText(input.value).then(done, legacy);
  }} else {{
    legacy();
  }}
  function legacy() {{
    try {{ document.execCommand('copy'); done(); }} catch (error) {{ status.textContent = 'Select the link and copy it'; }}
  }}
}}
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use std::net::Shutdown;
    use std::sync::atomic::AtomicU32;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_root(name: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "lapcraft-receive-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4")
    }

    fn start_test_runtime(root: &Path, token: &str, max_bytes: u64) -> (ReceiveRuntime, u16) {
        let runtime = ReceiveRuntime::new();
        runtime
            .start(ReceiveConfig {
                data_dir: root.to_path_buf(),
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                advertised_host: "127.0.0.1".to_owned(),
                token: token.to_owned(),
                max_bytes,
            })
            .unwrap();
        let port = runtime.snapshot().port.unwrap();
        (runtime, port)
    }

    fn wait_events(runtime: &ReceiveRuntime, timeout: Duration) -> Vec<ReceiveEvent> {
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        while Instant::now() < deadline {
            events.extend(runtime.take_events());
            if !events.is_empty() {
                return events;
            }
            thread::sleep(Duration::from_millis(10));
        }
        events
    }

    #[test]
    fn upload_streams_to_incoming_and_emits_event() {
        let root = temp_root("upload");
        let token = "test-token-1234567890";
        let (runtime, port) = start_test_runtime(&root, token, 10 * 1024 * 1024);
        let url = format!("http://127.0.0.1:{port}/receive/{token}");
        let bytes = fs::read(fixture()).unwrap();
        let response = ureq::put(&url).send_bytes(&bytes).unwrap();
        assert_eq!(response.status(), 200);
        let events = wait_events(&runtime, Duration::from_secs(3));
        let path = match events.as_slice() {
            [ReceiveEvent::ClipReceived { path }] => path.clone(),
            other => panic!("unexpected events: {other:?}"),
        };
        assert!(path.is_file());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            path.extension().and_then(|value| value.to_str()),
            Some("mp4")
        );
        assert!(runtime.snapshot().port.is_some());
        assert!(!runtime.snapshot().uploading);
        runtime.stop();
        assert!(!runtime.snapshot().running);
    }

    #[test]
    fn setup_page_contains_receive_link() {
        let root = temp_root("setup");
        let token = "test-token-1234567890";
        let (runtime, port) = start_test_runtime(&root, token, 1024);
        let response = ureq::get(&format!("http://127.0.0.1:{port}/pair/{token}"))
            .call()
            .unwrap();
        assert_eq!(response.status(), 200);
        let body = response.into_string().unwrap();
        assert!(body.contains(&format!("http://127.0.0.1:{port}/receive/{token}")));
        let missing = ureq::get(&format!("http://127.0.0.1:{port}/pair/wrong-token-123456"))
            .call()
            .unwrap_err();
        assert!(matches!(missing, ureq::Error::Status(404, _)));
        runtime.stop();
    }

    #[test]
    fn wrong_token_and_oversize_upload_are_rejected_without_files() {
        let root = temp_root("reject");
        let token = "test-token-1234567890";
        let (runtime, port) = start_test_runtime(&root, token, 16);
        let wrong = ureq::put(&format!(
            "http://127.0.0.1:{port}/receive/wrong-token-123456"
        ))
        .send_bytes(b"hello")
        .unwrap_err();
        assert!(matches!(wrong, ureq::Error::Status(401, _)));
        let big = ureq::put(&format!("http://127.0.0.1:{port}/receive/{token}"))
            .send_bytes(&[0u8; 32])
            .unwrap_err();
        assert!(matches!(big, ureq::Error::Status(413, _)));
        let incoming = root.join("incoming");
        let entries: Vec<_> = fs::read_dir(&incoming)
            .map(|entries| entries.flatten().collect())
            .unwrap_or_default();
        assert!(entries.is_empty());
        runtime.stop();
    }

    #[test]
    fn invalid_video_is_rejected_and_removed() {
        let root = temp_root("invalid");
        let token = "test-token-1234567890";
        let (runtime, port) = start_test_runtime(&root, token, 1024);
        let response = ureq::put(&format!("http://127.0.0.1:{port}/receive/{token}"))
            .send_bytes(b"not a video")
            .unwrap_err();
        assert!(matches!(response, ureq::Error::Status(422, _)));
        let entries: Vec<_> = fs::read_dir(root.join("incoming"))
            .map(|entries| entries.flatten().collect())
            .unwrap_or_default();
        assert!(entries.is_empty());
        assert!(!runtime.snapshot().uploading);
        runtime.stop();
    }

    #[test]
    fn truncated_upload_is_cleaned_up() {
        let root = temp_root("truncated");
        let token = "test-token-1234567890";
        let (runtime, port) = start_test_runtime(&root, token, 1024);
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "PUT /receive/{token} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 100\r\n\r\nabcde"
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 400"));
        let entries: Vec<_> = fs::read_dir(root.join("incoming"))
            .map(|entries| entries.flatten().collect())
            .unwrap_or_default();
        assert!(entries.is_empty());
        assert!(!runtime.snapshot().uploading);
        runtime.stop();
    }

    #[test]
    fn mdns_host_uses_stable_local_hostname() {
        assert_eq!(
            mdns_host_from("MacBook-Pro\n"),
            Some("MacBook-Pro.local".to_owned())
        );
        assert_eq!(
            mdns_host_from("lapcraft-box.local"),
            Some("lapcraft-box.local".to_owned())
        );
        assert_eq!(mdns_host_from(""), None);
        assert_eq!(mdns_host_from("my laptop"), None);
        assert_eq!(mdns_host_from("host.example.com"), None);
        assert_eq!(mdns_host_from("-bad"), None);
    }

    #[test]
    fn token_helpers_reuse_and_reset() {
        let secrets = MemorySecretStore::new();
        let first = ensure_receive_token(&secrets).unwrap();
        assert_eq!(ensure_receive_token(&secrets).unwrap(), first);
        assert!(valid_token(&first));
        let reset = reset_receive_token(&secrets).unwrap();
        assert_ne!(reset, first);
        assert_eq!(ensure_receive_token(&secrets).unwrap(), reset);
    }

    #[test]
    fn occupied_port_reports_error_without_running() {
        let first_root = temp_root("port-first");
        let second_root = temp_root("port-second");
        let first = ReceiveRuntime::new();
        let second = ReceiveRuntime::new();
        first
            .start(ReceiveConfig {
                data_dir: first_root,
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                advertised_host: "127.0.0.1".to_owned(),
                token: "test-token-1234567890".to_owned(),
                max_bytes: 1024,
            })
            .unwrap();
        let port = first.snapshot().port.unwrap();
        let result = second.start(ReceiveConfig {
            data_dir: second_root,
            bind_addr: SocketAddr::from(([127, 0, 0, 1], port)),
            advertised_host: "127.0.0.1".to_owned(),
            token: "test-token-1234567890".to_owned(),
            max_bytes: 1024,
        });
        assert!(result.is_err());
        let snapshot = second.snapshot();
        assert!(!snapshot.running);
        assert!(snapshot.error.is_some());
        first.stop();
    }

    #[test]
    fn settings_sync_only_starts_or_stops_by_flag() {
        let root = temp_root("settings");
        let runtime = ReceiveRuntime::new();
        let secrets = MemorySecretStore::new();
        let mut settings = Settings::default();
        sync_receive(&runtime, &settings, &root, &secrets);
        assert!(!runtime.snapshot().running);
        settings.receive_from_iphone = true;
        sync_receive(&runtime, &settings, &root, &secrets);
        assert!(runtime.snapshot().running);
        settings.receive_from_iphone = false;
        sync_receive(&runtime, &settings, &root, &secrets);
        assert!(!runtime.snapshot().running);
    }
}
