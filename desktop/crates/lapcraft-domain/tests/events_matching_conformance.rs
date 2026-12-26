use lapcraft_domain::events::{CachedEvent, EventReason, EventTag, LapEventFacts, match_event};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<MatchCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatchCase {
    name: String,
    facts: LapEventFacts,
    events: Vec<CachedEvent>,
    expected_tag: Option<EventTag>,
    expected_suggestions: Vec<ExpectedSuggestion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedSuggestion {
    event_id: String,
    score: i32,
    reasons: Vec<EventReason>,
}

fn fixture() -> Fixture {
    let bytes = lapcraft_conformance::fixture_bytes("events/matching").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn matching_rules_match_android_results() {
    let fixture = fixture();
    assert!(!fixture.cases.is_empty());
    for case in fixture.cases {
        let result = match_event(&case.facts, &case.events);
        assert_eq!(result.tag, case.expected_tag, "tag for {}", case.name);
        assert_eq!(
            result.suggestions.len(),
            case.expected_suggestions.len(),
            "suggestion count for {}",
            case.name
        );
        for (suggestion, expected) in result
            .suggestions
            .iter()
            .zip(case.expected_suggestions.iter())
        {
            assert_eq!(
                suggestion.event.id, expected.event_id,
                "event for {}",
                case.name
            );
            assert_eq!(suggestion.score, expected.score, "score for {}", case.name);
            assert_eq!(
                suggestion.reasons, expected.reasons,
                "reasons for {}",
                case.name
            );
        }
    }
}
