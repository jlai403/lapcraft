use lapcraft_domain::profile::{
    DriverProfile, RATING_MAX_AGE_MS, merge_profile, needs_refresh, rating_label,
    rating_with_age_label, valid_archive_profile,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RulesFixture {
    normalize: Vec<NormalizeCase>,
    valid_archive: Vec<ArchiveCase>,
    save_merge: Vec<SaveMergeCase>,
    rating_labels: Vec<RatingLabelCase>,
    rating_age_labels: Vec<RatingAgeCase>,
    needs_refresh: Vec<RefreshCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NormalizeCase {
    name: String,
    input: DriverProfile,
    expected: DriverProfile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchiveCase {
    name: String,
    input: DriverProfile,
    expected: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveMergeCase {
    name: String,
    existing: Option<DriverProfile>,
    incoming: DriverProfile,
    expected: DriverProfile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RatingLabelCase {
    name: String,
    profile: DriverProfile,
    expected: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RatingAgeCase {
    name: String,
    profile: DriverProfile,
    now_ms: i64,
    offset_seconds: i32,
    expected: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshCase {
    name: String,
    profile: DriverProfile,
    now_ms: i64,
    expect_rating: bool,
    max_age_ms: i64,
    expected: bool,
}

fn fixture() -> RulesFixture {
    let bytes = lapcraft_conformance::fixture_bytes("profiles/rules").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn normalize_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.normalize.is_empty());
    for case in fixture.normalize {
        assert_eq!(case.input.normalized(), case.expected, "{}", case.name);
    }
}

#[test]
fn archive_validation_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.valid_archive.is_empty());
    for case in fixture.valid_archive {
        assert_eq!(
            valid_archive_profile(&case.input),
            case.expected,
            "{}",
            case.name
        );
    }
}

#[test]
fn save_merge_matches_android_rules() {
    let fixture = fixture();
    assert!(!fixture.save_merge.is_empty());
    for case in fixture.save_merge {
        assert_eq!(
            merge_profile(case.existing.as_ref(), case.incoming),
            case.expected,
            "{}",
            case.name
        );
    }
}

#[test]
fn rating_labels_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.rating_labels.is_empty());
    for case in fixture.rating_labels {
        assert_eq!(rating_label(&case.profile), case.expected, "{}", case.name);
    }
}

#[test]
fn rating_age_labels_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.rating_age_labels.is_empty());
    for case in fixture.rating_age_labels {
        assert_eq!(
            rating_with_age_label(&case.profile, case.now_ms, case.offset_seconds),
            case.expected,
            "{}",
            case.name
        );
    }
}

#[test]
fn refresh_rules_match_android_rules() {
    let fixture = fixture();
    assert!(!fixture.needs_refresh.is_empty());
    for case in fixture.needs_refresh {
        assert_eq!(
            needs_refresh(
                &case.profile,
                case.now_ms,
                case.expect_rating,
                case.max_age_ms
            ),
            case.expected,
            "{}",
            case.name
        );
    }
    assert_eq!(RATING_MAX_AGE_MS, 3_600_000);
}

#[test]
fn profile_uses_camel_case_json_fields() {
    let profile: DriverProfile = serde_json::from_str(
        r#"{"psnId":"driver_test","nickname":"Driver One","countryCode":"JP","dr":"B","sr":"S","fetchedAtMs":1798113600000,"notFound":true}"#,
    )
    .unwrap();
    assert_eq!(profile.psn_id, "driver_test");
    assert_eq!(profile.country_code.as_deref(), Some("JP"));
    assert_eq!(profile.fetched_at_ms, Some(1_798_113_600_000));
    assert!(profile.not_found);
    let encoded = serde_json::to_value(&profile).unwrap();
    assert_eq!(encoded["psnId"], "driver_test");
    assert_eq!(encoded["fetchedAtMs"], 1_798_113_600_000_i64);
    assert_eq!(encoded["notFound"], true);
}
