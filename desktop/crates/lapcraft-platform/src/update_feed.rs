use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lapcraft_app::net::USER_AGENT;
use lapcraft_app::{
    BuildChannel, UpdateError, UpdateManifest, VerifiedUpdate, verify_update_manifest,
};
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};

pub const MAX_UPDATE_FEED_BYTES: u64 = 1024 * 1024;
pub const MAX_UPDATE_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const DOWNLOAD_CHUNK_BYTES: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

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
            agent: ureq::AgentBuilder::new()
                .timeout_connect(TIMEOUT)
                .timeout_read(TIMEOUT)
                .user_agent(USER_AGENT)
                .build(),
        }
    }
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
    let mut bytes = Vec::new();
    response
        .body
        .by_ref()
        .take(MAX_UPDATE_FEED_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| UpdateFeedError::Transport(error.to_string()))?;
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
    let mut response = transport
        .get(&request)
        .map_err(UpdateDownloadError::Transport)?;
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
    loop {
        if is_cancelled() {
            return Err(UpdateDownloadError::Cancelled);
        }
        let read = response
            .body
            .read(&mut buffer)
            .map_err(|error| UpdateDownloadError::Io {
                path: partial.to_path_buf(),
                message: error.to_string(),
            })?;
        if read == 0 {
            break;
        }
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
    let mut partial = name.to_os_string();
    partial.push(".partial");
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateDownloadEvent {
    Progress(UpdateProgress),
    Finished(Result<DownloadedUpdate, UpdateDownloadError>),
}

pub struct UpdateDownloadHandle {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub events: Receiver<UpdateDownloadEvent>,
}

impl UpdateDownloadHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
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
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn start_update_download(
    transport: Arc<dyn UpdateTransport>,
    update: VerifiedUpdate,
    destination: PathBuf,
) -> UpdateDownloadHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let (sender, events) = channel();
    let progress_sender = sender.clone();
    let join = thread::spawn(move || {
        let result = download_update_asset(
            transport.as_ref(),
            &update,
            &destination,
            &mut |progress| {
                let _ = progress_sender.send(UpdateDownloadEvent::Progress(progress));
            },
            &|| thread_cancel.load(Ordering::SeqCst),
        );
        let _ = sender.send(UpdateDownloadEvent::Finished(result));
    });
    UpdateDownloadHandle {
        cancel,
        join: Some(join),
        events,
    }
}
