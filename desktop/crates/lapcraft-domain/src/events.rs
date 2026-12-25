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
    pub fn from_tag(tag: &EventTag) -> CachedEvent {
        CachedEvent {
            id: tag.id.clone(),
            kind: tag.kind,
            label: tag.label.clone(),
            series: tag.series.clone(),
            round: tag.round,
            car_class: tag.car_class.clone(),
            track_name: None,
            owner_car_name: None,
            start_ms: tag.start_ms.unwrap_or(0),
            end_ms: tag.end_ms.unwrap_or(0),
            source: "library".to_owned(),
            fetched_at_ms: 0,
            laps: None,
            tyre_family: None,
            tyre_compounds: Vec::new(),
            cars: Vec::new(),
        }
    }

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

const EVENT_MATCH_MARGIN_MS: i64 = 12 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LapEventFacts {
    pub created_at_ms: i64,
    pub track_label: Option<String>,
    pub car_name: Option<String>,
    pub car_class: Option<String>,
    pub tyre_family: Option<String>,
    pub tyre_tier: Option<String>,
    pub lap_number: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventReason {
    Track,
    CarClass,
    Car,
    Tyre,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventSuggestion {
    pub event: CachedEvent,
    pub score: i32,
    pub reasons: Vec<EventReason>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventMatchResult {
    pub tag: Option<EventTag>,
    pub suggestions: Vec<EventSuggestion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventGroupLap {
    pub lap_id: String,
    #[serde(default)]
    pub event: Option<EventTag>,
    pub lap_time_ms: i32,
    pub captured_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LapEventGroup {
    pub key: String,
    pub tag: Option<EventTag>,
    pub status: EventStatus,
    pub laps: Vec<EventGroupLap>,
    pub best_lap_ms: i32,
}

fn equals_ignore_case(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

fn class_compatible(event_class: &str, car_class: &str) -> bool {
    let a = event_class.trim().to_lowercase();
    let b = car_class.trim().to_lowercase();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    a == "road" && (b == "gr.n" || b == "grn")
}

fn auto_tag(top: &EventSuggestion, second: Option<&EventSuggestion>, count: usize) -> bool {
    let signals = top.reasons.len();
    let only_track = signals == 1 && top.reasons.contains(&EventReason::Track) && count == 1;
    if signals < 2 && !only_track {
        return false;
    }
    let lead = match second {
        Some(second) => top.score - second.score,
        None => i32::MAX,
    };
    lead >= 2 || second.is_none()
}

pub fn match_event(facts: &LapEventFacts, events: &[CachedEvent]) -> EventMatchResult {
    let track_n = facts
        .track_label
        .as_deref()
        .map(normalize_label)
        .unwrap_or_default();
    let car_n = facts
        .car_name
        .as_deref()
        .map(normalize_label)
        .unwrap_or_default();
    let class_n = facts
        .car_class
        .as_deref()
        .map(normalize_label)
        .unwrap_or_default();
    let lap_number = facts.lap_number;

    let mut scored = Vec::new();
    for event in events {
        if facts.created_at_ms < event.start_ms - EVENT_MATCH_MARGIN_MS
            || facts.created_at_ms > event.end_ms + EVENT_MATCH_MARGIN_MS
        {
            continue;
        }

        let mut reasons = Vec::new();
        let mut score = 0;

        let event_track_n = event
            .track_name
            .as_deref()
            .map(normalize_label)
            .unwrap_or_default();
        if !event_track_n.is_empty() && !track_n.is_empty() {
            if event_track_n == track_n {
                score += 3;
                reasons.push(EventReason::Track);
            } else {
                continue;
            }
        }

        let event_class_n = event
            .car_class
            .as_deref()
            .map(normalize_label)
            .unwrap_or_default();
        if !event_class_n.is_empty() && !class_n.is_empty() {
            let compatible = match (event.car_class.as_deref(), facts.car_class.as_deref()) {
                (Some(event_class), Some(car_class)) => class_compatible(event_class, car_class),
                _ => false,
            };
            if compatible {
                score += 2;
                reasons.push(EventReason::CarClass);
            } else {
                continue;
            }
        }

        if let Some(laps) = event.laps
            && lap_number > 0
            && laps < lap_number
        {
            continue;
        }

        if !event.cars.is_empty()
            && !car_n.is_empty()
            && event.cars.iter().any(|car| normalize_label(car) == car_n)
        {
            score += 3;
            reasons.push(EventReason::Car);
        }
        if let Some(owner_car_name) = event.owner_car_name.as_deref()
            && !car_n.is_empty()
            && normalize_label(owner_car_name) == car_n
            && !reasons.contains(&EventReason::Car)
        {
            score += 3;
            reasons.push(EventReason::Car);
        }

        if let (Some(tyre_family), Some(event_family)) =
            (facts.tyre_family.as_deref(), event.tyre_family.as_deref())
            && equals_ignore_case(tyre_family, event_family)
        {
            let compound_matches = event.tyre_compounds.is_empty()
                || facts.tyre_tier.as_deref().is_some_and(|tier| {
                    event
                        .tyre_compounds
                        .iter()
                        .any(|allowed| equals_ignore_case(allowed, tier))
                });
            if compound_matches {
                score += 2;
                reasons.push(EventReason::Tyre);
            }
        }

        scored.push(EventSuggestion {
            event: event.clone(),
            score,
            reasons,
        });
    }

    scored.sort_by(|left, right| {
        let left_active =
            left.event.start_ms <= facts.created_at_ms && facts.created_at_ms <= left.event.end_ms;
        let right_active = right.event.start_ms <= facts.created_at_ms
            && facts.created_at_ms <= right.event.end_ms;
        right
            .score
            .cmp(&left.score)
            .then_with(|| right_active.cmp(&left_active))
            .then_with(|| right.event.start_ms.cmp(&left.event.start_ms))
    });

    let top = scored.first();
    let second = scored.get(1);
    let tag = top
        .filter(|top| auto_tag(top, second, scored.len()))
        .map(|top| top.event.to_tag(true));
    let suggestions = scored.into_iter().take(5).collect();
    EventMatchResult { tag, suggestions }
}

fn group_event_start(laps: &[EventGroupLap]) -> i64 {
    if let Some(start) = laps.iter().find_map(|lap| {
        lap.event
            .as_ref()
            .and_then(|tag| tag.normalized_daily().start_ms)
    }) {
        return start;
    }
    laps.iter().map(|lap| lap.captured_at_ms).max().unwrap_or(0)
}

fn group_event_end(laps: &[EventGroupLap]) -> i64 {
    laps.iter()
        .find_map(|lap| {
            lap.event
                .as_ref()
                .and_then(|tag| tag.normalized_daily().end_ms)
        })
        .unwrap_or_else(|| group_event_start(laps))
}

pub fn event_groups(
    laps: &[EventGroupLap],
    cache: &[CachedEvent],
    now_ms: i64,
) -> Vec<LapEventGroup> {
    let cache_ids = cache
        .iter()
        .map(|event| event.id.clone())
        .collect::<BTreeSet<_>>();
    let week_start = start_of_iso_week(now_ms);
    let mut untagged = Vec::new();
    let mut by_key: Vec<(String, Vec<&EventGroupLap>)> = Vec::new();
    for lap in laps {
        let Some(tag) = lap.event.as_ref() else {
            untagged.push(lap);
            continue;
        };
        let key = tag.match_key();
        if let Some((_, group_laps)) = by_key
            .iter_mut()
            .find(|(existing_key, _)| *existing_key == key)
        {
            group_laps.push(lap);
        } else {
            by_key.push((key, vec![lap]));
        }
    }

    let mut current = Vec::new();
    let mut lapsed = Vec::new();
    for (key, group_laps) in by_key {
        let first_tag = group_laps
            .first()
            .and_then(|lap| lap.event.as_ref())
            .expect("tagged group has a tag")
            .normalized_daily();
        let windowed = group_laps
            .iter()
            .find_map(|lap| {
                lap.event
                    .as_ref()
                    .map(EventTag::normalized_daily)
                    .filter(|tag| tag.start_ms.is_some() || tag.end_ms.is_some())
            })
            .unwrap_or_else(|| first_tag.clone());
        let status = windowed.status(now_ms, &cache_ids);
        let resolved = if status == EventStatus::Unknown {
            let newest = group_laps
                .iter()
                .map(|lap| lap.captured_at_ms)
                .max()
                .unwrap_or(0);
            if newest < week_start {
                EventStatus::Lapsed
            } else {
                EventStatus::Unknown
            }
        } else {
            status
        };
        let best_lap_ms = group_laps
            .iter()
            .map(|lap| lap.lap_time_ms)
            .min()
            .unwrap_or(0);
        let group = LapEventGroup {
            key,
            tag: Some(first_tag),
            status: resolved,
            laps: group_laps.into_iter().cloned().collect(),
            best_lap_ms,
        };
        if resolved == EventStatus::Lapsed {
            lapsed.push(group);
        } else {
            current.push(group);
        }
    }
    current.sort_by_key(|group| std::cmp::Reverse(group_event_start(&group.laps)));
    if !untagged.is_empty() {
        let best_lap_ms = untagged
            .iter()
            .map(|lap| lap.lap_time_ms)
            .min()
            .unwrap_or(0);
        current.push(LapEventGroup {
            key: "untagged".to_owned(),
            tag: None,
            status: EventStatus::Unknown,
            laps: untagged.into_iter().cloned().collect(),
            best_lap_ms,
        });
    }
    lapsed.sort_by_key(|group| std::cmp::Reverse(group_event_end(&group.laps)));
    current.extend(lapsed);
    current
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
