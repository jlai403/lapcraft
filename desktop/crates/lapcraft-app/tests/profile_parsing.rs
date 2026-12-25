use lapcraft_app::profiles::{parse_api_profile, parse_api_profiles, parse_gridstats_profile};
use lapcraft_domain::profile::DriverProfile;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ParsingFixture {
    api_batch: Vec<BatchCase>,
    api_single: Vec<SingleCase>,
    html: Vec<HtmlCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchCase {
    name: String,
    json: String,
    requested: Vec<String>,
    expected: Vec<DriverProfile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SingleCase {
    name: String,
    json: String,
    psn_id: String,
    expected: Option<DriverProfile>,
    expected_error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HtmlCase {
    name: String,
    html: String,
    psn_id: String,
    expected: Option<DriverProfile>,
    expected_error: Option<String>,
}

fn fixture() -> ParsingFixture {
    let bytes = lapcraft_conformance::fixture_bytes("profiles/parsing").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn api_batch_parsing_matches_android() {
    let fixture = fixture();
    assert!(!fixture.api_batch.is_empty());
    for case in fixture.api_batch {
        let profiles = parse_api_profiles(&case.json, &case.requested)
            .unwrap_or_else(|error| panic!("{}: {error}", case.name));
        assert_eq!(profiles, case.expected, "{}", case.name);
    }
}

#[test]
fn api_single_parsing_matches_android() {
    let fixture = fixture();
    assert!(!fixture.api_single.is_empty());
    for case in fixture.api_single {
        let result = parse_api_profile(&case.json, &case.psn_id);
        match result {
            Ok(profile) => {
                assert!(
                    case.expected_error.is_none(),
                    "{}: unexpected profile {profile:?}",
                    case.name
                );
                assert_eq!(Some(profile), case.expected, "{}", case.name);
            }
            Err(error) => {
                assert_eq!(
                    Some(error.to_string()),
                    case.expected_error,
                    "{}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn html_parsing_matches_android() {
    let fixture = fixture();
    assert!(!fixture.html.is_empty());
    for case in fixture.html {
        let result = parse_gridstats_profile(&case.html, &case.psn_id);
        match result {
            Ok(profile) => {
                assert!(
                    case.expected_error.is_none(),
                    "{}: unexpected profile {profile:?}",
                    case.name
                );
                assert_eq!(Some(profile), case.expected, "{}", case.name);
            }
            Err(error) => {
                assert_eq!(
                    Some(error.to_string()),
                    case.expected_error,
                    "{}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn invalid_numeric_entities_stay_literal() {
    let html = "<h1>A &#0; &#xD800; &#x110000; &unknown; &amp;B</h1>";
    let profile = parse_gridstats_profile(html, "driver_test").unwrap();
    assert_eq!(profile.nickname, "A &#0; &#xD800; &#x110000; &unknown; &B");
}
