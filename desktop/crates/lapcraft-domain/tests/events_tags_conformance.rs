use std::collections::BTreeSet;

use lapcraft_domain::events::{
    CachedEvent, EventKind, EventStatus, EventTag, event_range_label, iso_week_of,
    sport_mode_week_end, sport_mode_week_start, start_of_iso_week, week_start_label,
};
use serde::Deserialize;
use time::{Date, Month};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    match_key: Vec<MatchKeyCase>,
    normalized_daily: Vec<NormalizedDailyCase>,
    status: Vec<StatusCase>,
    dates: Vec<DateCase>,
    event_range_label: Vec<RangeLabelCase>,
    repaired_from: Vec<RepairCase>,
}

#[derive(Deserialize)]
struct MatchKeyCase {
    tag: EventTag,
    expected: String,
}

#[derive(Deserialize)]
struct NormalizedDailyCase {
    tag: EventTag,
    expected: EventTag,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusCase {
    tag: EventTag,
    now_ms: i64,
    cache_ids: Vec<String>,
    expected: EventStatus,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DateCase {
    epoch_ms: i64,
    iso_week_of: u8,
    week_start_label: String,
    start_of_iso_week: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RangeLabelCase {
    start_ms: i64,
    end_ms: i64,
    offset_seconds: i32,
    expected: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepairCase {
    tag: EventTag,
    events: Vec<CachedEvent>,
    created_at_ms: i64,
    expected: Option<EventTag>,
}

fn fixture() -> Fixture {
    let bytes = lapcraft_conformance::fixture_bytes("events/tags").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn match_key_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.match_key.is_empty());
    for case in fixture.match_key {
        assert_eq!(case.tag.match_key(), case.expected);
    }
}

#[test]
fn normalized_daily_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.normalized_daily.is_empty());
    for case in fixture.normalized_daily {
        assert_eq!(case.tag.normalized_daily(), case.expected);
    }
}

#[test]
fn status_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.status.is_empty());
    for case in fixture.status {
        let cache_ids = case.cache_ids.into_iter().collect::<BTreeSet<_>>();
        assert_eq!(case.tag.status(case.now_ms, &cache_ids), case.expected);
    }
}

#[test]
fn dates_and_labels_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.dates.is_empty());
    assert!(!fixture.event_range_label.is_empty());
    for case in fixture.dates {
        assert_eq!(iso_week_of(case.epoch_ms), case.iso_week_of);
        assert_eq!(week_start_label(case.epoch_ms), case.week_start_label);
        assert_eq!(start_of_iso_week(case.epoch_ms), case.start_of_iso_week);
    }
    for case in fixture.event_range_label {
        assert_eq!(
            event_range_label(case.start_ms, case.end_ms, case.offset_seconds),
            case.expected
        );
    }
}

#[test]
fn repaired_from_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.repaired_from.is_empty());
    for case in fixture.repaired_from {
        assert_eq!(
            case.tag.repaired_from(&case.events, case.created_at_ms),
            case.expected
        );
    }
}

#[test]
fn sport_mode_week_window_matches_android_rules() {
    let monday = Date::from_calendar_date(2026, Month::November, 16).unwrap();
    let start = sport_mode_week_start(monday);
    assert_eq!(start, 1_794_812_400_000);
    assert_eq!(sport_mode_week_end(start), 1_795_417_199_000);
}

#[test]
fn formats_reexports_event_types() {
    let tag: lapcraft_formats::EventTag = serde_json::from_str(
        r#"{"id":"daily-1","kind":"daily","label":"Daily Race A","startMs":1,"endMs":2}"#,
    )
    .unwrap();
    let kind: lapcraft_formats::EventKind = tag.kind;
    assert_eq!(kind, EventKind::Daily);
    assert_eq!(tag.match_key(), "daily-1");
}
