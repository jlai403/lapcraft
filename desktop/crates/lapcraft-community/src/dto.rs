use std::collections::BTreeMap;

use lapcraft_formats::{EventKind, EventTag, LapOrigin, LapRecord, PublishedRef, TyreCompound};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub email: String,
    pub psn: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoardSort {
    #[default]
    Fastest,
    Newest,
}

impl BoardSort {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Fastest => "fastest",
            Self::Newest => "newest",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardLap {
    pub id: String,
    pub lap_time_ms: i32,
    pub track_id: String,
    pub track_label: String,
    pub car_name: String,
    pub driver_psn_id: Option<String>,
    pub driver_country: Option<String>,
    pub captured_at: String,
    pub published_at: Option<String>,
    pub event: Option<EventTag>,
    pub has_clip: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardPage {
    pub laps: Vec<BoardLap>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipTicket {
    pub upload_id: String,
    pub part_bytes: u32,
    pub max_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipPart {
    pub part_number: u32,
    pub etag: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelemetryRef {
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LapMetadata {
    pub id: String,
    pub state: String,
    pub check_status: String,
    pub check_reason: Option<String>,
    pub lap_time_ms: i32,
    pub span_ms: i64,
    pub sample_rate_hz: i32,
    pub track_id: String,
    pub track_label: String,
    pub car_code: i32,
    pub car_name: String,
    pub driver_psn_id: Option<String>,
    pub driver_country: Option<String>,
    pub captured_at: String,
    pub tyre: Option<String>,
    pub tcs: Option<i32>,
    pub brake_balance: Option<i32>,
    pub event: Option<EventTag>,
    pub telemetry: Option<TelemetryRef>,
    pub published_at: Option<String>,
}

impl LapMetadata {
    pub fn into_record(self) -> LapRecord {
        record_of(&self)
    }
}

pub fn record_of(lap: &LapMetadata) -> LapRecord {
    LapRecord {
        schema_version: 3,
        captured_at: lap.captured_at.clone(),
        lap_time_ms: lap.lap_time_ms,
        lap_time_source: lapcraft_formats::LapTimeSource::Reported,
        track_id: lap.track_id.clone(),
        track_label: lap.track_label.clone(),
        car_code: lap.car_code,
        car_name: lap.car_name.clone(),
        start_tick_nanos: 0,
        end_tick_nanos: lap.span_ms * 1_000_000,
        sample_rate_hz: lap.sample_rate_hz,
        lead_in_ms: 0,
        driver_psn_id: lap.driver_psn_id.clone(),
        driver_country: lap.driver_country.clone(),
        event: lap.event.clone(),
        tyre: lap.tyre.as_deref().and_then(TyreCompound::from_code),
        tcs: lap.tcs,
        brake_balance: lap.brake_balance,
        lap_count: 0,
        origin: LapOrigin::Fetched,
        published: Some(PublishedRef {
            id: lap.id.clone(),
            published_at: lap.published_at.clone(),
        }),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventBody {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

impl EventBody {
    fn from_tag(tag: &EventTag) -> Self {
        Self {
            id: tag.id.clone(),
            kind: tag.kind.wire().to_owned(),
            label: tag.label.clone(),
            start_ms: tag.start_ms,
            end_ms: tag.end_ms,
        }
    }

    fn to_tag(&self) -> EventTag {
        EventTag {
            id: self.id.clone(),
            kind: EventKind::from_wire(&self.kind),
            label: self.label.clone(),
            series: None,
            round: None,
            car_class: None,
            auto: false,
            start_ms: self.start_ms,
            end_ms: self.end_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtpBody {
    pub email: String,
    #[serde(rename = "type")]
    pub kind: String,
}

impl OtpBody {
    pub fn sign_in(email: &str) -> Self {
        Self {
            email: email.to_owned(),
            kind: "sign-in".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInBody {
    pub email: String,
    pub otp: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInResponseBody {
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountBody {
    pub id: String,
    pub email: String,
    #[serde(default)]
    pub psn: Option<String>,
}

impl AccountBody {
    pub fn profile(&self) -> AccountProfile {
        AccountProfile {
            email: self.email.clone(),
            psn: self.psn.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsnBody {
    pub psn: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBody {
    pub settings: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsResponse {
    pub settings: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftBody {
    pub id: String,
    pub captured_at: String,
    pub lap_time_ms: i32,
    pub sample_rate_hz: i32,
    pub track_id: String,
    pub track_label: String,
    pub car_code: i32,
    pub car_name: String,
    pub driver_psn_id: Option<String>,
    #[serde(default)]
    pub driver_country: Option<String>,
    pub tyre: Option<String>,
    pub tcs: Option<i32>,
    pub brake_balance: Option<i32>,
    pub event: Option<EventBody>,
}

pub fn draft_body(record: &LapRecord, server_id: &str) -> DraftBody {
    DraftBody {
        id: server_id.to_owned(),
        captured_at: record.captured_at.clone(),
        lap_time_ms: record.lap_time_ms,
        sample_rate_hz: record.sample_rate_hz,
        track_id: record.track_id.clone(),
        track_label: record.track_label.clone(),
        car_code: record.car_code,
        car_name: record.car_name.clone(),
        driver_psn_id: record.driver_psn_id.clone(),
        driver_country: record.driver_country.clone(),
        tyre: record.tyre.map(|tyre| tyre.code().to_owned()),
        tcs: record.tcs,
        brake_balance: record.brake_balance,
        event: record.event.as_ref().map(EventBody::from_tag),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdBody {
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckBody {
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryBody {
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LapBody {
    pub id: String,
    pub state: String,
    pub check: CheckBody,
    pub lap_time_ms: i32,
    pub span_ms: i64,
    pub sample_rate_hz: i32,
    pub track_id: String,
    pub track_label: String,
    pub car_code: i32,
    pub car_name: String,
    pub driver_psn_id: Option<String>,
    #[serde(default)]
    pub driver_country: Option<String>,
    pub captured_at: String,
    pub tyre: Option<String>,
    pub tcs: Option<i32>,
    pub brake_balance: Option<i32>,
    pub event: Option<EventBody>,
    pub telemetry: Option<TelemetryBody>,
    pub published_at: Option<String>,
}

impl LapBody {
    pub fn metadata(self) -> LapMetadata {
        LapMetadata {
            id: self.id,
            state: self.state,
            check_status: self.check.status,
            check_reason: self.check.reason,
            lap_time_ms: self.lap_time_ms,
            span_ms: self.span_ms,
            sample_rate_hz: self.sample_rate_hz,
            track_id: self.track_id,
            track_label: self.track_label,
            car_code: self.car_code,
            car_name: self.car_name,
            driver_psn_id: self.driver_psn_id,
            driver_country: self.driver_country,
            captured_at: self.captured_at,
            tyre: self.tyre,
            tcs: self.tcs,
            brake_balance: self.brake_balance,
            event: self.event.as_ref().map(EventBody::to_tag),
            telemetry: self.telemetry.map(|telemetry| TelemetryRef {
                sha256: telemetry.sha256,
                bytes: telemetry.bytes,
            }),
            published_at: self.published_at,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardLapBody {
    pub id: String,
    pub lap_time_ms: i32,
    pub track_id: String,
    pub track_label: String,
    pub car_name: String,
    pub driver_psn_id: Option<String>,
    #[serde(default)]
    pub driver_country: Option<String>,
    pub captured_at: String,
    pub published_at: Option<String>,
    pub event: Option<EventBody>,
    pub has_clip: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardResponse {
    pub laps: Vec<BoardLapBody>,
    #[serde(default)]
    pub next: Option<String>,
}

impl BoardResponse {
    pub fn page(self) -> BoardPage {
        BoardPage {
            laps: self
                .laps
                .into_iter()
                .map(|lap| BoardLap {
                    id: lap.id,
                    lap_time_ms: lap.lap_time_ms,
                    track_id: lap.track_id,
                    track_label: lap.track_label,
                    car_name: lap.car_name,
                    driver_psn_id: lap.driver_psn_id,
                    driver_country: lap.driver_country,
                    captured_at: lap.captured_at,
                    published_at: lap.published_at,
                    event: lap.event.as_ref().map(EventBody::to_tag),
                    has_clip: lap.has_clip,
                })
                .collect(),
            next: self.next,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldIssue {
    pub field: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemBody {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldIssue>,
    #[serde(default)]
    pub current: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub retry_after_sec: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipStartBody {
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipTicketBody {
    pub upload_id: String,
    pub part_bytes: u32,
    pub max_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipPartBody {
    pub part_number: u32,
    pub etag: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipCompleteBody {
    pub upload_id: String,
    pub bytes: u64,
    pub parts: Vec<ClipPartBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipReceiptBody {
    pub bytes: u64,
}
