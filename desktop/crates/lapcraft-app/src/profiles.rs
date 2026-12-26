use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use lapcraft_domain::profile::{DriverProfile, RATING_MAX_AGE_MS, needs_refresh};
use lapcraft_storage::{ImportReport, ProfileBook};
use serde::Deserialize;

use crate::net::{HttpRequest, HttpTransport};

const API_BASE: &str = "https://gt-gridstats.com/api/racers/";
const PLAYER_BASE: &str = "https://gt-gridstats.com/player/";
const MAX_BATCH: usize = 16;
const JSON_ACCEPT: &str = "application/json";
const HTML_ACCEPT: &str = "text/html";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileError {
    NotFound,
    ApiKeyRejected,
    RateLimited,
    Rejected,
    Http(u16),
    MissingName,
    BatchTooLarge,
    Transport(String),
    InvalidResponse(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("No GT GridStats profile found for that PSN ID."),
            Self::ApiKeyRejected => formatter.write_str("GT GridStats API key was rejected."),
            Self::RateLimited => {
                formatter.write_str("GT GridStats rate limit hit; try again in a minute.")
            }
            Self::Rejected => formatter.write_str("GT GridStats rejected the request."),
            Self::Http(status) => write!(formatter, "GT GridStats returned HTTP {status}."),
            Self::MissingName => {
                formatter.write_str("GT GridStats profile page did not include a name.")
            }
            Self::BatchTooLarge => formatter.write_str("Batch lookup is limited to 16 drivers."),
            Self::Transport(message) => {
                write!(formatter, "GT GridStats request failed: {message}")
            }
            Self::InvalidResponse(message) => {
                write!(
                    formatter,
                    "GT GridStats returned an invalid response: {message}"
                )
            }
        }
    }
}

impl std::error::Error for ProfileError {}

#[derive(Clone)]
pub struct GridStatsClient {
    transport: Arc<dyn HttpTransport>,
    api_key: Option<String>,
}

impl GridStatsClient {
    pub fn new(transport: Arc<dyn HttpTransport>, api_key: Option<String>) -> Self {
        Self { transport, api_key }
    }

    pub fn fetch(&self, psn_id: &str) -> Result<DriverProfile, ProfileError> {
        let profiles = self.fetch_batch(&[psn_id.trim().to_owned()])?;
        profiles.into_iter().next().ok_or(ProfileError::NotFound)
    }

    pub fn fetch_batch(&self, psn_ids: &[String]) -> Result<Vec<DriverProfile>, ProfileError> {
        let trimmed = trim_psn_ids(psn_ids);
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        if trimmed.len() > MAX_BATCH {
            return Err(ProfileError::BatchTooLarge);
        }
        let now_ms = current_time_ms();
        if let Some(key) = self.active_api_key() {
            let mut profiles = self.fetch_api_batch(&trimmed, key)?;
            for profile in &mut profiles {
                profile.fetched_at_ms = Some(now_ms);
            }
            return Ok(profiles);
        }
        let mut profiles = Vec::with_capacity(trimmed.len());
        for psn_id in &trimmed {
            let mut profile = self.fetch_html(psn_id)?;
            profile.fetched_at_ms = Some(now_ms);
            profiles.push(profile);
        }
        Ok(profiles)
    }

    fn active_api_key(&self) -> Option<&str> {
        self.api_key.as_deref().filter(|key| !key.trim().is_empty())
    }

    fn fetch_api_batch(
        &self,
        psn_ids: &[String],
        key: &str,
    ) -> Result<Vec<DriverProfile>, ProfileError> {
        let encoded = psn_ids
            .iter()
            .map(|psn_id| encode_component(psn_id))
            .collect::<Vec<_>>()
            .join(",");
        let request = HttpRequest {
            url: format!("{API_BASE}{encoded}"),
            bearer: Some(key.to_owned()),
            accept: JSON_ACCEPT,
        };
        let response = self
            .transport
            .get(&request)
            .map_err(ProfileError::Transport)?;
        match response.status {
            200 => parse_api_profiles(&response.body, psn_ids),
            404 => Ok(Vec::new()),
            401 => Err(ProfileError::ApiKeyRejected),
            429 => Err(ProfileError::RateLimited),
            422 => Err(ProfileError::Rejected),
            status => Err(ProfileError::Http(status)),
        }
    }

    fn fetch_html(&self, psn_id: &str) -> Result<DriverProfile, ProfileError> {
        let request = HttpRequest {
            url: format!("{PLAYER_BASE}{}", encode_component(psn_id)),
            bearer: None,
            accept: HTML_ACCEPT,
        };
        let response = self
            .transport
            .get(&request)
            .map_err(ProfileError::Transport)?;
        match response.status {
            200 => parse_gridstats_profile(&response.body, psn_id),
            404 => Err(ProfileError::NotFound),
            status => Err(ProfileError::Http(status)),
        }
    }
}

pub fn refresh_profiles(
    book: &mut ProfileBook,
    client: &GridStatsClient,
    psn_ids: &[String],
) -> Vec<(String, Result<DriverProfile, ProfileError>)> {
    let mut results = Vec::with_capacity(psn_ids.len());
    for psn_id in psn_ids {
        let trimmed = psn_id.trim();
        if trimmed.is_empty() {
            continue;
        }
        let result = client.fetch(trimmed);
        if let Ok(profile) = &result {
            book.save(profile.clone());
        }
        results.push((trimmed.to_owned(), result));
    }
    results
}

pub fn stale_driver_psns(
    book: &ProfileBook,
    lap_driver_psns: &[String],
    now_ms: i64,
    expect_rating: bool,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut stale = Vec::new();
    for raw in lap_driver_psns {
        let psn_id = raw.trim();
        if psn_id.is_empty() {
            continue;
        }
        if !seen.insert(psn_id.to_lowercase()) {
            continue;
        }
        let needs_fetch = match book.profile(psn_id) {
            Some(profile) => needs_refresh(profile, now_ms, expect_rating, RATING_MAX_AGE_MS),
            None => true,
        };
        if needs_fetch {
            stale.push(psn_id.to_owned());
        }
    }
    stale
}

pub fn merge_imported_profiles(book: &mut ProfileBook, report: &ImportReport) -> usize {
    book.import_profiles(&report.profiles)
}

pub fn parse_api_profiles(
    json_text: &str,
    requested: &[String],
) -> Result<Vec<DriverProfile>, ProfileError> {
    let response = parse_racers_response(json_text)?;
    let fallback = requested.first().map(String::as_str).unwrap_or_default();
    Ok(response
        .drivers
        .into_iter()
        .map(|dto| {
            let psn_id = non_empty(dto.psn_id.trim(), fallback);
            let nickname = non_empty(dto.nickname.trim(), dto.psn_id.trim());
            DriverProfile {
                psn_id,
                nickname,
                country_code: trim_uppercase(dto.country_code),
                dr: trim_uppercase(dto.dr),
                sr: trim_uppercase(dto.sr),
                fetched_at_ms: None,
                not_found: false,
            }
        })
        .collect())
}

pub fn parse_api_profile(json_text: &str, psn_id: &str) -> Result<DriverProfile, ProfileError> {
    let response = parse_racers_response(json_text)?;
    let requested = psn_id.trim();
    let dto = response
        .drivers
        .into_iter()
        .find(|dto| dto.psn_id.trim().eq_ignore_ascii_case(requested))
        .ok_or(ProfileError::NotFound)?;
    let nickname = non_empty(dto.nickname.trim(), requested);
    Ok(DriverProfile {
        psn_id: requested.to_owned(),
        nickname,
        country_code: trim_uppercase(dto.country_code),
        dr: trim_uppercase(dto.dr),
        sr: trim_uppercase(dto.sr),
        fetched_at_ms: None,
        not_found: false,
    })
}

pub fn parse_gridstats_profile(html: &str, psn_id: &str) -> Result<DriverProfile, ProfileError> {
    let raw_name = h1_body(html).ok_or(ProfileError::MissingName)?;
    let nickname = decode_entities(&strip_tags(raw_name)).trim().to_owned();
    if nickname.is_empty() {
        return Err(ProfileError::MissingName);
    }
    Ok(DriverProfile {
        psn_id: psn_id.trim().to_owned(),
        nickname,
        country_code: find_flag(html),
        dr: None,
        sr: None,
        fetched_at_ms: None,
        not_found: false,
    })
}

#[derive(Deserialize)]
struct RacersResponse {
    #[serde(default)]
    drivers: Vec<RacerDto>,
    #[serde(default, rename = "not_found")]
    _not_found: Vec<String>,
}

#[derive(Deserialize)]
struct RacerDto {
    #[serde(default, rename = "PSN_ID")]
    psn_id: String,
    #[serde(default, rename = "Nickname")]
    nickname: String,
    #[serde(default, rename = "DR")]
    dr: Option<String>,
    #[serde(default, rename = "SR")]
    sr: Option<String>,
    #[serde(default, rename = "country_code")]
    country_code: Option<String>,
}

fn parse_racers_response(json_text: &str) -> Result<RacersResponse, ProfileError> {
    serde_json::from_str(json_text)
        .map_err(|error| ProfileError::InvalidResponse(error.to_string()))
}

fn trim_psn_ids(psn_ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut trimmed = Vec::new();
    for psn_id in psn_ids {
        let psn_id = psn_id.trim();
        if psn_id.is_empty() {
            continue;
        }
        let owned = psn_id.to_owned();
        if seen.insert(owned.clone()) {
            trimmed.push(owned);
        }
    }
    trimmed
}

fn non_empty(value: &str, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value.to_owned()
    }
}

fn trim_uppercase(value: Option<String>) -> Option<String> {
    value.map(|text| text.trim().to_uppercase())
}

fn encode_component(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                encoded.push(char::from(byte));
            }
            b' ' => encoded.push_str("%20"),
            _ => {
                encoded.push('%');
                encoded.push(char::from(HEX[usize::from(byte >> 4)]));
                encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
            }
        }
    }
    encoded
}

fn current_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn h1_body(html: &str) -> Option<&str> {
    let start = html.find("<h1")?;
    let after_open = &html[start + 3..];
    let open_end = after_open.find('>')?;
    let content = &after_open[open_end + 1..];
    let close = content.find("</h1>")?;
    Some(&content[..close])
}

fn strip_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;
    while let Some(open) = remaining.find('<') {
        output.push_str(&remaining[..open]);
        let after_open = &remaining[open + 1..];
        match after_open.find('>') {
            Some(close) if close > 0 => remaining = &after_open[close + 1..],
            _ => {
                output.push('<');
                remaining = after_open;
            }
        }
    }
    output.push_str(remaining);
    output
}

fn decode_entities(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;
    while let Some(amp) = remaining.find('&') {
        output.push_str(&remaining[..amp]);
        let candidate = &remaining[amp + 1..];
        let Some((entity, consumed)) = scan_entity(candidate) else {
            output.push('&');
            remaining = candidate;
            continue;
        };
        match decode_entity(entity) {
            Some(decoded) => output.push_str(&decoded),
            None => {
                output.push('&');
                output.push_str(entity);
                output.push(';');
            }
        }
        remaining = &candidate[consumed..];
    }
    output.push_str(remaining);
    output
}

fn scan_entity(input: &str) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut index = 0;
    if bytes[0] == b'#' {
        index = 1;
        let hex = index < bytes.len() && matches!(bytes[index], b'x' | b'X');
        if hex {
            index += 1;
        }
        let start = index;
        while index < bytes.len()
            && if hex {
                bytes[index].is_ascii_hexdigit()
            } else {
                bytes[index].is_ascii_digit()
            }
        {
            index += 1;
        }
        if index == start {
            return None;
        }
    } else {
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
            index += 1;
        }
        if index == start {
            return None;
        }
    }
    if index < bytes.len() && bytes[index] == b';' {
        Some((&input[..index], index + 1))
    } else {
        None
    }
}

fn decode_entity(entity: &str) -> Option<String> {
    match entity {
        "amp" => Some("&".to_owned()),
        "apos" => Some("'".to_owned()),
        "gt" => Some(">".to_owned()),
        "lt" => Some("<".to_owned()),
        "quot" => Some("\"".to_owned()),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let code = u32::from_str_radix(&entity[2..], 16).ok()?;
            scalar_from_code(code)
        }
        _ if entity.starts_with('#') => {
            let code = entity[1..].parse::<u32>().ok()?;
            scalar_from_code(code)
        }
        _ => None,
    }
}

fn scalar_from_code(code: u32) -> Option<String> {
    if code == 0 {
        return None;
    }
    char::from_u32(code).map(|character| character.to_string())
}

fn find_flag(html: &str) -> Option<String> {
    const PREFIX: &str = "flagcdn.com/w20/";
    let mut remaining = html;
    while let Some(index) = remaining.find(PREFIX) {
        let after = &remaining[index + PREFIX.len()..];
        let bytes = after.as_bytes();
        if bytes.len() >= 6
            && bytes[0].is_ascii_alphabetic()
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b'.'
            && bytes[3] == b'p'
            && bytes[4] == b'n'
            && bytes[5] == b'g'
        {
            return Some(after[..2].to_ascii_uppercase());
        }
        remaining = after;
    }
    None
}
