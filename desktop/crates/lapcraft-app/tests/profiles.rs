use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use lapcraft_app::net::{HttpRequest, HttpResponse, HttpTransport};
use lapcraft_app::profiles::{
    GridStatsClient, ProfileError, merge_imported_profiles, refresh_profiles, stale_driver_psns,
};
use lapcraft_domain::profile::DriverProfile;
use lapcraft_storage::{ImportReport, ProfileBook};

struct FakeTransport {
    requests: Mutex<Vec<HttpRequest>>,
    responses: Mutex<VecDeque<Result<HttpResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: impl IntoIterator<Item = Result<HttpResponse, String>>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into_iter().collect()),
        }
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpTransport for FakeTransport {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("unexpected request".to_owned()))
    }
}

fn response(status: u16, body: &str) -> Result<HttpResponse, String> {
    Ok(HttpResponse {
        status,
        body: body.to_owned(),
    })
}

fn profile(psn_id: &str, nickname: &str) -> DriverProfile {
    DriverProfile {
        psn_id: psn_id.to_owned(),
        nickname: nickname.to_owned(),
        country_code: Some("JP".to_owned()),
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(1_798_113_600_000),
        not_found: false,
    }
}

fn transport_arc(transport: &Arc<FakeTransport>) -> Arc<dyn HttpTransport> {
    transport.clone()
}

#[test]
fn api_key_uses_batch_endpoint_with_headers_and_deduplicates() {
    let transport = Arc::new(FakeTransport::new([response(
        200,
        r#"{"drivers":[
            {"PSN_ID":"psn_a","Nickname":"Alpha","DR":"B","SR":"S","country_code":"jp"},
            {"PSN_ID":"psn_b","Nickname":"Beta","DR":"C","SR":"B","country_code":"gb"}
        ]}"#,
    )]));
    let client = GridStatsClient::new(transport_arc(&transport), Some("key_test".to_owned()));
    let ids = vec![
        " psn_a ".to_owned(),
        "psn_b".to_owned(),
        "psn_a".to_owned(),
        "   ".to_owned(),
    ];

    let profiles = client.fetch_batch(&ids).unwrap();

    assert_eq!(profiles.len(), 2);
    assert_eq!(profiles[0].psn_id, "psn_a");
    assert_eq!(profiles[0].nickname, "Alpha");
    assert_eq!(profiles[0].country_code.as_deref(), Some("JP"));
    assert_eq!(profiles[1].psn_id, "psn_b");
    assert!(profiles.iter().all(|item| item.fetched_at_ms.is_some()));
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://gt-gridstats.com/api/racers/psn_a,psn_b"
    );
    assert_eq!(requests[0].bearer.as_deref(), Some("key_test"));
    assert_eq!(requests[0].accept, "application/json");

    let empty = Arc::new(FakeTransport::new([]));
    let empty_client = GridStatsClient::new(transport_arc(&empty), None);
    assert!(
        empty_client
            .fetch_batch(&[" ".to_owned()])
            .unwrap()
            .is_empty()
    );
    assert!(empty.requests().is_empty());
}

#[test]
fn batch_rejects_more_than_sixteen_drivers() {
    let transport = Arc::new(FakeTransport::new([]));
    let client = GridStatsClient::new(transport_arc(&transport), None);
    let ids: Vec<String> = (0..17).map(|index| format!("driver_{index}")).collect();

    let error = client.fetch_batch(&ids).unwrap_err();

    assert_eq!(error.to_string(), "Batch lookup is limited to 16 drivers.");
    assert_eq!(error, ProfileError::BatchTooLarge);
    assert!(transport.requests().is_empty());
}

#[test]
fn api_statuses_map_to_android_messages() {
    let cases = [
        (401, "GT GridStats API key was rejected."),
        (429, "GT GridStats rate limit hit; try again in a minute."),
        (422, "GT GridStats rejected the request."),
        (404, "No GT GridStats profile found for that PSN ID."),
        (500, "GT GridStats returned HTTP 500."),
    ];
    for (status, expected) in cases {
        let transport = Arc::new(FakeTransport::new([response(status, "")]));
        let client = GridStatsClient::new(transport_arc(&transport), Some("key_test".to_owned()));

        let error = client.fetch("driver_test").unwrap_err();

        assert_eq!(error.to_string(), expected, "status {status}");
        let requests = transport.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].url,
            "https://gt-gridstats.com/api/racers/driver_test"
        );
        assert_eq!(requests[0].bearer.as_deref(), Some("key_test"));
        assert_eq!(requests[0].accept, "application/json");
    }

    let not_found_transport = Arc::new(FakeTransport::new([response(404, "")]));
    let not_found_client = GridStatsClient::new(
        transport_arc(&not_found_transport),
        Some("key_test".to_owned()),
    );
    assert_eq!(
        not_found_client
            .fetch_batch(&["driver_test".to_owned()])
            .unwrap(),
        Vec::new()
    );
}

#[test]
fn http_request_debug_redacts_bearer() {
    let request = HttpRequest {
        url: "https://gt-gridstats.com/api/racers/driver_test".to_owned(),
        bearer: Some("key_secret_value".to_owned()),
        accept: "application/json",
    };

    let debug = format!("{request:?}");

    assert!(!debug.contains("key_secret_value"));
    assert!(debug.contains("[redacted]"));
}

#[test]
fn transport_errors_are_reported() {
    let transport = Arc::new(FakeTransport::new([Err("connection refused".to_owned())]));
    let client = GridStatsClient::new(transport_arc(&transport), None);

    let error = client.fetch("driver_test").unwrap_err();

    assert_eq!(
        error,
        ProfileError::Transport("connection refused".to_owned())
    );
    assert!(error.to_string().contains("connection refused"));
}

#[test]
fn html_fallback_encodes_psn_and_reads_optional_flag() {
    let transport = Arc::new(FakeTransport::new([response(200, "<h1>Driver One</h1>")]));
    let client = GridStatsClient::new(transport_arc(&transport), None);

    let profile = client.fetch("  driver test  ").unwrap();

    assert_eq!(profile.psn_id, "driver test");
    assert_eq!(profile.nickname, "Driver One");
    assert_eq!(profile.country_code, None);
    assert_eq!(profile.dr, None);
    assert_eq!(profile.sr, None);
    assert!(profile.fetched_at_ms.is_some());
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://gt-gridstats.com/player/driver%20test"
    );
    assert_eq!(requests[0].bearer, None);
    assert_eq!(requests[0].accept, "text/html");
}

#[test]
fn html_fallback_reads_flag_and_maps_not_found() {
    let transport = Arc::new(FakeTransport::new([
        response(
            200,
            "<h1>Driver Two</h1><img src=\"https://flagcdn.com/w20/gb.png\">",
        ),
        response(404, ""),
    ]));
    let client = GridStatsClient::new(transport_arc(&transport), Some("   ".to_owned()));

    let profile = client.fetch("driver_two").unwrap();
    assert_eq!(profile.country_code.as_deref(), Some("GB"));

    let error = client.fetch("missing_driver").unwrap_err();
    assert_eq!(
        error.to_string(),
        "No GT GridStats profile found for that PSN ID."
    );
}

#[test]
fn refresh_profiles_saves_successes_and_keeps_cached_fields_on_failure() {
    let mut book = ProfileBook::default();
    book.save(DriverProfile {
        psn_id: "driver_fail".to_owned(),
        nickname: "Cached Name".to_owned(),
        country_code: Some("JP".to_owned()),
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(1_798_113_600_000),
        not_found: false,
    });
    let old_stamp = 1_600_000_000_000;
    book.save(DriverProfile {
        psn_id: "driver_ok".to_owned(),
        nickname: "Old Name".to_owned(),
        country_code: None,
        dr: Some("C".to_owned()),
        sr: Some("B".to_owned()),
        fetched_at_ms: Some(old_stamp),
        not_found: false,
    });
    let transport = Arc::new(FakeTransport::new([
        response(
            200,
            "<h1>Driver OK</h1><img src=\"https://flagcdn.com/w20/jp.png\">",
        ),
        response(500, ""),
    ]));
    let client = GridStatsClient::new(transport_arc(&transport), None);

    let results = refresh_profiles(
        &mut book,
        &client,
        &["driver_ok".to_owned(), "driver_fail".to_owned()],
    );

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].0, "driver_ok");
    let fetched = results[0].1.clone().unwrap();
    assert_eq!(fetched.nickname, "Driver OK");
    assert_eq!(results[1].0, "driver_fail");
    assert_eq!(results[1].1, Err(ProfileError::Http(500)));

    let saved_ok = book.profile("driver_ok").unwrap();
    assert_eq!(saved_ok.nickname, "Driver OK");
    assert_eq!(saved_ok.country_code.as_deref(), Some("JP"));
    assert_eq!(saved_ok.dr.as_deref(), Some("C"));
    assert_eq!(saved_ok.sr.as_deref(), Some("B"));
    assert!(saved_ok.fetched_at_ms.is_some());
    assert_ne!(saved_ok.fetched_at_ms, Some(old_stamp));

    let cached_fail = book.profile("driver_fail").unwrap();
    assert_eq!(cached_fail, &profile("driver_fail", "Cached Name"));

    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url, "https://gt-gridstats.com/player/driver_ok");
    assert_eq!(
        requests[1].url,
        "https://gt-gridstats.com/player/driver_fail"
    );
}

#[test]
fn stale_driver_psns_covers_untagged_and_stale_profiles() {
    let now_ms = 1_798_113_600_000;
    let mut book = ProfileBook::default();
    book.save(DriverProfile {
        psn_id: "missing_rating".to_owned(),
        nickname: "Missing Rating".to_owned(),
        country_code: None,
        dr: None,
        sr: None,
        fetched_at_ms: Some(now_ms),
        not_found: false,
    });
    book.save(DriverProfile {
        psn_id: "fresh_rating".to_owned(),
        nickname: "Fresh Rating".to_owned(),
        country_code: None,
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(now_ms),
        not_found: false,
    });
    book.save(DriverProfile {
        psn_id: "old_rating".to_owned(),
        nickname: "Old Rating".to_owned(),
        country_code: None,
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(now_ms - 3_600_001),
        not_found: false,
    });
    book.save(DriverProfile {
        psn_id: "at_limit".to_owned(),
        nickname: "At Limit".to_owned(),
        country_code: None,
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(now_ms - 3_600_000),
        not_found: false,
    });
    book.save(DriverProfile {
        psn_id: "not_found_recent".to_owned(),
        nickname: "Not Found".to_owned(),
        country_code: None,
        dr: None,
        sr: None,
        fetched_at_ms: Some(now_ms - 1_000),
        not_found: true,
    });
    let lap_psns: Vec<String> = [
        "",
        "   ",
        "missing_profile",
        "missing_rating",
        "fresh_rating",
        "old_rating",
        "at_limit",
        "not_found_recent",
        "missing_profile",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    assert_eq!(
        stale_driver_psns(&book, &lap_psns, now_ms, true),
        vec!["missing_profile", "missing_rating", "old_rating"]
    );
    assert_eq!(
        stale_driver_psns(&book, &lap_psns, now_ms, false),
        vec!["missing_profile", "old_rating"]
    );
}

#[test]
fn merge_imported_profiles_validates_and_preserves_existing_ratings() {
    let mut book = ProfileBook::default();
    book.save(DriverProfile {
        psn_id: "driver_test".to_owned(),
        nickname: "Old Name".to_owned(),
        country_code: Some("JP".to_owned()),
        dr: Some("B".to_owned()),
        sr: Some("S".to_owned()),
        fetched_at_ms: Some(1_798_113_600_000),
        not_found: true,
    });
    let report = ImportReport {
        profiles: vec![
            DriverProfile {
                psn_id: "driver_test".to_owned(),
                nickname: "Updated Name".to_owned(),
                country_code: None,
                dr: None,
                sr: None,
                fetched_at_ms: None,
                not_found: false,
            },
            DriverProfile {
                psn_id: "   ".to_owned(),
                nickname: "Blank".to_owned(),
                ..profile("blank_driver", "Blank")
            },
            DriverProfile {
                psn_id: "lower_country".to_owned(),
                nickname: "Lower Country".to_owned(),
                country_code: Some("gb".to_owned()),
                ..profile("lower_country", "Lower Country")
            },
            DriverProfile {
                psn_id: "other_driver".to_owned(),
                nickname: "Other Driver".to_owned(),
                country_code: Some("GB".to_owned()),
                dr: Some("A".to_owned()),
                sr: Some("A".to_owned()),
                fetched_at_ms: None,
                not_found: false,
            },
        ],
        ..ImportReport::default()
    };

    let imported = merge_imported_profiles(&mut book, &report);

    assert_eq!(imported, 2);
    assert_eq!(book.profiles.len(), 2);
    let existing = book.profile("driver_test").unwrap();
    assert_eq!(existing.nickname, "Updated Name");
    assert_eq!(existing.dr.as_deref(), Some("B"));
    assert_eq!(existing.sr.as_deref(), Some("S"));
    assert_eq!(existing.fetched_at_ms, Some(1_798_113_600_000));
    assert!(!existing.not_found);
    assert!(book.profile("lower_country").is_none());
    let other = book.profile("other_driver").unwrap();
    assert_eq!(other.nickname, "Other Driver");
    assert_eq!(other.dr.as_deref(), Some("A"));
}
