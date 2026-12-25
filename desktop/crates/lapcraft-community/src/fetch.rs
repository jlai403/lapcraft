use lapcraft_formats::{LapOrigin, LapRecord};
use sha2::{Digest, Sha256};

use crate::api::CommunityApi;
use crate::dto::record_of;
use crate::error::CommunityError;

#[derive(Clone, Debug, PartialEq)]
pub struct FetchedLap {
    pub id: String,
    pub record: LapRecord,
    pub telemetry: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchReport {
    pub id: String,
    pub already_present: bool,
    pub record: Option<LapRecord>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

pub fn fetch_lap<A: CommunityApi + ?Sized>(
    api: &A,
    server_id: &str,
) -> Result<FetchedLap, CommunityError> {
    let metadata = api.fetch_metadata(server_id)?;
    let reference = metadata
        .telemetry
        .as_ref()
        .ok_or_else(|| CommunityError::Failed("This lap has no telemetry.".to_owned()))?;
    let telemetry = api.fetch_telemetry(server_id)?;
    if telemetry.len() as u64 != reference.bytes {
        return Err(CommunityError::Failed(
            "The telemetry size does not match the server's record.".to_owned(),
        ));
    }
    if sha256_hex(&telemetry) != reference.sha256 {
        return Err(CommunityError::Failed(
            "The telemetry did not match its checksum.".to_owned(),
        ));
    }
    let record = record_of(&metadata);
    if record.origin != LapOrigin::Fetched {
        return Err(CommunityError::Failed(
            "The server returned an unreadable lap.".to_owned(),
        ));
    }
    Ok(FetchedLap {
        id: metadata.id,
        record,
        telemetry,
    })
}
