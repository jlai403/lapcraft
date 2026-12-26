use std::collections::HashMap;

use lapcraft_domain::events::{
    CachedEvent, EventKind, EventSuggestion, EventTag, LapEventFacts, match_event,
};
use lapcraft_formats::{
    TyreCompound, parse_gridstats_dailies, parse_gridstats_time_trials, parse_polyphony_active,
};
use lapcraft_storage::{EventCacheStore, LapStore, LapSummary, Settings};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::catalog::Catalog;
use crate::net::{HttpRequest, HttpTransport};

const CDN_BASE: &str = "https://static.gt7.game.gran-turismo.com/championship/seasons";
const GRIDSTATS_BASE: &str = "https://gt-gridstats.com";
const JSON_ACCEPT: &str = "application/json";
const MAX_SUGGESTIONS: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefreshResult {
    pub polyphony_count: usize,
    pub grid_stats_count: usize,
    pub polyphony_written: bool,
    pub grid_stats_written: bool,
    pub errors: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn refresh_events(
    transport: &dyn HttpTransport,
    cache: &EventCacheStore,
    store: &LapStore,
    settings: &Settings,
    api_key: Option<&str>,
    owner_psn: Option<&str>,
    now_ms: i64,
    force: bool,
    region_folder: i32,
) -> RefreshResult {
    let mut result = RefreshResult::default();

    if (force || settings.event_tags) && (force || cache.is_polyphony_stale(now_ms, region_folder))
    {
        let url = format!("{CDN_BASE}/{region_folder}/active.json");
        match fetch_optional(transport, url, None) {
            Ok(Some(body)) if has_json_array_field(&body, "result") => {
                let events = parse_polyphony_active(&body, now_ms);
                match cache.replace_polyphony(&events, now_ms, region_folder) {
                    Ok(_) => {
                        repair_championship_tags(store, &events);
                        result.polyphony_written = true;
                        result.polyphony_count = events.len();
                    }
                    Err(error) => result.errors.push(format!("CDN: {error}")),
                }
            }
            Ok(Some(_)) | Ok(None) => result.errors.push("CDN: unavailable".to_owned()),
            Err(message) => result.errors.push(format!("CDN: {message}")),
        }
    }

    if (force || settings.event_tags)
        && (force || cache.is_gridstats_stale(now_ms))
        && let Some(key) = api_key.filter(|key| !key.trim().is_empty())
    {
        let owner = owner_psn.map(str::trim).filter(|psn| !psn.is_empty());
        match fetch_gridstats_events(transport, key, owner, now_ms) {
            Ok(Some(events)) => match cache.replace_gridstats(&events, now_ms) {
                Ok(_) => {
                    repair_daily_tags(store, &store.summaries(None));
                    result.grid_stats_written = true;
                    result.grid_stats_count = events.len();
                }
                Err(error) => result.errors.push(format!("GridStats: {error}")),
            },
            Ok(None) => result.errors.push("GridStats: unavailable".to_owned()),
            Err(message) => result.errors.push(format!("GridStats: {message}")),
        }
    }

    result
}

fn fetch_gridstats_events(
    transport: &dyn HttpTransport,
    key: &str,
    owner_psn: Option<&str>,
    now_ms: i64,
) -> Result<Option<Vec<CachedEvent>>, String> {
    let this_week = fetch_optional(
        transport,
        format!("{GRIDSTATS_BASE}/api/dailies/this-week"),
        Some(key),
    )?;
    let next_week = fetch_optional(
        transport,
        format!("{GRIDSTATS_BASE}/api/dailies/next-week"),
        Some(key),
    )?;
    let tt_live = fetch_optional(
        transport,
        format!("{GRIDSTATS_BASE}/api/tt-live"),
        Some(key),
    )?;
    let owner_daily = match owner_psn {
        Some(psn) => fetch_optional(
            transport,
            format!("{GRIDSTATS_BASE}/api/daily-live/{psn}"),
            Some(key),
        )?,
        None => None,
    };
    let owner_tt = match owner_psn {
        Some(psn) => fetch_optional(
            transport,
            format!("{GRIDSTATS_BASE}/api/tt-live/{psn}"),
            Some(key),
        )?,
        None => None,
    };
    let malformed = !optional_json_has_array_field(&this_week, "data")
        || !optional_json_has_array_field(&next_week, "data")
        || !optional_json_has_array_field(&tt_live, "data")
        || !optional_json_has_array_field(&owner_daily, "results")
        || !optional_json_has_array_field(&owner_tt, "results");
    if malformed || (this_week.is_none() && next_week.is_none() && tt_live.is_none()) {
        return Ok(None);
    }
    let mut events = parse_gridstats_dailies(
        this_week.as_deref(),
        next_week.as_deref(),
        owner_daily.as_deref(),
        now_ms,
    );
    events.extend(parse_gridstats_time_trials(
        tt_live.as_deref(),
        owner_tt.as_deref(),
        now_ms,
    ));
    Ok(Some(events))
}

fn fetch_optional(
    transport: &dyn HttpTransport,
    url: String,
    bearer: Option<&str>,
) -> Result<Option<String>, String> {
    let request = HttpRequest {
        url,
        bearer: bearer.map(str::to_owned),
        accept: JSON_ACCEPT,
    };
    let response = transport.get(&request)?;
    Ok((response.status == 200).then_some(response.body))
}

fn optional_json_has_array_field(body: &Option<String>, field: &str) -> bool {
    body.as_deref()
        .is_none_or(|body| has_json_array_field(body, field))
}

fn has_json_array_field(body: &str, field: &str) -> bool {
    matches!(
        serde_json::from_str::<serde_json::Value>(body),
        Ok(serde_json::Value::Object(object))
            if object.get(field).is_some_and(serde_json::Value::is_array)
    )
}

pub fn repair_daily_tags(store: &LapStore, summaries: &[LapSummary]) -> bool {
    let mut changed = false;
    for summary in summaries {
        let Some(tag) = summary.event.as_ref() else {
            continue;
        };
        let normalized = tag.normalized_daily();
        if normalized == *tag {
            continue;
        }
        let (Some(start_ms), Some(end_ms)) = (normalized.start_ms, normalized.end_ms) else {
            continue;
        };
        let Some(created_at_ms) = parse_rfc3339_ms(&summary.created_at) else {
            continue;
        };
        let repaired = if tag.auto && !(start_ms..=end_ms).contains(&created_at_ms) {
            None
        } else {
            Some(normalized)
        };
        if store
            .set_event(&summary.lap_id, repaired)
            .ok()
            .flatten()
            .is_some()
        {
            changed = true;
        }
    }
    changed
}

pub fn repair_championship_tags(store: &LapStore, cached: &[CachedEvent]) -> bool {
    if !cached
        .iter()
        .any(|event| event.kind == EventKind::Championship)
    {
        return false;
    }
    let by_id: HashMap<&str, &CachedEvent> = cached
        .iter()
        .map(|event| (event.id.as_str(), event))
        .collect();
    let mut changed = false;
    for summary in store.summaries(None) {
        let Some(tag) = summary.event.as_ref() else {
            continue;
        };
        if !tag.auto || tag.kind != EventKind::Championship {
            continue;
        }
        if let Some(cached_event) = by_id.get(tag.id.as_str()) {
            let refreshed = cached_event.to_tag(true);
            if refreshed != *tag
                && store
                    .set_event(&summary.lap_id, Some(refreshed))
                    .ok()
                    .flatten()
                    .is_some()
            {
                changed = true;
            }
            continue;
        }
        let Some(created_at_ms) = parse_rfc3339_ms(&summary.created_at) else {
            continue;
        };
        let Some(repaired) = tag.repaired_from(cached, created_at_ms) else {
            continue;
        };
        if store
            .set_event(&summary.lap_id, Some(repaired))
            .ok()
            .flatten()
            .is_some()
        {
            changed = true;
        }
    }
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn auto_tag_lap(
    store: &LapStore,
    lap_id: &str,
    car_code: i32,
    track_label: &str,
    created_at_ms: i64,
    lap_number: i32,
    tyre: Option<TyreCompound>,
    catalog: &Catalog,
    cache: &EventCacheStore,
    enabled: bool,
) -> Option<EventTag> {
    if !enabled {
        return None;
    }
    let events = cache.events();
    if events.is_empty() {
        return None;
    }
    let facts = lap_facts(
        car_code,
        track_label,
        created_at_ms,
        lap_number,
        tyre,
        catalog,
    );
    let record = store.load(lap_id)?;
    if record.event.is_some() {
        return None;
    }
    let tag = match_event(&facts, &events).tag?;
    store.set_event(lap_id, Some(tag.clone())).ok().flatten()?;
    Some(tag)
}

#[allow(clippy::too_many_arguments)]
pub fn event_suggestions(
    store: &LapStore,
    car_code: i32,
    track_label: &str,
    created_at_ms: i64,
    lap_number: i32,
    tyre: Option<TyreCompound>,
    catalog: &Catalog,
    cache: &EventCacheStore,
) -> Vec<EventSuggestion> {
    let mut merged = cache.events();
    for summary in store.summaries(None) {
        let Some(tag) = summary.event.as_ref() else {
            continue;
        };
        let normalized = tag.normalized_daily();
        if normalized.start_ms.is_none() || normalized.end_ms.is_none() {
            continue;
        }
        if merged.iter().any(|event| event.id == normalized.id) {
            continue;
        }
        merged.push(CachedEvent::from_tag(&normalized));
    }
    if merged.is_empty() {
        return Vec::new();
    }
    let facts = lap_facts(
        car_code,
        track_label,
        created_at_ms,
        lap_number,
        tyre,
        catalog,
    );
    let (active, inactive): (Vec<CachedEvent>, Vec<CachedEvent>) = merged
        .into_iter()
        .partition(|event| event.start_ms <= created_at_ms && created_at_ms <= event.end_ms);
    let mut suggestions = match_event(&facts, &active).suggestions;
    let remaining = MAX_SUGGESTIONS.saturating_sub(suggestions.len());
    if remaining > 0 {
        suggestions.extend(
            match_event(&facts, &inactive)
                .suggestions
                .into_iter()
                .take(remaining),
        );
    }
    suggestions
}

fn lap_facts(
    car_code: i32,
    track_label: &str,
    created_at_ms: i64,
    lap_number: i32,
    tyre: Option<TyreCompound>,
    catalog: &Catalog,
) -> LapEventFacts {
    LapEventFacts {
        created_at_ms,
        track_label: Some(track_label.to_owned()),
        car_name: catalog.car_name(car_code).map(str::to_owned),
        car_class: catalog.car(car_code).and_then(|car| car.car_class.clone()),
        tyre_family: tyre.map(|compound| compound.family().to_owned()),
        tyre_tier: tyre.map(|compound| compound.tier_name().to_owned()),
        lap_number,
    }
}

fn parse_rfc3339_ms(value: &str) -> Option<i64> {
    let parsed = OffsetDateTime::parse(value, &Rfc3339).ok()?;
    i64::try_from(parsed.unix_timestamp_nanos() / 1_000_000).ok()
}
