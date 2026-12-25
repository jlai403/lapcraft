use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use time::{Date, Month, OffsetDateTime, UtcOffset, Weekday};

const SPORT_MODE_RESET_HOUR_UTC_MS: i64 = 7 * 60 * 60 * 1000;
const SPORT_MODE_WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventStatus {
    Upcoming,
    Current,
    Lapsed,
    Unknown,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedEvent {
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
    pub track_name: Option<String>,
    #[serde(default)]
    pub owner_car_name: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub source: String,
    pub fetched_at_ms: i64,
    #[serde(default)]
    pub laps: Option<i32>,
    #[serde(default)]
    pub tyre_family: Option<String>,
    #[serde(default)]
    pub tyre_compounds: Vec<String>,
    #[serde(default)]
    pub cars: Vec<String>,
}

pub fn normalize_label(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

fn start_of_day_ms(date: Date) -> i64 {
    date.midnight().assume_utc().unix_timestamp() * 1000
}

fn date_from_ms(epoch_ms: i64) -> Option<Date> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(epoch_ms) * 1_000_000)
        .ok()
        .map(|instant| instant.date())
}

fn date_from_ms_at_offset(epoch_ms: i64, offset_seconds: i32) -> Date {
    let offset = UtcOffset::from_whole_seconds(offset_seconds).expect("invalid utc offset");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(epoch_ms) * 1_000_000)
        .expect("epoch milliseconds out of range")
        .to_offset(offset)
        .date()
}

fn month_abbreviation(month: Month) -> &'static str {
    match month {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

fn day_label(date: Date) -> String {
    format!("{} {}", month_abbreviation(date.month()), date.day())
}

fn monday_of(date: Date) -> Date {
    let days_from_monday = i32::from(date.weekday().number_days_from_monday());
    Date::from_julian_day(date.to_julian_day() - days_from_monday).expect("valid julian day")
}

fn parse_date(value: &str) -> Option<Date> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if ![0, 1, 2, 3, 5, 6, 8, 9]
        .iter()
        .all(|&index| bytes[index].is_ascii_digit())
    {
        return None;
    }
    let year = value[0..4].parse::<i32>().ok()?;
    let month = Month::try_from(value[5..7].parse::<u8>().ok()?).ok()?;
    let day = value[8..10].parse::<u8>().ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

fn daily_id_date(id: &str) -> Option<Date> {
    let bytes = id.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let suffix = &bytes[bytes.len() - 19..];
    if !suffix.is_ascii() {
        return None;
    }
    let suffix = std::str::from_utf8(suffix).ok()?;
    let bytes = suffix.as_bytes();
    if bytes[10] != b' ' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    if bytes
        .iter()
        .enumerate()
        .any(|(index, byte)| !matches!(index, 4 | 7 | 10 | 13 | 16) && !byte.is_ascii_digit())
    {
        return None;
    }
    parse_date(&suffix[..10])
}

impl EventTag {
    pub fn match_key(&self) -> String {
        if self.id.starts_with("manual-") {
            format!("manual-{}", normalize_label(&self.label))
        } else {
            self.id.clone()
        }
    }

    pub fn normalized_daily(&self) -> EventTag {
        if self.kind != EventKind::Daily {
            return self.clone();
        }
        let Some(week_date) = self.daily_week_date() else {
            return self.clone();
        };
        let start_ms = sport_mode_week_start(week_date);
        let end_ms = sport_mode_week_end(start_ms);
        if self.start_ms == Some(start_ms) && self.end_ms == Some(end_ms) {
            return self.clone();
        }
        EventTag {
            start_ms: Some(start_ms),
            end_ms: Some(end_ms),
            ..self.clone()
        }
    }

    fn daily_week_date(&self) -> Option<Date> {
        let date = match self.start_ms {
            Some(start_ms) => date_from_ms(start_ms)?,
            None => daily_id_date(&self.id)?,
        };
        if date.weekday() != Weekday::Monday {
            return None;
        }
        if let Some(start_ms) = self.start_ms {
            let legacy_start = start_of_day_ms(date);
            let sport_mode_start = sport_mode_week_start(date);
            if start_ms != legacy_start && start_ms != sport_mode_start {
                return None;
            }
        }
        Some(date)
    }

    pub fn status(&self, now_ms: i64, cache_ids: &BTreeSet<String>) -> EventStatus {
        if self.start_ms.is_some() || self.end_ms.is_some() {
            let start = self.start_ms.or(self.end_ms).unwrap_or(0);
            let end = self.end_ms.or(self.start_ms).unwrap_or(start);
            if now_ms < start {
                EventStatus::Upcoming
            } else if now_ms > end {
                EventStatus::Lapsed
            } else {
                EventStatus::Current
            }
        } else if self.auto {
            if cache_ids.contains(&self.id) {
                EventStatus::Current
            } else {
                EventStatus::Lapsed
            }
        } else {
            EventStatus::Unknown
        }
    }

    pub fn repaired_from(&self, events: &[CachedEvent], created_at_ms: i64) -> Option<EventTag> {
        if !self.auto || self.kind != EventKind::Championship {
            return None;
        }
        if events.iter().any(|event| event.id == self.id) {
            return None;
        }
        let series = self.series.as_deref()?;
        let round = self.round?;
        let matches = events
            .iter()
            .filter(|event| {
                event.kind == EventKind::Championship
                    && event.series.as_deref() == Some(series)
                    && event.round == Some(round)
                    && event.start_ms <= created_at_ms
                    && created_at_ms <= event.end_ms
            })
            .collect::<Vec<_>>();
        if matches.len() == 1 {
            Some(matches[0].to_tag(true))
        } else {
            None
        }
    }
}

impl CachedEvent {
    pub fn to_tag(&self, auto: bool) -> EventTag {
        EventTag {
            id: self.id.clone(),
            kind: self.kind,
            label: self.label.clone(),
            series: self.series.clone(),
            round: self.round,
            car_class: self.car_class.clone(),
            auto,
            start_ms: Some(self.start_ms),
            end_ms: Some(self.end_ms),
        }
    }
}

pub fn sport_mode_week_start(date: Date) -> i64 {
    start_of_day_ms(date) + SPORT_MODE_RESET_HOUR_UTC_MS
}

pub fn sport_mode_week_end(start_ms: i64) -> i64 {
    start_ms + SPORT_MODE_WEEK_MS - 1_000
}

pub fn iso_week_of(epoch_ms: i64) -> u8 {
    let date = date_from_ms(epoch_ms).expect("epoch milliseconds out of range");
    let days_from_monday = i64::from(date.weekday().number_days_from_monday());
    let thursday = Date::from_julian_day(date.to_julian_day() + (3 - days_from_monday) as i32)
        .expect("valid julian day");
    (((thursday.ordinal() - 1) / 7) + 1) as u8
}

pub fn start_of_iso_week(epoch_ms: i64) -> i64 {
    let date = date_from_ms(epoch_ms).expect("epoch milliseconds out of range");
    start_of_day_ms(monday_of(date))
}

pub fn week_start_label(epoch_ms: i64) -> String {
    let date = date_from_ms(epoch_ms).expect("epoch milliseconds out of range");
    format!("Week of {}", day_label(monday_of(date)))
}

pub fn event_range_label(start_ms: i64, end_ms: i64, offset_seconds: i32) -> String {
    let start = day_label(date_from_ms_at_offset(start_ms, offset_seconds));
    let end = day_label(date_from_ms_at_offset(end_ms, offset_seconds));
    if end_ms <= start_ms || end == start {
        return start;
    }
    format!("{start} \u{2013} {end}")
}
