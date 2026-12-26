use lapcraft_domain::events::CachedEvent;
use lapcraft_formats::{
    parse_gridstats_dailies, parse_gridstats_time_trials, parse_polyphony_active,
    polyphony_region_folder,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    dailies: Vec<DailyCase>,
    time_trials: Vec<TimeTrialCase>,
    polyphony_active: Vec<PolyphonyCase>,
    regions: Vec<RegionCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DailyCase {
    name: String,
    this_week: Option<String>,
    next_week: Option<String>,
    owner_daily: Option<String>,
    expected: Vec<CachedEvent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimeTrialCase {
    name: String,
    tt_live: Option<String>,
    owner_tt: Option<String>,
    expected: Vec<CachedEvent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PolyphonyCase {
    name: String,
    raw: String,
    expected: Vec<CachedEvent>,
}

#[derive(Deserialize)]
struct RegionCase {
    country: String,
    expected: i32,
}

fn fixture() -> Fixture {
    let bytes = lapcraft_conformance::fixture_bytes("events/feeds").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn gridstats_dailies_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.dailies.is_empty());
    for case in fixture.dailies {
        let events = parse_gridstats_dailies(
            case.this_week.as_deref(),
            case.next_week.as_deref(),
            case.owner_daily.as_deref(),
            0,
        );
        assert_eq!(events, case.expected, "dailies for {}", case.name);
    }
}

#[test]
fn daily_week_labels_and_window_match_android_rules() {
    let fixture = fixture();
    let case = fixture
        .dailies
        .iter()
        .find(|case| {
            case.expected
                .iter()
                .any(|event| event.label == "Daily Race A · W47")
        })
        .expect("daily case");
    let events = parse_gridstats_dailies(
        case.this_week.as_deref(),
        case.next_week.as_deref(),
        case.owner_daily.as_deref(),
        0,
    );
    assert_eq!(events[0].label, "Daily Race A · W47");
    assert_eq!(events[0].start_ms, 1_794_812_400_000);
    assert_eq!(events[0].end_ms, 1_795_417_199_000);
    assert_eq!(events.last().unwrap().label, "Daily Race B · W48");
}

#[test]
fn gridstats_time_trials_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.time_trials.is_empty());
    for case in fixture.time_trials {
        let events =
            parse_gridstats_time_trials(case.tt_live.as_deref(), case.owner_tt.as_deref(), 0);
        assert_eq!(events, case.expected, "time trials for {}", case.name);
    }
}

#[test]
fn polyphony_active_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.polyphony_active.is_empty());
    for case in fixture.polyphony_active {
        let events = parse_polyphony_active(&case.raw, 0);
        assert_eq!(events, case.expected, "polyphony for {}", case.name);
    }
}

#[test]
fn polyphony_region_folders_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.regions.is_empty());
    for case in fixture.regions {
        assert_eq!(
            polyphony_region_folder(&case.country),
            case.expected,
            "region for {}",
            case.country
        );
    }
}
