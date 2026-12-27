use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub fixtures: Vec<FixtureRef>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureRef {
    pub id: String,
    pub area: String,
    pub path: String,
    pub sha256: String,
}

#[derive(Debug)]
pub enum ConformanceError {
    Io {
        path: PathBuf,
        source: io::Error,
    },
    MalformedJson(String),
    UnsupportedSchemaVersion(u32),
    DuplicateId(String),
    InvalidHash {
        id: String,
        value: String,
    },
    UnknownFixture(String),
    HashMismatch {
        id: String,
        expected: String,
        actual: String,
    },
}

impl fmt::Display for ConformanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::MalformedJson(message) => write!(f, "malformed conformance manifest: {message}"),
            Self::UnsupportedSchemaVersion(version) => {
                write!(f, "unsupported conformance schema version {version}")
            }
            Self::DuplicateId(id) => write!(f, "duplicate fixture id {id}"),
            Self::InvalidHash { id, value } => {
                write!(f, "fixture {id} has a non-canonical sha256 {value}")
            }
            Self::UnknownFixture(id) => write!(f, "unknown fixture id {id}"),
            Self::HashMismatch {
                id,
                expected,
                actual,
            } => write!(
                f,
                "fixture {id} hash mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for ConformanceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub fn conformance_root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../conformance"))
}

pub fn manifest() -> Result<Manifest, ConformanceError> {
    let path = conformance_root().join("manifest.json");
    let text = read_text(&path)?;
    let manifest: Manifest = serde_json::from_str(&text)
        .map_err(|error| ConformanceError::MalformedJson(error.to_string()))?;
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(ConformanceError::UnsupportedSchemaVersion(
            manifest.schema_version,
        ));
    }
    let mut ids = HashSet::new();
    for fixture in &manifest.fixtures {
        if !ids.insert(fixture.id.as_str()) {
            return Err(ConformanceError::DuplicateId(fixture.id.clone()));
        }
        if !is_canonical_sha256(&fixture.sha256) {
            return Err(ConformanceError::InvalidHash {
                id: fixture.id.clone(),
                value: fixture.sha256.clone(),
            });
        }
    }
    Ok(manifest)
}

pub fn fixture_bytes(id: &str) -> Result<Vec<u8>, ConformanceError> {
    let manifest = manifest()?;
    let fixture = manifest
        .fixtures
        .iter()
        .find(|fixture| fixture.id == id)
        .ok_or_else(|| ConformanceError::UnknownFixture(id.to_owned()))?;
    let path = conformance_root().join(&fixture.path);
    let bytes = fs::read(&path).map_err(|source| ConformanceError::Io {
        path: path.clone(),
        source,
    })?;
    let actual = sha256_hex(&bytes);
    if actual != fixture.sha256 {
        return Err(ConformanceError::HashMismatch {
            id: fixture.id.clone(),
            expected: fixture.sha256.clone(),
            actual,
        });
    }
    Ok(bytes)
}

fn read_text(path: &Path) -> Result<String, ConformanceError> {
    fs::read_to_string(path).map_err(|source| ConformanceError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn is_canonical_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_manifest_entry_hashes_to_its_recorded_value() {
        let manifest = manifest().expect("manifest should load");
        assert!(
            !manifest.fixtures.is_empty(),
            "manifest should list at least one fixture"
        );
        for entry in &manifest.fixtures {
            let bytes = fixture_bytes(&entry.id)
                .unwrap_or_else(|error| panic!("fixture {} should load: {error}", entry.id));
            assert_eq!(sha256_hex(&bytes), entry.sha256, "fixture {}", entry.id);
        }
    }
}
