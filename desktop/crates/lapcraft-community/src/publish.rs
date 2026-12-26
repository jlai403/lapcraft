use std::fmt;
use std::str::FromStr;

use lapcraft_formats::{LapOrigin, LapRecord, validate_record};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::CommunityApi;
use crate::dto::{FieldIssue, LapMetadata};
use crate::error::CommunityError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedLap {
    pub id: String,
    pub published_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishKey(String);

impl PublishKey {
    pub fn generate() -> Self {
        Self(format!("lap-{}", Uuid::new_v4()))
    }

    pub fn from_id(value: impl Into<String>) -> Result<Self, CommunityError> {
        let value = value.into();
        if valid_lap_id(&value) {
            Ok(Self(value))
        } else {
            Err(CommunityError::Failed(
                "The lap id is not valid.".to_owned(),
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PublishKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for PublishKey {
    type Err = CommunityError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_id(value)
    }
}

pub fn valid_lap_id(value: &str) -> bool {
    if value.is_empty() || value.len() > 64 || value.contains("..") {
        return false;
    }
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub fn publish_lap<A: CommunityApi + ?Sized>(
    api: &A,
    record: &LapRecord,
    key: &PublishKey,
    telemetry: &[u8],
) -> Result<PublishedLap, CommunityError> {
    if record.origin == LapOrigin::Fetched {
        return Err(CommunityError::Refused {
            code: "forbidden".to_owned(),
            reason: None,
        });
    }
    if record.published.is_some() {
        return Err(CommunityError::Refused {
            code: "conflict".to_owned(),
            reason: None,
        });
    }
    if telemetry.is_empty() {
        return Err(CommunityError::Failed(
            "This lap has no telemetry to publish.".to_owned(),
        ));
    }
    if let Err(reason) = validate_record(record) {
        return Err(CommunityError::Validation {
            fields: vec![FieldIssue {
                field: "lap".to_owned(),
                code: reason,
            }],
            reason: None,
        });
    }

    match api.create_draft(record, key.as_str()) {
        Ok(()) => {}
        Err(error) if is_conflict(&error) => match api.publish_status(key.as_str()) {
            Ok(status) if status.state == "published" => {
                return Ok(published_from_metadata(status));
            }
            Ok(status) if status.state == "draft" || status.state == "stored" => {}
            Ok(_) => return Err(error),
            Err(status_error) => return Err(status_error),
        },
        Err(error) => return Err(error),
    }

    if let Err(error) = api.upload_telemetry(record, key.as_str(), telemetry) {
        if is_conflict(&error) {
            match api.publish_status(key.as_str()) {
                Ok(status) if status.state == "published" => {
                    return Ok(published_from_metadata(status));
                }
                Ok(status) if status.state == "stored" => {}
                Ok(_) => return Err(error),
                Err(status_error) => return Err(status_error),
            }
        } else {
            return Err(error);
        }
    }

    match api.publish(key.as_str()) {
        Ok(published) => Ok(published),
        Err(error) if is_conflict(&error) => match api.publish_status(key.as_str()) {
            Ok(status) if status.state == "published" => Ok(published_from_metadata(status)),
            Ok(_) => Err(error),
            Err(status_error) => Err(status_error),
        },
        Err(error) => Err(error),
    }
}

fn is_conflict(error: &CommunityError) -> bool {
    error.code() == Some("conflict")
}

fn published_from_metadata(status: LapMetadata) -> PublishedLap {
    PublishedLap {
        id: status.id,
        published_at: status.published_at,
    }
}
