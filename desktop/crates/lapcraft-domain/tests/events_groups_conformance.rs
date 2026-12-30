use lapcraft_domain::events::{CachedEvent, EventGroupLap, LapEventGroup, event_groups};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<GroupCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroupCase {
    name: String,
    laps: Vec<EventGroupLap>,
    cache: Vec<CachedEvent>,
    now_ms: i64,
    groups: Vec<LapEventGroup>,
}

fn fixture() -> Fixture {
    let bytes = lapcraft_conformance::fixture_bytes("events/groups").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn grouping_rules_match_android_results() {
    let fixture = fixture();
    assert!(!fixture.cases.is_empty());
    for case in fixture.cases {
        let groups = event_groups(&case.laps, &case.cache, case.now_ms);
        assert_eq!(groups, case.groups, "groups for {}", case.name);
    }
}
