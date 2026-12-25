use std::collections::HashSet;

use lapcraft_domain::events::{
    CachedEvent, EventKind, iso_week_of, sport_mode_week_end, sport_mode_week_start,
};
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime, PrimitiveDateTime};

const GRIDSTATS_DATE_FORMAT: &str = "[year]-[month]-[day] [hour]:[minute]:[second]";
const ISO_DATE_FORMAT: &str = "[year]-[month]-[day]";

const EUROPE_COUNTRIES: &[&str] = &[
    "gb", "ie", "be", "lu", "nl", "fr", "de", "at", "ch", "it", "pt", "dk", "fi", "no", "se", "es",
    "ru", "ae", "za", "pl", "gr", "sa", "cz", "tr", "in", "hr", "si", "kw", "il", "ua", "bg", "hu",
    "qa", "ro", "bh", "lb", "om", "mt", "cy", "sk", "is",
];
const ASIA_COUNTRIES: &[&str] = &["jp", "hk", "tw", "sg", "my", "kr", "id", "th", "cn"];
const OCEANIA_COUNTRIES: &[&str] = &["au", "nz"];
const NORTH_AMERICA_COUNTRIES: &[&str] = &["us", "ca", "mx"];
const SOUTH_AMERICA_COUNTRIES: &[&str] = &[
    "br", "cl", "ar", "pe", "co", "pa", "cr", "ec", "gt", "sv", "py", "hn", "uy", "bo", "ni",
];

pub fn polyphony_region_folder(country_code: &str) -> i32 {
    polyphony_region_folder_for_country(country_code).unwrap_or(2)
}

pub fn polyphony_region_folder_for_country(country_code: &str) -> Option<i32> {
    let country = country_code.to_lowercase();
    if EUROPE_COUNTRIES.contains(&country.as_str()) {
        Some(2)
    } else if ASIA_COUNTRIES.contains(&country.as_str()) {
        Some(4)
    } else if OCEANIA_COUNTRIES.contains(&country.as_str()) {
        Some(5)
    } else if NORTH_AMERICA_COUNTRIES.contains(&country.as_str()) {
        Some(6)
    } else if SOUTH_AMERICA_COUNTRIES.contains(&country.as_str()) {
        Some(7)
    } else {
        None
    }
}

pub fn parse_gridstats_dailies(
    this_week: Option<&str>,
    next_week: Option<&str>,
    owner_daily: Option<&str>,
    now_ms: i64,
) -> Vec<CachedEvent> {
    let owner_results = parse_owner_daily(owner_daily);
    let mut events = Vec::new();
    for raw in [this_week, next_week].into_iter().flatten() {
        let Some(root) = parse_object(raw) else {
            continue;
        };
        let Some(data) = root.get("data").and_then(Value::as_array) else {
            continue;
        };
        for element in data {
            let Some(object) = element.as_object() else {
                continue;
            };
            let Some(race_type_raw) = get_text(object, "race_type") else {
                continue;
            };
            let race_label = normalize_race_type(&race_type_raw);
            let track = get_text(object, "track_name");
            let begin = get_text(object, "begin_date");
            let car_class = get_text(object, "car_class");
            let laps = get_text(object, "laps").and_then(|value| value.parse::<i32>().ok());
            let regulation = object
                .get("raw_payload")
                .and_then(Value::as_object)
                .and_then(|payload| payload.get("regulation"))
                .and_then(Value::as_object);
            let tyre_family = regulation.and_then(|value| get_text(value, "tire"));
            let compounds = regulation
                .and_then(|value| {
                    value
                        .get("required_compounds")
                        .and_then(Value::as_array)
                        .map(|array| array.iter().filter_map(primitive_text).collect())
                        .or_else(|| {
                            value
                                .get("compounds")
                                .and_then(Value::as_array)
                                .map(|array| array.iter().filter_map(primitive_text).collect())
                        })
                })
                .unwrap_or_default();
            let meta_car = object
                .get("meta_car")
                .and_then(Value::as_object)
                .and_then(|meta| get_text(meta, "name"));
            let other_cars = object
                .get("other_cars")
                .and_then(Value::as_array)
                .map(|cars| {
                    cars.iter()
                        .filter_map(|car| car.as_object().and_then(|car| get_text(car, "name")))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let mut cars = Vec::new();
            if let Some(meta_car) = meta_car {
                cars.push(meta_car);
            }
            cars.extend(other_cars);
            let Some(start_ms) = daily_week_start(begin.as_deref()) else {
                continue;
            };
            let end_ms = sport_mode_week_end(start_ms);
            let id = format!("daily-{race_label}-{}", begin.as_deref().unwrap_or(""));
            let owner_car = owner_results
                .iter()
                .find(|owner| {
                    normalize_race_type(&owner.race_type) == race_label
                        && (track.is_none() || owner.track_name.as_ref() == track.as_ref())
                })
                .and_then(|owner| owner.car_name.clone());
            events.push(CachedEvent {
                id,
                kind: EventKind::Daily,
                label: format!("{race_label} · W{}", iso_week_of(start_ms)),
                series: None,
                round: None,
                car_class,
                track_name: track,
                owner_car_name: owner_car,
                start_ms,
                end_ms,
                source: "gridstats".to_owned(),
                fetched_at_ms: now_ms,
                laps,
                tyre_family,
                tyre_compounds: compounds,
                cars,
            });
        }
    }
    let mut seen = HashSet::new();
    events
        .into_iter()
        .filter(|event| seen.insert(event.id.clone()))
        .collect()
}

pub fn parse_gridstats_time_trials(
    tt_live: Option<&str>,
    owner_tt: Option<&str>,
    now_ms: i64,
) -> Vec<CachedEvent> {
    let owner_results = parse_owner_tt(owner_tt);
    let Some(raw) = tt_live else {
        return Vec::new();
    };
    let Some(root) = parse_object(raw) else {
        return Vec::new();
    };
    let Some(data) = root.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    for element in data {
        let Some(object) = element.as_object() else {
            continue;
        };
        let Some(event_id) = get_text(object, "event_id") else {
            continue;
        };
        let title = get_text(object, "title").map(|value| value.trim().to_owned());
        let track = get_text(object, "track_name").or_else(|| get_text(object, "track"));
        let begin = get_text(object, "begin_date");
        let end = get_text(object, "end_date");
        let required_car = get_text(object, "car_name");
        let regulation = object.get("regulation").and_then(Value::as_object);
        let tyre_family = regulation.and_then(|value| get_text(value, "tire"));
        let compounds = regulation
            .and_then(|value| value.get("compounds"))
            .and_then(Value::as_array)
            .map(|array| array.iter().filter_map(primitive_text).collect())
            .unwrap_or_default();
        let Some(start_ms) = parse_date(begin.as_deref()) else {
            continue;
        };
        let end_ms = parse_date(end.as_deref()).unwrap_or(start_ms);
        let owner_car = owner_results
            .iter()
            .find(|owner| owner.event_id == event_id)
            .and_then(|owner| owner.car_name.clone());
        let label = match track.as_deref().filter(|value| !value.trim().is_empty()) {
            Some(track) => format!("Time Trial · {track}"),
            None => match title.as_deref().filter(|value| !value.trim().is_empty()) {
                Some(title) => title.to_owned(),
                None => "Time Trial".to_owned(),
            },
        };
        events.push(CachedEvent {
            id: format!("tt-{event_id}"),
            kind: EventKind::TimeTrial,
            label,
            series: None,
            round: None,
            car_class: None,
            track_name: track,
            owner_car_name: owner_car,
            start_ms,
            end_ms,
            source: "gridstats".to_owned(),
            fetched_at_ms: now_ms,
            laps: None,
            tyre_family,
            tyre_compounds: compounds,
            cars: required_car.into_iter().collect(),
        });
    }
    let mut seen = HashSet::new();
    events
        .into_iter()
        .filter(|event| seen.insert(event.id.clone()))
        .collect()
}

pub fn parse_polyphony_active(raw: &str, now_ms: i64) -> Vec<CachedEvent> {
    let Some(root) = parse_object(raw) else {
        return Vec::new();
    };
    let Some(result) = root.get("result").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut merged: Vec<CachedEvent> = Vec::new();
    for element in result {
        let Some(object) = element.as_object() else {
            continue;
        };
        let title_map = object
            .get("championship_title_map")
            .and_then(Value::as_object);
        let title = title_map
            .and_then(|map| get_text(map, "GB"))
            .or_else(|| title_map.and_then(|map| get_text(map, "US")))
            .unwrap_or_else(|| "World Series".to_owned());
        let series_map = object.get("season_title_map").and_then(Value::as_object);
        let series = series_map
            .and_then(|map| get_text(map, "GB"))
            .or_else(|| series_map.and_then(|map| get_text(map, "US")));
        let cup = cup_name(series.as_deref(), Some(&title));
        let Some(season_id) = get_text(object, "season_id") else {
            continue;
        };
        let Some(series_id) = get_text(object, "series_id") else {
            continue;
        };
        let Some(rounds) = object.get("rounds").and_then(Value::as_array) else {
            continue;
        };
        for round in rounds {
            let Some(round_object) = round.as_object() else {
                continue;
            };
            let Some(round_id) =
                get_text(round_object, "round_id").and_then(|value| value.parse::<i32>().ok())
            else {
                continue;
            };
            let car_class_raw = get_text(round_object, "car_class");
            let car_class = map_car_class(car_class_raw.as_deref());
            let Some(start) = get_text(round_object, "start_date") else {
                continue;
            };
            let end = get_text(round_object, "end_date").unwrap_or_else(|| start.clone());
            let Some(start_ms) = parse_rfc3339_ms(&start) else {
                continue;
            };
            let end_ms = parse_rfc3339_ms(&end).unwrap_or(start_ms);
            let id = format!("champ-{series_id}-{season_id}-r{round_id}");
            if let Some(existing) = merged.iter_mut().find(|event| event.id == id) {
                existing.start_ms = existing.start_ms.min(start_ms);
                existing.end_ms = existing.end_ms.max(end_ms);
            } else {
                merged.push(CachedEvent {
                    id,
                    kind: EventKind::Championship,
                    label: championship_label(cup, &title, series.as_deref(), round_id),
                    series: series.clone(),
                    round: Some(round_id),
                    car_class,
                    track_name: None,
                    owner_car_name: None,
                    start_ms,
                    end_ms,
                    source: "polyphony-cdn".to_owned(),
                    fetched_at_ms: now_ms,
                    laps: None,
                    tyre_family: None,
                    tyre_compounds: Vec::new(),
                    cars: Vec::new(),
                });
            }
        }
    }
    merged
}

struct OwnerDaily {
    race_type: String,
    track_name: Option<String>,
    car_name: Option<String>,
}

struct OwnerTt {
    event_id: String,
    car_name: Option<String>,
}

fn parse_owner_daily(raw: Option<&str>) -> Vec<OwnerDaily> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let Some(root) = parse_object(raw) else {
        return Vec::new();
    };
    let Some(results) = root.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|element| {
            let object = element.as_object()?;
            let race_type = get_text(object, "race_type")?;
            Some(OwnerDaily {
                race_type,
                track_name: get_text(object, "track_name"),
                car_name: get_text(object, "car_name"),
            })
        })
        .collect()
}

fn parse_owner_tt(raw: Option<&str>) -> Vec<OwnerTt> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let Some(root) = parse_object(raw) else {
        return Vec::new();
    };
    let Some(results) = root.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|element| {
            let object = element.as_object()?;
            let event_id = get_text(object, "event_id")?;
            Some(OwnerTt {
                event_id,
                car_name: get_text(object, "car_name"),
            })
        })
        .collect()
}

fn normalize_race_type(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.to_lowercase().starts_with("daily race") {
        trimmed.to_owned()
    } else {
        format!("Daily Race {trimmed}")
    }
}

fn daily_week_start(begin: Option<&str>) -> Option<i64> {
    let begin = begin?;
    let trimmed = begin.trim();
    if trimmed.is_empty() {
        return None;
    }
    let date_part = trimmed.chars().take(10).collect::<String>();
    let format = time::format_description::parse_borrowed::<1>(ISO_DATE_FORMAT).ok()?;
    let date = Date::parse(&date_part, &format).ok()?;
    Some(sport_mode_week_start(date))
}

fn parse_date(value: Option<&str>) -> Option<i64> {
    let value = value?;
    if value.trim().is_empty() {
        return None;
    }
    let format = time::format_description::parse_borrowed::<1>(GRIDSTATS_DATE_FORMAT).ok()?;
    let parsed = PrimitiveDateTime::parse(value.trim(), &format).ok()?;
    Some(parsed.assume_utc().unix_timestamp() * 1000)
}

fn parse_rfc3339_ms(value: &str) -> Option<i64> {
    let parsed = OffsetDateTime::parse(value, &Rfc3339).ok()?;
    i64::try_from(parsed.unix_timestamp_nanos() / 1_000_000).ok()
}

fn map_car_class(raw: Option<&str>) -> Option<String> {
    let label = match raw {
        Some("CAR_CLASS_GR1") => "Gr.1",
        Some("CAR_CLASS_GR2") => "Gr.2",
        Some("CAR_CLASS_GR3") => "Gr.3",
        Some("CAR_CLASS_GR4") => "Gr.4",
        Some("CAR_CLASS_GRB") => "Gr.B",
        Some("CAR_CLASS_GRX") => "Gr.X",
        Some("CAR_CLASS_GRN") => "Gr.N",
        _ => return None,
    };
    Some(label.to_owned())
}

fn cup_name(series: Option<&str>, title: Option<&str>) -> Option<&'static str> {
    for text in [series, title].into_iter().flatten() {
        if text.contains("Manufacturers Cup") {
            return Some("Manufacturers Cup");
        }
        if text.contains("Nations Cup") {
            return Some("Nations Cup");
        }
    }
    None
}

fn championship_label(
    cup: Option<&str>,
    title: &str,
    series: Option<&str>,
    round_id: i32,
) -> String {
    let dot = " · ";
    let Some(cup) = cup else {
        return format!("{title}{dot}R{round_id}");
    };
    let cup_in_title = title.contains(cup);
    let event_name = if cup_in_title {
        series.map(str::to_owned)
    } else if let Some(remainder) = title.strip_prefix("World Series") {
        let trimmed = remainder.trim_end();
        if trimmed.is_empty() || trimmed.starts_with(' ') {
            Some(trimmed.to_owned())
        } else {
            Some(format!(" {trimmed}"))
        }
    } else {
        Some(title.to_owned())
    };
    let head = match event_name.as_deref() {
        Some(name) if !name.trim().is_empty() => {
            if cup_in_title {
                format!("{cup} · {name}")
            } else {
                format!("{cup}{name}")
            }
        }
        _ => cup.to_owned(),
    };
    format!("{head}{dot}R{round_id}")
}

fn parse_object(raw: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(raw).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

fn get_text(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(primitive_text)
}

fn primitive_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}
