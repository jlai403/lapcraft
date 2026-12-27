use serde::{Deserialize, Serialize};

pub use lapcraft_domain::LapTimeSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TyreCompound {
    #[serde(rename = "CH")]
    ComfortHard,
    #[serde(rename = "CM")]
    ComfortMedium,
    #[serde(rename = "CS")]
    ComfortSoft,
    #[serde(rename = "SH")]
    SportsHard,
    #[serde(rename = "SM")]
    SportsMedium,
    #[serde(rename = "SS")]
    SportsSoft,
    #[serde(rename = "RH")]
    RacingHard,
    #[serde(rename = "RM")]
    RacingMedium,
    #[serde(rename = "RS")]
    RacingSoft,
    #[serde(rename = "IM")]
    Intermediate,
    #[serde(rename = "W")]
    Wet,
    #[serde(rename = "D")]
    Dirt,
    #[serde(rename = "SN")]
    Snow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TyreTier {
    Hard,
    Medium,
    Soft,
    Intermediate,
    Wet,
    Dirt,
    Snow,
}

impl TyreCompound {
    pub const ALL: [Self; 13] = [
        Self::ComfortHard,
        Self::ComfortMedium,
        Self::ComfortSoft,
        Self::SportsHard,
        Self::SportsMedium,
        Self::SportsSoft,
        Self::RacingHard,
        Self::RacingMedium,
        Self::RacingSoft,
        Self::Intermediate,
        Self::Wet,
        Self::Dirt,
        Self::Snow,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::ComfortHard => "CH",
            Self::ComfortMedium => "CM",
            Self::ComfortSoft => "CS",
            Self::SportsHard => "SH",
            Self::SportsMedium => "SM",
            Self::SportsSoft => "SS",
            Self::RacingHard => "RH",
            Self::RacingMedium => "RM",
            Self::RacingSoft => "RS",
            Self::Intermediate => "IM",
            Self::Wet => "W",
            Self::Dirt => "D",
            Self::Snow => "SN",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ComfortHard => "Comfort hard",
            Self::ComfortMedium => "Comfort medium",
            Self::ComfortSoft => "Comfort soft",
            Self::SportsHard => "Sports hard",
            Self::SportsMedium => "Sports medium",
            Self::SportsSoft => "Sports soft",
            Self::RacingHard => "Racing hard",
            Self::RacingMedium => "Racing medium",
            Self::RacingSoft => "Racing soft",
            Self::Intermediate => "Intermediate",
            Self::Wet => "Wet",
            Self::Dirt => "Dirt",
            Self::Snow => "Snow",
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Self::ComfortHard | Self::ComfortMedium | Self::ComfortSoft => "Comfort",
            Self::SportsHard | Self::SportsMedium | Self::SportsSoft => "Sports",
            Self::RacingHard | Self::RacingMedium | Self::RacingSoft => "Racing",
            Self::Intermediate => "Intermediate",
            Self::Wet => "Wet",
            Self::Dirt => "Dirt",
            Self::Snow => "Snow",
        }
    }

    pub fn tier(self) -> TyreTier {
        match self {
            Self::ComfortHard | Self::SportsHard | Self::RacingHard => TyreTier::Hard,
            Self::ComfortMedium | Self::SportsMedium | Self::RacingMedium => TyreTier::Medium,
            Self::ComfortSoft | Self::SportsSoft | Self::RacingSoft => TyreTier::Soft,
            Self::Intermediate => TyreTier::Intermediate,
            Self::Wet => TyreTier::Wet,
            Self::Dirt => TyreTier::Dirt,
            Self::Snow => TyreTier::Snow,
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|compound| compound.code() == code)
    }

    pub fn from_family(value: Option<&str>) -> Option<Self> {
        let value = value?;
        Self::ALL
            .into_iter()
            .find(|compound| compound.family().eq_ignore_ascii_case(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    Daily,
    TimeTrial,
    Championship,
}

impl EventKind {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::TimeTrial => "time-trial",
            Self::Championship => "championship",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Daily",
            Self::TimeTrial => "Time Trial",
            Self::Championship => "World Series",
        }
    }

    pub fn from_wire(value: &str) -> Self {
        match value {
            "daily" => Self::Daily,
            "time-trial" => Self::TimeTrial,
            _ => Self::Championship,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventTag {
    pub id: String,
    pub kind: EventKind,
    pub label: String,
    #[serde(default)]
    pub series: Option<String>,
    #[serde(default)]
    pub round: Option<i32>,
    #[serde(default)]
    pub car_class: Option<String>,
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub start_ms: Option<i64>,
    #[serde(default)]
    pub end_ms: Option<i64>,
}

impl EventTag {
    pub fn match_key(&self) -> String {
        if self.id.starts_with("manual-") {
            format!("manual-{}", normalize_label(&self.label))
        } else {
            self.id.clone()
        }
    }
}

fn normalize_label(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LapOrigin {
    #[default]
    Captured,
    Fetched,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedRef {
    pub id: String,
    #[serde(default)]
    pub published_at: Option<String>,
}

fn default_schema() -> u32 {
    3
}

fn default_sample_rate() -> i32 {
    60
}

fn default_time_source() -> LapTimeSource {
    LapTimeSource::Reported
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LapRecord {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    pub captured_at: String,
    pub lap_time_ms: i32,
    #[serde(default = "default_time_source")]
    pub lap_time_source: LapTimeSource,
    #[serde(rename = "circuitId", default)]
    pub track_id: String,
    #[serde(rename = "circuitLabel", default)]
    pub track_label: String,
    #[serde(default)]
    pub car_code: i32,
    #[serde(default)]
    pub car_name: String,
    #[serde(default)]
    pub start_tick_nanos: i64,
    #[serde(default)]
    pub end_tick_nanos: i64,
    #[serde(default = "default_sample_rate")]
    pub sample_rate_hz: i32,
    #[serde(default)]
    pub lead_in_ms: i32,
    #[serde(default)]
    pub driver_psn_id: Option<String>,
    #[serde(default)]
    pub driver_country: Option<String>,
    #[serde(default)]
    pub event: Option<EventTag>,
    #[serde(default)]
    pub tyre: Option<TyreCompound>,
    #[serde(default)]
    pub tcs: Option<i32>,
    #[serde(default)]
    pub brake_balance: Option<i32>,
    #[serde(default)]
    pub lap_count: i32,
    #[serde(default)]
    pub origin: LapOrigin,
    #[serde(default)]
    pub published: Option<PublishedRef>,
}

impl LapRecord {
    pub fn new(captured_at: &str, lap_time_ms: i32) -> Self {
        Self {
            schema_version: 3,
            captured_at: captured_at.to_owned(),
            lap_time_ms,
            lap_time_source: LapTimeSource::Reported,
            track_id: String::new(),
            track_label: String::new(),
            car_code: 0,
            car_name: String::new(),
            start_tick_nanos: 0,
            end_tick_nanos: 0,
            sample_rate_hz: 60,
            lead_in_ms: 0,
            driver_psn_id: None,
            driver_country: None,
            event: None,
            tyre: None,
            tcs: None,
            brake_balance: None,
            lap_count: 0,
            origin: LapOrigin::Captured,
            published: None,
        }
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

pub const TCS_LEVELS: std::ops::RangeInclusive<i32> = 0..=5;
pub const BRAKE_BALANCE_LEVELS: std::ops::RangeInclusive<i32> = -5..=5;

pub fn tcs_label(tcs: Option<i32>) -> Option<String> {
    let tcs = tcs?;
    if tcs <= 0 {
        Some("TCS off".to_owned())
    } else {
        Some(format!("TCS {tcs}"))
    }
}

pub fn brake_balance_label(balance: Option<i32>) -> Option<String> {
    balance.map(|balance| {
        if balance > 0 {
            format!("BB +{balance}")
        } else {
            format!("BB {balance}")
        }
    })
}

pub fn setup_label(tcs: Option<i32>, brake_balance: Option<i32>) -> Option<String> {
    let labels: Vec<String> = [tcs_label(tcs), brake_balance_label(brake_balance)]
        .into_iter()
        .flatten()
        .collect();
    if labels.is_empty() {
        None
    } else {
        Some(labels.join(" · "))
    }
}

pub fn validate_record(record: &LapRecord) -> Result<(), String> {
    if !(2..=3).contains(&record.schema_version) {
        return Err(format!("unsupported lap schema {}", record.schema_version));
    }
    if !(0..=24 * 60 * 60 * 1000).contains(&record.lap_time_ms) {
        return Err("lap time out of range".to_owned());
    }
    if !(1..=200).contains(&record.sample_rate_hz) {
        return Err("sample rate out of range".to_owned());
    }
    if record.track_label.chars().count() > 120 || record.car_name.chars().count() > 120 {
        return Err("label too long".to_owned());
    }
    if record
        .driver_psn_id
        .as_ref()
        .is_some_and(|psn| psn.chars().count() > 64)
    {
        return Err("driver id too long".to_owned());
    }
    if !is_iso_instant(&record.captured_at) {
        return Err("invalid capturedAt".to_owned());
    }
    Ok(())
}

fn is_iso_instant(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 20 {
        return false;
    }
    let digits = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18];
    if digits.iter().any(|&index| !bytes[index].is_ascii_digit()) {
        return false;
    }
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
}
