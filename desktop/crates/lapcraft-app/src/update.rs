use std::fmt;
use std::ops::Deref;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::build_channel::{BuildChannel, BuildInfo};

pub const UPDATE_CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateUnavailableReason {
    MissingSigningKey,
    MissingFeed,
    InsecureFeed,
}

impl UpdateUnavailableReason {
    pub fn message(self, channel: BuildChannel) -> String {
        match self {
            Self::MissingSigningKey => format!(
                "Updates are unavailable in this {channel} build because no update signing key is configured"
            ),
            Self::MissingFeed => format!(
                "Updates are unavailable in this {channel} build because no update feed is configured"
            ),
            Self::InsecureFeed => format!(
                "Updates are unavailable in this {channel} build because the update feed must use HTTPS"
            ),
        }
    }
}

pub fn update_unavailable_reason(build: &BuildInfo) -> Option<UpdateUnavailableReason> {
    if build.public_key_b64.trim().is_empty() {
        return Some(UpdateUnavailableReason::MissingSigningKey);
    }
    if build.update_feed_url.trim().is_empty() {
        return Some(UpdateUnavailableReason::MissingFeed);
    }
    if !is_https_url(build.update_feed_url) {
        return Some(UpdateUnavailableReason::InsecureFeed);
    }
    None
}

pub fn update_check_due(last_checked_ms: i64, now_ms: i64) -> bool {
    last_checked_ms <= 0 || now_ms.saturating_sub(last_checked_ms) >= UPDATE_CHECK_INTERVAL_MS
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking { manual: bool },
    UpToDate,
    Available,
    Downloading { downloaded: u64, total: Option<u64> },
    Installing,
    Installed { version: String },
    PackageManagerOwned { version: String, manager: String },
    Failed { message: String },
}

impl UpdateStatus {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking { .. } | Self::Downloading { .. } | Self::Installing
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckCompletion {
    UpToDate,
    Available(VerifiedUpdate),
    Failed { manual: bool, message: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCoordinator {
    status: UpdateStatus,
    offer: Option<VerifiedUpdate>,
}

impl UpdateCoordinator {
    pub fn new() -> Self {
        Self {
            status: UpdateStatus::Idle,
            offer: None,
        }
    }

    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    pub fn offer(&self) -> Option<&VerifiedUpdate> {
        self.offer.as_ref()
    }

    pub fn begin_check(&mut self, manual: bool) -> bool {
        if self.status.is_busy() {
            return false;
        }
        self.status = UpdateStatus::Checking { manual };
        true
    }

    pub fn finish_check(
        &mut self,
        result: Result<Option<VerifiedUpdate>, String>,
    ) -> UpdateCheckCompletion {
        let manual = matches!(self.status, UpdateStatus::Checking { manual: true });
        match result {
            Ok(Some(update)) => {
                self.status = UpdateStatus::Available;
                self.offer = Some(update.clone());
                UpdateCheckCompletion::Available(update)
            }
            Ok(None) => {
                self.status = UpdateStatus::UpToDate;
                self.offer = None;
                UpdateCheckCompletion::UpToDate
            }
            Err(message) => {
                self.status = if manual {
                    UpdateStatus::Failed {
                        message: message.clone(),
                    }
                } else {
                    UpdateStatus::Idle
                };
                self.offer = None;
                UpdateCheckCompletion::Failed { manual, message }
            }
        }
    }

    pub fn later(&mut self) {
        if matches!(self.status, UpdateStatus::Available) {
            self.status = UpdateStatus::Idle;
            self.offer = None;
        }
    }

    pub fn begin_download(&mut self) -> bool {
        if !matches!(self.status, UpdateStatus::Available) || self.offer.is_none() {
            return false;
        }
        self.status = UpdateStatus::Downloading {
            downloaded: 0,
            total: None,
        };
        true
    }

    pub fn update_download_progress(&mut self, downloaded: u64, total: Option<u64>) {
        if matches!(self.status, UpdateStatus::Downloading { .. }) {
            self.status = UpdateStatus::Downloading { downloaded, total };
        }
    }

    pub fn cancel_download(&mut self) {
        if matches!(self.status, UpdateStatus::Downloading { .. }) {
            self.status = UpdateStatus::Idle;
            self.offer = None;
        }
    }

    pub fn fail_download(&mut self, message: String) {
        if matches!(self.status, UpdateStatus::Downloading { .. }) {
            self.status = UpdateStatus::Failed { message };
            self.offer = None;
        }
    }

    pub fn begin_install(&mut self) -> bool {
        if !matches!(self.status, UpdateStatus::Downloading { .. }) || self.offer.is_none() {
            return false;
        }
        self.status = UpdateStatus::Installing;
        true
    }

    pub fn fail_install(&mut self, message: String) {
        if matches!(self.status, UpdateStatus::Installing) {
            self.status = UpdateStatus::Failed { message };
            self.offer = None;
        }
    }

    pub fn fail_offer(&mut self, message: String) {
        if matches!(self.status, UpdateStatus::Available) {
            self.status = UpdateStatus::Failed { message };
            self.offer = None;
        }
    }

    pub fn finish_package_manager(&mut self, manager: String) {
        if matches!(
            self.status,
            UpdateStatus::Available | UpdateStatus::Installing
        ) {
            let version = self
                .offer
                .as_ref()
                .map_or_else(String::new, |update| update.version.clone());
            self.status = UpdateStatus::PackageManagerOwned { version, manager };
            self.offer = None;
        }
    }

    pub fn finish_installed(&mut self) {
        if matches!(self.status, UpdateStatus::Installing) {
            let version = self
                .offer
                .as_ref()
                .map_or_else(String::new, |update| update.version.clone());
            self.status = UpdateStatus::Installed { version };
            self.offer = None;
        }
    }
}

impl Default for UpdateCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub channel: BuildChannel,
    pub version: String,
    pub build: u64,
    pub url: String,
    pub notes: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged_sha256: Option<String>,
}

impl UpdateManifest {
    pub fn canonical_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("update manifest serializes")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub manifest: UpdateManifest,
    pub parsed_version: Version,
}

impl Deref for VerifiedUpdate {
    type Target = UpdateManifest;

    fn deref(&self) -> &Self::Target {
        &self.manifest
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    InvalidKey,
    InvalidSignature,
    InvalidVersion(String),
    ChannelMismatch {
        expected: BuildChannel,
        found: BuildChannel,
    },
    NotNewer {
        current: String,
        candidate: String,
    },
    InvalidHash(String),
    InsecureUrl(String),
    InvalidManifest(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => formatter.write_str("malformed update public key"),
            Self::InvalidSignature => formatter.write_str("update signature did not verify"),
            Self::InvalidVersion(version) => {
                write!(formatter, "malformed update version: {version}")
            }
            Self::ChannelMismatch { expected, found } => write!(
                formatter,
                "update channel {found} does not match this build channel {expected}"
            ),
            Self::NotNewer { current, candidate } => write!(
                formatter,
                "update version {candidate} is not newer than {current}"
            ),
            Self::InvalidHash(hash) => write!(formatter, "malformed update hash: {hash}"),
            Self::InsecureUrl(url) => write!(formatter, "update URL must use HTTPS: {url}"),
            Self::InvalidManifest(message) => {
                write!(formatter, "malformed update manifest: {message}")
            }
        }
    }
}

impl std::error::Error for UpdateError {}

pub fn parse_update_manifest(json: &str) -> Result<UpdateManifest, UpdateError> {
    serde_json::from_str(json).map_err(|error| UpdateError::InvalidManifest(error.to_string()))
}

pub fn verify_update_manifest(
    manifest: &UpdateManifest,
    signature_b64: &str,
    pinned_key_b64: &str,
    current_channel: BuildChannel,
    current_version: &str,
) -> Result<VerifiedUpdate, UpdateError> {
    let key = decode_key(pinned_key_b64)?;
    let manifest_version = Version::parse(&manifest.version)
        .map_err(|_| UpdateError::InvalidVersion(manifest.version.clone()))?;
    let current = Version::parse(current_version)
        .map_err(|_| UpdateError::InvalidVersion(current_version.to_owned()))?;
    let signature = decode_signature(signature_b64)?;
    let canonical = manifest.canonical_bytes();
    UnparsedPublicKey::new(&ED25519, key.as_slice())
        .verify(&canonical, &signature)
        .map_err(|_| UpdateError::InvalidSignature)?;
    if !valid_sha256(&manifest.sha256) {
        return Err(UpdateError::InvalidHash(manifest.sha256.clone()));
    }
    if let Some(staged_sha256) = &manifest.staged_sha256
        && !valid_sha256(staged_sha256)
    {
        return Err(UpdateError::InvalidHash(staged_sha256.clone()));
    }
    if !is_https_url(&manifest.url) {
        return Err(UpdateError::InsecureUrl(manifest.url.clone()));
    }
    if manifest.channel != current_channel {
        return Err(UpdateError::ChannelMismatch {
            expected: current_channel,
            found: manifest.channel,
        });
    }
    if manifest_version <= current {
        return Err(UpdateError::NotNewer {
            current: current_version.to_owned(),
            candidate: manifest.version.clone(),
        });
    }
    Ok(VerifiedUpdate {
        manifest: manifest.clone(),
        parsed_version: manifest_version,
    })
}

fn decode_key(pinned_key_b64: &str) -> Result<Vec<u8>, UpdateError> {
    let key = STANDARD
        .decode(pinned_key_b64.trim())
        .map_err(|_| UpdateError::InvalidKey)?;
    if key.len() != 32 {
        return Err(UpdateError::InvalidKey);
    }
    Ok(key)
}

fn decode_signature(signature_b64: &str) -> Result<Vec<u8>, UpdateError> {
    let signature = STANDARD
        .decode(signature_b64.trim())
        .map_err(|_| UpdateError::InvalidSignature)?;
    if signature.len() != 64 {
        return Err(UpdateError::InvalidSignature);
    }
    Ok(signature)
}

fn valid_sha256(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_https_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") || url.chars().any(char::is_whitespace) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.starts_with(':')
}
