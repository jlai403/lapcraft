use serde::{Deserialize, Serialize};
use time::{Month, OffsetDateTime, UtcOffset};

pub const RATING_MAX_AGE_MS: i64 = 3_600_000;
const NOT_FOUND_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverProfile {
    pub psn_id: String,
    pub nickname: String,
    #[serde(default)]
    pub country_code: Option<String>,
    #[serde(default)]
    pub dr: Option<String>,
    #[serde(default)]
    pub sr: Option<String>,
    #[serde(default)]
    pub fetched_at_ms: Option<i64>,
    #[serde(default)]
    pub not_found: bool,
}

impl DriverProfile {
    pub fn normalized(self) -> Self {
        let psn_id = self.psn_id.trim().to_string();
        let trimmed_nickname = self.nickname.trim();
        let nickname = if trimmed_nickname.is_empty() {
            psn_id.clone()
        } else {
            trimmed_nickname.to_string()
        };
        let country_code = self.country_code.and_then(|value| {
            let value = value.trim().to_uppercase();
            (value.chars().count() == 2 && value.chars().all(|c| c.is_ascii_uppercase()))
                .then_some(value)
        });
        let normalize_rating = |value: Option<String>| {
            value.and_then(|rating| {
                let rating = rating.trim().to_uppercase();
                (!rating.is_empty() && rating.chars().count() <= 3).then_some(rating)
            })
        };
        Self {
            psn_id,
            nickname,
            country_code,
            dr: normalize_rating(self.dr),
            sr: normalize_rating(self.sr),
            fetched_at_ms: self.fetched_at_ms,
            not_found: self.not_found,
        }
    }
}

pub fn valid_archive_profile(profile: &DriverProfile) -> bool {
    if profile.psn_id.trim().is_empty() || profile.psn_id.chars().count() > 64 {
        return false;
    }
    if profile.nickname.chars().count() > 64 {
        return false;
    }
    if let Some(country_code) = &profile.country_code
        && (country_code.chars().count() != 2
            || !country_code.chars().all(|c| c.is_ascii_uppercase()))
    {
        return false;
    }
    if let Some(dr) = &profile.dr
        && (dr.is_empty() || dr.chars().count() > 3)
    {
        return false;
    }
    if let Some(sr) = &profile.sr
        && (sr.is_empty() || sr.chars().count() > 3)
    {
        return false;
    }
    true
}

pub fn merge_profile(existing: Option<&DriverProfile>, incoming: DriverProfile) -> DriverProfile {
    let incoming = incoming.normalized();
    match existing {
        None => incoming,
        Some(existing) => DriverProfile {
            dr: incoming.dr.or_else(|| existing.dr.clone()),
            sr: incoming.sr.or_else(|| existing.sr.clone()),
            fetched_at_ms: incoming.fetched_at_ms.or(existing.fetched_at_ms),
            ..incoming
        },
    }
}

pub fn rating_label(profile: &DriverProfile) -> Option<String> {
    let labels = [
        profile.dr.as_ref().map(|dr| format!("DR ({dr})")),
        profile.sr.as_ref().map(|sr| format!("SR ({sr})")),
    ];
    let parts: Vec<String> = labels.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub fn rating_with_age_label(
    profile: &DriverProfile,
    now_ms: i64,
    offset_seconds: i32,
) -> Option<String> {
    let rating = rating_label(profile)?;
    let Some(stamp) = profile.fetched_at_ms else {
        return Some(rating);
    };
    let age_ms = (now_ms - stamp).max(0);
    let age_text = if age_ms < MINUTE_MS {
        "just now".to_string()
    } else if age_ms < HOUR_MS {
        format!("{} min ago", age_ms / MINUTE_MS)
    } else if age_ms < DAY_MS {
        format!("{} h ago", age_ms / HOUR_MS)
    } else {
        month_day_label(stamp, offset_seconds)
    };
    Some(format!("{rating} · updated {age_text}"))
}

pub fn needs_refresh(
    profile: &DriverProfile,
    now_ms: i64,
    expect_rating: bool,
    max_age_ms: i64,
) -> bool {
    let Some(stamp) = profile.fetched_at_ms else {
        return true;
    };
    if profile.not_found {
        return now_ms - stamp > NOT_FOUND_MAX_AGE_MS;
    }
    if expect_rating && profile.dr.is_none() && profile.sr.is_none() {
        return true;
    }
    now_ms - stamp > max_age_ms
}

fn month_day_label(epoch_ms: i64, offset_seconds: i32) -> String {
    let offset = UtcOffset::from_whole_seconds(offset_seconds).expect("invalid utc offset");
    let date = OffsetDateTime::from_unix_timestamp_nanos(i128::from(epoch_ms) * 1_000_000)
        .expect("epoch milliseconds out of range")
        .to_offset(offset)
        .date();
    format!("{} {}", month_abbreviation(date.month()), date.day())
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
