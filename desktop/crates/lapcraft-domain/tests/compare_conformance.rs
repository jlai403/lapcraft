use lapcraft_domain::Sample;
use lapcraft_domain::clip::TrackProgress;
use serde::Deserialize;

#[derive(Deserialize)]
struct CompareFixture {
    cases: Vec<CompareCase>,
}

#[derive(Deserialize)]
struct CompareCase {
    name: String,
    primary: Vec<FixtureSample>,
    reference: Vec<FixtureSample>,
    has_alignment: bool,
    axis: Option<Vec<f32>>,
    queries: Option<Vec<AlignmentQuery>>,
}

#[derive(Deserialize)]
struct FixtureSample {
    time_ms: i64,
    x: f32,
    z: f32,
}

#[derive(Deserialize)]
struct AlignmentQuery {
    percent: f32,
    lap_time_ms: i32,
    time_ms: i32,
}

fn samples(input: &[FixtureSample]) -> Vec<Sample> {
    input
        .iter()
        .map(|entry| {
            let mut sample = Sample::test_sample(entry.time_ms * 1_000_000, 1, 0);
            sample.position_x = entry.x;
            sample.position_z = entry.z;
            sample
        })
        .collect()
}

#[test]
fn track_alignment_matches_android_conformance_fixture() {
    let bytes = lapcraft_conformance::fixture_bytes("compare/alignment").unwrap();
    let fixture: CompareFixture = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(fixture.cases.len(), 4);
    for case in fixture.cases {
        let primary = samples(&case.primary);
        let reference = samples(&case.reference);
        let alignment = TrackProgress::align(&primary, &reference, 0);
        assert_eq!(
            alignment.is_some(),
            case.has_alignment,
            "case {} alignment presence",
            case.name
        );
        let Some(alignment) = alignment else {
            continue;
        };
        let expected_axis = case.axis.expect("axis for aligned case");
        assert_eq!(expected_axis.len(), reference.len(), "case {}", case.name);
        for (index, expected) in expected_axis.into_iter().enumerate() {
            let actual = alignment.axis_percent_of_sample(index);
            assert!(
                (actual - expected).abs() <= 0.01,
                "case {} index {index}: expected {expected}, got {actual}",
                case.name
            );
        }
        for query in case.queries.expect("queries for aligned case") {
            let actual = alignment.reference_time_at(query.percent, query.lap_time_ms);
            assert!(
                (actual - query.time_ms).abs() <= 1,
                "case {} percent {}: expected {}, got {actual}",
                case.name,
                query.percent,
                query.time_ms
            );
        }
    }
}
