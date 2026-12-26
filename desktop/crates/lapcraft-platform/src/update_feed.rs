use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvError, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lapcraft_app::net::USER_AGENT;
use lapcraft_app::{
    BuildChannel, UpdateError, UpdateManifest, VerifiedUpdate, is_https_url, verify_update_manifest,
};
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};

pub const MAX_UPDATE_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_UPDATE_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const DOWNLOAD_CHUNK_BYTES: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
static NEXT_DOWNLOAD_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFeed {
    pub manifest: UpdateManifest,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateFeedError {
    Transport(String),
    HttpStatus(u16),
    TooLarge(u64),
    Incomplete { expected: u64, actual: u64 },
    InvalidUtf8,
    InsecureUrl(String),
    Malformed(String),
    Rejected(UpdateError),
}

impl fmt::Display for UpdateFeedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(message) => write!(formatter, "update feed request failed: {message}"),
            Self::HttpStatus(status) => write!(formatter, "update feed returned HTTP {status}"),
            Self::TooLarge(bytes) => write!(formatter, "update feed is too large: {bytes} bytes"),
            Self::Incomplete { expected, actual } => write!(
                formatter,
                "update feed ended early: expected {expected} bytes, got {actual}"
            ),
            Self::InvalidUtf8 => formatter.write_str("update feed is not valid UTF-8"),
            Self::InsecureUrl(url) => write!(formatter, "update feed URL must use HTTPS: {url}"),
            Self::Malformed(message) => write!(formatter, "malformed update feed: {message}"),
            Self::Rejected(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for UpdateFeedError {}

impl From<UpdateError> for UpdateFeedError {
    fn from(error: UpdateError) -> Self {
        Self::Rejected(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateRequest {
    pub url: String,
    pub accept: &'static str,
}

pub struct UpdateResponse {
    pub status: u16,
    pub content_length: Option<u64>,
    pub body: Box<dyn Read + Send>,
}

pub trait UpdateTransport: Send + Sync {
    fn get(&self, request: &UpdateRequest) -> Result<UpdateResponse, String>;
}

pub struct UreqUpdateTransport {
    agent: ureq::Agent,
}

impl UreqUpdateTransport {
    pub fn new() -> Self {
        Self {
            agent: ureq_agent(READ_IDLE_TIMEOUT),
        }
    }
}

fn ureq_agent(read_timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(read_timeout)
        .user_agent(USER_AGENT)
        .build()
}

impl Default for UreqUpdateTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateTransport for UreqUpdateTransport {
    fn get(&self, request: &UpdateRequest) -> Result<UpdateResponse, String> {
        let result = self
            .agent
            .get(&request.url)
            .set("Accept", request.accept)
            .call();
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
        };
        let status = response.status();
        let content_length = response
            .header("Content-Length")
            .and_then(|value| value.parse().ok());
        Ok(UpdateResponse {
            status,
            content_length,
            body: Box::new(UreqReader(response.into_reader())),
        })
    }
}

struct UreqReader(Box<dyn Read + Send + Sync>);

impl Read for UreqReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

pub fn parse_update_feed(json: &str) -> Result<UpdateFeed, UpdateFeedError> {
    if json.len() as u64 > MAX_UPDATE_FEED_BYTES {
        return Err(UpdateFeedError::TooLarge(json.len() as u64));
    }
    serde_json::from_str(json).map_err(|error| UpdateFeedError::Malformed(error.to_string()))
}

pub fn verify_update_feed(
    feed: &UpdateFeed,
    pinned_key_b64: &str,
    current_channel: BuildChannel,
    current_version: &str,
) -> Result<VerifiedUpdate, UpdateFeedError> {
    verify_update_manifest(
        &feed.manifest,
        &feed.signature,
        pinned_key_b64,
        current_channel,
        current_version,
    )
    .map_err(UpdateFeedError::Rejected)
}

pub fn fetch_and_verify_update(
    transport: &dyn UpdateTransport,
    feed_url: &str,
    pinned_key_b64: &str,
    current_channel: BuildChannel,
    current_version: &str,
) -> Result<VerifiedUpdate, UpdateFeedError> {
    if !is_https_url(feed_url) {
        return Err(UpdateFeedError::InsecureUrl(feed_url.to_owned()));
    }
    let request = UpdateRequest {
        url: feed_url.to_owned(),
        accept: "application/json",
    };
    let mut response = transport
        .get(&request)
        .map_err(UpdateFeedError::Transport)?;
    if !(200..300).contains(&response.status) {
        return Err(UpdateFeedError::HttpStatus(response.status));
    }
    if let Some(length) = response.content_length
        && length > MAX_UPDATE_FEED_BYTES
    {
        return Err(UpdateFeedError::TooLarge(length));
    }
    let bytes = read_feed_body(&mut response)?;
    let actual = bytes.len() as u64;
    if actual > MAX_UPDATE_FEED_BYTES {
        return Err(UpdateFeedError::TooLarge(actual));
    }
    if let Some(expected) = response.content_length
        && expected != actual
    {
        return Err(UpdateFeedError::Incomplete { expected, actual });
    }
    let text = String::from_utf8(bytes).map_err(|_| UpdateFeedError::InvalidUtf8)?;
    let feed = parse_update_feed(&text)?;
    verify_update_feed(&feed, pinned_key_b64, current_channel, current_version)
}

fn read_feed_body(response: &mut UpdateResponse) -> Result<Vec<u8>, UpdateFeedError> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 8192];
    let mut last_data = Instant::now();
    loop {
        match response.body.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                last_data = Instant::now();
                if bytes.len() as u64 + read as u64 > MAX_UPDATE_FEED_BYTES {
                    return Err(UpdateFeedError::TooLarge(bytes.len() as u64 + read as u64));
                }
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(error) if is_pollable_read_error(&error) => {
                if last_data.elapsed() >= READ_IDLE_TIMEOUT {
                    return Err(UpdateFeedError::Transport(
                        "update feed timed out".to_owned(),
                    ));
                }
                continue;
            }
            Err(error) => return Err(UpdateFeedError::Transport(error.to_string())),
        }
    }
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadedUpdate {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedAsset {
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateAssetError {
    Io {
        path: PathBuf,
        message: String,
    },
    Empty(PathBuf),
    TooLarge {
        path: PathBuf,
        bytes: u64,
        limit: u64,
    },
    HashMismatch {
        expected: String,
        actual: String,
    },
}

impl fmt::Display for UpdateAssetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(
                    formatter,
                    "could not read update file {}: {message}",
                    path.display()
                )
            }
            Self::Empty(path) => write!(formatter, "update file {} is empty", path.display()),
            Self::TooLarge { path, bytes, limit } => write!(
                formatter,
                "update file {} is too large: {bytes} bytes, limit {limit}",
                path.display()
            ),
            Self::HashMismatch { expected, actual } => write!(
                formatter,
                "update checksum mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for UpdateAssetError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateDownloadError {
    Transport(String),
    HttpStatus(u16),
    Cancelled,
    TooLarge { limit: u64 },
    SizeMismatch { expected: u64, actual: u64 },
    HashMismatch { expected: String, actual: String },
    InsecureUrl(String),
    Io { path: PathBuf, message: String },
    InvalidDestination(PathBuf),
}

impl fmt::Display for UpdateDownloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(message) => {
                write!(formatter, "update download failed: {message}")
            }
            Self::HttpStatus(status) => write!(formatter, "update download returned HTTP {status}"),
            Self::Cancelled => formatter.write_str("update download cancelled"),
            Self::TooLarge { limit } => {
                write!(formatter, "update download exceeds {limit} bytes")
            }
            Self::SizeMismatch { expected, actual } => write!(
                formatter,
                "update download size mismatch: expected {expected} bytes, got {actual}"
            ),
            Self::HashMismatch { expected, actual } => write!(
                formatter,
                "update checksum mismatch: expected {expected}, got {actual}"
            ),
            Self::InsecureUrl(url) => write!(formatter, "update URL must use HTTPS: {url}"),
            Self::Io { path, message } => {
                write!(
                    formatter,
                    "could not write update file {}: {message}",
                    path.display()
                )
            }
            Self::InvalidDestination(path) => {
                write!(formatter, "invalid update destination: {}", path.display())
            }
        }
    }
}

impl std::error::Error for UpdateDownloadError {}

pub fn verify_update_asset_file(
    path: &Path,
    manifest: &UpdateManifest,
) -> Result<VerifiedAsset, UpdateAssetError> {
    let metadata = fs::metadata(path).map_err(|error| UpdateAssetError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    if !metadata.is_file() {
        return Err(UpdateAssetError::Io {
            path: path.to_path_buf(),
            message: "not a regular file".to_owned(),
        });
    }
    if metadata.len() == 0 {
        return Err(UpdateAssetError::Empty(path.to_path_buf()));
    }
    if metadata.len() > MAX_UPDATE_ASSET_BYTES {
        return Err(UpdateAssetError::TooLarge {
            path: path.to_path_buf(),
            bytes: metadata.len(),
            limit: MAX_UPDATE_ASSET_BYTES,
        });
    }
    let mut file = File::open(path).map_err(|error| UpdateAssetError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let mut context = Context::new(&SHA256);
    let mut buffer = vec![0_u8; DOWNLOAD_CHUNK_BYTES];
    let mut bytes = 0_u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| UpdateAssetError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        context.update(&buffer[..read]);
    }
    let sha256 = finalize_hex(context);
    if !manifest.sha256.eq_ignore_ascii_case(&sha256) {
        return Err(UpdateAssetError::HashMismatch {
            expected: manifest.sha256.clone(),
            actual: sha256,
        });
    }
    Ok(VerifiedAsset { bytes, sha256 })
}

pub fn staged_bundle_sha256(path: &Path) -> Result<VerifiedAsset, UpdateAssetError> {
    let metadata = fs::metadata(path).map_err(|error| UpdateAssetError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    if !metadata.is_dir() {
        return Err(UpdateAssetError::Io {
            path: path.to_path_buf(),
            message: "not a directory".to_owned(),
        });
    }
    let mut context = Context::new(&SHA256);
    let mut bytes = 0_u64;
    let entries = hash_bundle_directory(path, path, &mut context, &mut bytes)?;
    if entries == 0 {
        return Err(UpdateAssetError::Empty(path.to_path_buf()));
    }
    Ok(VerifiedAsset {
        bytes,
        sha256: finalize_hex(context),
    })
}

pub fn verify_staged_bundle(
    path: &Path,
    expected_sha256: &str,
) -> Result<VerifiedAsset, UpdateAssetError> {
    let verified = staged_bundle_sha256(path)?;
    if !expected_sha256.eq_ignore_ascii_case(&verified.sha256) {
        return Err(UpdateAssetError::HashMismatch {
            expected: expected_sha256.to_owned(),
            actual: verified.sha256,
        });
    }
    Ok(verified)
}

fn hash_bundle_directory(
    root: &Path,
    directory: &Path,
    context: &mut Context,
    total_bytes: &mut u64,
) -> Result<usize, UpdateAssetError> {
    let read_dir = fs::read_dir(directory).map_err(|error| UpdateAssetError::Io {
        path: directory.to_path_buf(),
        message: error.to_string(),
    })?;
    let mut entries = Vec::new();
    for entry in read_dir {
        entries.push(entry.map_err(|error| UpdateAssetError::Io {
            path: directory.to_path_buf(),
            message: error.to_string(),
        })?);
    }
    entries.sort_by_key(|entry| entry.file_name());
    let mut count = 0_usize;
    for entry in entries {
        count += 1;
        let entry_path = entry.path();
        let relative = relative_bundle_path(root, &entry_path)?;
        let file_type = entry.file_type().map_err(|error| UpdateAssetError::Io {
            path: entry_path.clone(),
            message: error.to_string(),
        })?;
        if file_type.is_symlink() {
            let target = fs::read_link(&entry_path).map_err(|error| UpdateAssetError::Io {
                path: entry_path.clone(),
                message: error.to_string(),
            })?;
            context.update(b"link\0");
            hash_bundle_path(context, relative.as_bytes());
            let target = path_bytes(&target);
            context.update(target.len().to_string().as_bytes());
            context.update(b"\0");
            context.update(&target);
        } else if file_type.is_dir() {
            context.update(b"dir\0");
            hash_bundle_path(context, relative.as_bytes());
            count += hash_bundle_directory(root, &entry_path, context, total_bytes)?;
        } else if file_type.is_file() {
            context.update(b"file\0");
            hash_bundle_path(context, relative.as_bytes());
            let metadata = entry.metadata().map_err(|error| UpdateAssetError::Io {
                path: entry_path.clone(),
                message: error.to_string(),
            })?;
            let expected_length = metadata.len();
            context.update(expected_length.to_string().as_bytes());
            context.update(b"\0");
            let mut file = File::open(&entry_path).map_err(|error| UpdateAssetError::Io {
                path: entry_path.clone(),
                message: error.to_string(),
            })?;
            let mut buffer = vec![0_u8; DOWNLOAD_CHUNK_BYTES];
            let mut read_total = 0_u64;
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| UpdateAssetError::Io {
                        path: entry_path.clone(),
                        message: error.to_string(),
                    })?;
                if read == 0 {
                    break;
                }
                read_total += read as u64;
                *total_bytes += read as u64;
                if *total_bytes > MAX_UPDATE_ASSET_BYTES {
                    return Err(UpdateAssetError::TooLarge {
                        path: root.to_path_buf(),
                        bytes: *total_bytes,
                        limit: MAX_UPDATE_ASSET_BYTES,
                    });
                }
                context.update(&buffer[..read]);
            }
            if read_total != expected_length {
                return Err(UpdateAssetError::Io {
                    path: entry_path,
                    message: "file changed while hashing".to_owned(),
                });
            }
        } else {
            return Err(UpdateAssetError::Io {
                path: entry_path,
                message: "unsupported bundle entry".to_owned(),
            });
        }
    }
    Ok(count)
}

fn hash_bundle_path(context: &mut Context, relative: &[u8]) {
    context.update(relative.len().to_string().as_bytes());
    context.update(b"\0");
    context.update(relative);
}

fn relative_bundle_path(root: &Path, path: &Path) -> Result<String, UpdateAssetError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|error| UpdateAssetError::Io {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    Ok(relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/"))
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;

    path.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().as_bytes().to_vec()
}

pub fn download_update_asset(
    transport: &dyn UpdateTransport,
    update: &VerifiedUpdate,
    destination: &Path,
    on_progress: &mut dyn FnMut(UpdateProgress),
    is_cancelled: &dyn Fn() -> bool,
) -> Result<DownloadedUpdate, UpdateDownloadError> {
    if is_cancelled() {
        return Err(UpdateDownloadError::Cancelled);
    }
    if !is_https_url(&update.manifest.url) {
        return Err(UpdateDownloadError::InsecureUrl(
            update.manifest.url.clone(),
        ));
    }
    let partial = partial_path(destination)?;
    if let Some(parent) = destination.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| UpdateDownloadError::Io {
            path: parent.to_path_buf(),
            message: error.to_string(),
        })?;
    }
    let _ = fs::remove_file(&partial);
    let request = UpdateRequest {
        url: update.manifest.url.clone(),
        accept: "application/octet-stream",
    };
    let mut response = match transport.get(&request) {
        Ok(response) => {
            if is_cancelled() {
                return Err(UpdateDownloadError::Cancelled);
            }
            response
        }
        Err(_) if is_cancelled() => return Err(UpdateDownloadError::Cancelled),
        Err(error) => return Err(UpdateDownloadError::Transport(error)),
    };
    if !(200..300).contains(&response.status) {
        return Err(UpdateDownloadError::HttpStatus(response.status));
    }
    if let Some(length) = response.content_length
        && length > MAX_UPDATE_ASSET_BYTES
    {
        return Err(UpdateDownloadError::TooLarge {
            limit: MAX_UPDATE_ASSET_BYTES,
        });
    }
    let result = stream_asset(&mut response, &partial, update, on_progress, is_cancelled);
    let verified = match result {
        Ok(verified) => verified,
        Err(error) => {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
    };
    fs::rename(&partial, destination).map_err(|error| {
        let _ = fs::remove_file(&partial);
        UpdateDownloadError::Io {
            path: destination.to_path_buf(),
            message: error.to_string(),
        }
    })?;
    sync_parent_directory(destination)?;
    Ok(DownloadedUpdate {
        path: destination.to_path_buf(),
        bytes: verified.bytes,
        sha256: verified.sha256,
    })
}

fn stream_asset(
    response: &mut UpdateResponse,
    partial: &Path,
    update: &VerifiedUpdate,
    on_progress: &mut dyn FnMut(UpdateProgress),
    is_cancelled: &dyn Fn() -> bool,
) -> Result<VerifiedAsset, UpdateDownloadError> {
    let mut file = File::create(partial).map_err(|error| UpdateDownloadError::Io {
        path: partial.to_path_buf(),
        message: error.to_string(),
    })?;
    let mut context = Context::new(&SHA256);
    let mut buffer = vec![0_u8; DOWNLOAD_CHUNK_BYTES];
    let mut bytes = 0_u64;
    let mut last_data = Instant::now();
    loop {
        if is_cancelled() {
            return Err(UpdateDownloadError::Cancelled);
        }
        let read = match response.body.read(&mut buffer) {
            Ok(read) => read,
            Err(error) if is_pollable_read_error(&error) => {
                if is_cancelled() {
                    return Err(UpdateDownloadError::Cancelled);
                }
                if last_data.elapsed() >= READ_IDLE_TIMEOUT {
                    return Err(UpdateDownloadError::Io {
                        path: partial.to_path_buf(),
                        message: "update download timed out".to_owned(),
                    });
                }
                continue;
            }
            Err(error) => {
                return Err(UpdateDownloadError::Io {
                    path: partial.to_path_buf(),
                    message: error.to_string(),
                });
            }
        };
        if read == 0 {
            break;
        }
        if is_cancelled() {
            return Err(UpdateDownloadError::Cancelled);
        }
        last_data = Instant::now();
        bytes += read as u64;
        if bytes > MAX_UPDATE_ASSET_BYTES {
            return Err(UpdateDownloadError::TooLarge {
                limit: MAX_UPDATE_ASSET_BYTES,
            });
        }
        if let Some(expected) = response.content_length
            && bytes > expected
        {
            return Err(UpdateDownloadError::SizeMismatch {
                expected,
                actual: bytes,
            });
        }
        file.write_all(&buffer[..read])
            .map_err(|error| UpdateDownloadError::Io {
                path: partial.to_path_buf(),
                message: error.to_string(),
            })?;
        context.update(&buffer[..read]);
        on_progress(UpdateProgress {
            downloaded: bytes,
            total: response.content_length,
        });
    }
    if is_cancelled() {
        return Err(UpdateDownloadError::Cancelled);
    }
    if let Some(expected) = response.content_length
        && bytes != expected
    {
        return Err(UpdateDownloadError::SizeMismatch {
            expected,
            actual: bytes,
        });
    }
    file.flush().map_err(|error| UpdateDownloadError::Io {
        path: partial.to_path_buf(),
        message: error.to_string(),
    })?;
    file.sync_all().map_err(|error| UpdateDownloadError::Io {
        path: partial.to_path_buf(),
        message: error.to_string(),
    })?;
    let sha256 = finalize_hex(context);
    if !update.manifest.sha256.eq_ignore_ascii_case(&sha256) {
        return Err(UpdateDownloadError::HashMismatch {
            expected: update.manifest.sha256.clone(),
            actual: sha256,
        });
    }
    Ok(VerifiedAsset { bytes, sha256 })
}

fn partial_path(destination: &Path) -> Result<PathBuf, UpdateDownloadError> {
    let name = destination
        .file_name()
        .ok_or_else(|| UpdateDownloadError::InvalidDestination(destination.to_path_buf()))?;
    let id = NEXT_DOWNLOAD_ID.fetch_add(1, Ordering::Relaxed);
    let mut partial = name.to_os_string();
    partial.push(format!(".{}.{id}.partial", std::process::id()));
    Ok(destination.with_file_name(partial))
}

fn finalize_hex(context: Context) -> String {
    let digest = context.finish();
    let mut hex = String::with_capacity(digest.as_ref().len() * 2);
    for byte in digest.as_ref() {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

fn is_pollable_read_error(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

#[cfg(unix)]
fn sync_parent_directory(path: &Path) -> Result<(), UpdateDownloadError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let directory = File::open(parent).map_err(|error| UpdateDownloadError::Io {
        path: parent.to_path_buf(),
        message: error.to_string(),
    })?;
    directory
        .sync_all()
        .map_err(|error| UpdateDownloadError::Io {
            path: parent.to_path_buf(),
            message: error.to_string(),
        })
}

#[cfg(not(unix))]
fn sync_parent_directory(path: &Path) -> Result<(), UpdateDownloadError> {
    let _ = path;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateDownloadEvent {
    Progress(UpdateProgress),
    Finished(Result<DownloadedUpdate, UpdateDownloadError>),
}

struct DownloadShared {
    progress: Option<UpdateProgress>,
    finished: Option<Result<DownloadedUpdate, UpdateDownloadError>>,
}

pub struct UpdateDownloadHandle {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    shared: Arc<Mutex<DownloadShared>>,
    wake: Receiver<()>,
}

impl UpdateDownloadHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn try_recv(&self) -> Option<UpdateDownloadEvent> {
        next_download_event(&self.shared)
    }

    pub fn is_finished(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .finished
            .is_some()
    }

    pub fn recv(&self) -> Result<UpdateDownloadEvent, RecvError> {
        loop {
            if let Some(event) = self.try_recv() {
                return Ok(event);
            }
            self.wake.recv()?;
        }
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<UpdateDownloadEvent, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(event) = self.try_recv() {
                return Ok(event);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            match self.wake.recv_timeout(remaining) {
                Ok(()) => continue,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(event) = self.try_recv() {
                        return Ok(event);
                    }
                    return Err(RecvTimeoutError::Timeout);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return match self.try_recv() {
                        Some(event) => Ok(event),
                        None => Err(RecvTimeoutError::Disconnected),
                    };
                }
            }
        }
    }

    pub fn join(mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for UpdateDownloadHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        let _ = self.join.take();
    }
}

fn next_download_event(shared: &Mutex<DownloadShared>) -> Option<UpdateDownloadEvent> {
    let mut shared = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(progress) = shared.progress.take() {
        return Some(UpdateDownloadEvent::Progress(progress));
    }
    shared.finished.take().map(UpdateDownloadEvent::Finished)
}

fn signal_download_wake(wake: &std::sync::mpsc::SyncSender<()>) {
    let _ = wake.try_send(());
}

pub fn start_update_download(
    transport: Arc<dyn UpdateTransport>,
    update: VerifiedUpdate,
    destination: PathBuf,
) -> UpdateDownloadHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let shared = Arc::new(Mutex::new(DownloadShared {
        progress: None,
        finished: None,
    }));
    let thread_shared = Arc::clone(&shared);
    let (wake, wake_rx) = sync_channel(1);
    let progress_wake = wake.clone();
    let finish_wake = wake;
    let join = thread::spawn(move || {
        let result = download_update_asset(
            transport.as_ref(),
            &update,
            &destination,
            &mut |progress| {
                let mut shared = thread_shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                shared.progress = Some(progress);
                drop(shared);
                signal_download_wake(&progress_wake);
            },
            &|| thread_cancel.load(Ordering::SeqCst),
        );
        let mut shared = thread_shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        shared.finished = Some(result);
        drop(shared);
        signal_download_wake(&finish_wake);
    });
    UpdateDownloadHandle {
        cancel,
        join: Some(join),
        shared,
        wake: wake_rx,
    }
}
