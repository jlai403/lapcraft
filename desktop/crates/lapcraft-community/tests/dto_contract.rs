mod support;

use std::collections::BTreeMap;

use lapcraft_community::dto::{
    AccountBody, BoardResponse, ClipCompleteBody, ClipPartBody, ClipStartBody, ClipTicketBody,
    DraftBody, EventBody, LapBody, OtpBody, ProblemBody, SettingsBody, SettingsResponse,
    draft_body,
};
use lapcraft_community::{AccountProfile, BoardSort, LapMetadata, PublishedLap, record_of};
use lapcraft_formats::{EventKind, LapOrigin, LapRecord, TyreCompound};
use support::sample_record;

#[test]
fn account_dto_round_trips() {
    let body = AccountBody {
        id: "account-1".to_owned(),
        email: "driver@example.com".to_owned(),
        psn: Some("Skino".to_owned()),
    };
    let json = serde_json::to_string(&body).unwrap();
    assert_eq!(
        json,
        r#"{"id":"account-1","email":"driver@example.com","psn":"Skino"}"#
    );
    assert_eq!(serde_json::from_str::<AccountBody>(&json).unwrap(), body);
    assert_eq!(
        body.profile(),
        AccountProfile {
            id: "account-1".to_owned(),
            email: "driver@example.com".to_owned(),
            psn: Some("Skino".to_owned()),
        }
    );
    let cleared = r#"{"id":"account-1","email":"driver@example.com","psn":null}"#;
    let parsed: AccountBody = serde_json::from_str(cleared).unwrap();
    assert_eq!(parsed.psn, None);
}

#[test]
fn otp_dto_sets_sign_in_type() {
    let body = OtpBody::sign_in("driver@example.com");
    let json = serde_json::to_value(&body).unwrap();
    assert_eq!(json["email"], "driver@example.com");
    assert_eq!(json["type"], "sign-in");
    let decoded: OtpBody = serde_json::from_value(json).unwrap();
    assert_eq!(decoded, body);
}

#[test]
fn settings_dtos_round_trip_maps() {
    let mut settings = BTreeMap::new();
    settings.insert("imperial_units".to_owned(), "true".to_owned());
    settings.insert("chart_window_seconds".to_owned(), "5".to_owned());
    let body = SettingsBody {
        settings: settings.clone(),
    };
    let encoded = serde_json::to_string(&body).unwrap();
    assert_eq!(
        encoded,
        r#"{"settings":{"chart_window_seconds":"5","imperial_units":"true"}}"#
    );
    let decoded: SettingsResponse = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.settings, settings);
}

#[test]
fn draft_body_maps_lap_record_fields() {
    let record = sample_record();
    let body = draft_body(&record, "lap-server-1");
    let json = serde_json::to_value(&body).unwrap();
    assert_eq!(json["id"], "lap-server-1");
    assert_eq!(json["capturedAt"], "2026-12-11T20:00:00Z");
    assert_eq!(json["lapTimeMs"], 95_842);
    assert_eq!(json["sampleRateHz"], 60);
    assert_eq!(json["trackId"], "suzuka");
    assert_eq!(json["trackLabel"], "Suzuka Circuit");
    assert_eq!(json["carCode"], 3529);
    assert_eq!(json["carName"], "Dallara SF23");
    assert_eq!(json["driverPsnId"], "driver_one");
    assert_eq!(json["driverCountry"], "GB");
    assert_eq!(json["tyre"], "RS");
    assert_eq!(json["tcs"], 2);
    assert_eq!(json["brakeBalance"], -1);
    assert_eq!(json["event"]["kind"], "daily");
    assert_eq!(json["event"]["label"], "Daily Race A");
    assert_eq!(json["event"]["startMs"], 1_700_000_000_000i64);
    let round_trip: DraftBody = serde_json::from_value(json).unwrap();
    assert_eq!(round_trip, body);
}

#[test]
fn draft_body_serializes_absent_optional_fields_as_null() {
    let mut record = sample_record();
    record.tyre = None;
    record.tcs = None;
    record.brake_balance = None;
    record.event = None;
    record.driver_country = None;
    let body = draft_body(&record, "lap-server-2");
    let json = serde_json::to_value(&body).unwrap();
    assert!(json["tyre"].is_null());
    assert!(json["tcs"].is_null());
    assert!(json["brakeBalance"].is_null());
    assert!(json["event"].is_null());
    assert!(json["driverCountry"].is_null());
}

#[test]
fn board_response_maps_laps_events_and_cursor() {
    let raw = r#"{
        "laps": [{
            "id": "lap-1",
            "lapTimeMs": 95842,
            "trackId": "suzuka",
            "trackLabel": "Suzuka Circuit",
            "carName": "Dallara SF23",
            "driverPsnId": "Skino",
            "driverCountry": "GB",
            "capturedAt": "2026-12-11T20:00:00.000Z",
            "publishedAt": "2026-12-11T20:00:10.000Z",
            "event": {"id": "tt-1", "kind": "time-trial", "label": "Time Trial", "startMs": null, "endMs": null},
            "hasClip": true,
            "futureField": "ignored"
        }],
        "next": "fastest~95842~lap-1"
    }"#;
    let body: BoardResponse = serde_json::from_str(raw).unwrap();
    let page = body.page();
    assert_eq!(page.next.as_deref(), Some("fastest~95842~lap-1"));
    let lap = &page.laps[0];
    assert_eq!(lap.id, "lap-1");
    assert_eq!(lap.track_label, "Suzuka Circuit");
    assert_eq!(lap.driver_country.as_deref(), Some("GB"));
    assert!(lap.has_clip);
    let event = lap.event.as_ref().unwrap();
    assert_eq!(event.kind, EventKind::TimeTrial);
    assert_eq!(event.start_ms, None);
    assert_eq!(BoardSort::Fastest.wire(), "fastest");
    assert_eq!(BoardSort::Newest.wire(), "newest");
}

#[test]
fn lap_body_maps_to_fetched_record() {
    let raw = support::lap_body_json("lap-12345678", "2026-12-12T00:00:00Z", &"a".repeat(64), 512);
    let body: LapBody = serde_json::from_str(&raw).unwrap();
    let metadata = body.metadata();
    assert_eq!(metadata.id, "lap-12345678");
    assert_eq!(metadata.state, "published");
    assert_eq!(metadata.check_status, "ok");
    assert_eq!(metadata.span_ms, 95_842);
    assert_eq!(metadata.tyre.as_deref(), Some("RS"));
    assert_eq!(metadata.telemetry.as_ref().unwrap().bytes, 512);
    assert_eq!(metadata.event.as_ref().unwrap().kind, EventKind::Daily);
    let record = record_of(&metadata);
    assert_eq!(record.schema_version, 4);
    assert_eq!(record.captured_at, "2026-12-11T20:00:00.000Z");
    assert_eq!(record.track_id, "suzuka");
    assert_eq!(record.track_label, "Suzuka Circuit");
    assert_eq!(record.car_code, 3529);
    assert_eq!(record.car_name, "Dallara SF23");
    assert_eq!(record.start_tick_nanos, 0);
    assert_eq!(record.end_tick_nanos, 95_842_000_000);
    assert_eq!(record.sample_rate_hz, 60);
    assert_eq!(record.lead_in_ms, 0);
    assert_eq!(record.driver_psn_id.as_deref(), Some("other_driver"));
    assert_eq!(record.driver_country.as_deref(), Some("JP"));
    assert_eq!(record.tyre, Some(TyreCompound::RacingSoft));
    assert_eq!(record.tcs, Some(2));
    assert_eq!(record.brake_balance, Some(-1));
    assert_eq!(record.origin, LapOrigin::Fetched);
    assert_eq!(
        record.published.as_ref().unwrap().id.as_str(),
        "lap-12345678"
    );
    assert_eq!(
        record.published.as_ref().unwrap().published_at.as_deref(),
        Some("2026-12-12T00:00:00Z")
    );
    let event = record.event.as_ref().unwrap();
    assert_eq!(event.id, "daily-1");
    assert_eq!(event.label, "Daily Race A");
    assert_eq!(event.start_ms, Some(1_700_000_000_000));
    let converted: LapRecord = metadata.into_record();
    assert_eq!(converted.published.unwrap().id, "lap-12345678");
}

#[test]
fn clip_dtos_round_trip() {
    let start = ClipStartBody { bytes: 1234 };
    assert_eq!(serde_json::to_string(&start).unwrap(), r#"{"bytes":1234}"#);
    let ticket: ClipTicketBody =
        serde_json::from_str(r#"{"uploadId":"u1","partBytes":8388608,"maxBytes":524288000}"#)
            .unwrap();
    assert_eq!(ticket.upload_id, "u1");
    assert_eq!(ticket.part_bytes, 8_388_608);
    assert_eq!(ticket.max_bytes, 524_288_000);
    let part = ClipPartBody {
        part_number: 2,
        etag: "etag-2".to_owned(),
    };
    let part_json = serde_json::to_value(&part).unwrap();
    assert_eq!(part_json["partNumber"], 2);
    let complete = ClipCompleteBody {
        upload_id: "u1".to_owned(),
        bytes: 20,
        parts: vec![part],
    };
    let complete_json = serde_json::to_string(&complete).unwrap();
    assert!(complete_json.contains(r#""uploadId":"u1""#));
    assert!(complete_json.contains(r#""partNumber":2"#));
    let decoded: ClipCompleteBody = serde_json::from_str(&complete_json).unwrap();
    assert_eq!(decoded, complete);
}

#[test]
fn problem_body_parses_refusal_fields() {
    let raw = r#"{
        "type": "https://lapcraft.jlai.ca/problems/invalid_request",
        "title": "Invalid request",
        "status": 400,
        "code": "invalid_request",
        "fields": [{"field": "lapTimeMs", "code": "out_of_range"}],
        "reason": "bad input",
        "retryAfterSec": 30
    }"#;
    let problem: ProblemBody = serde_json::from_str(raw).unwrap();
    assert_eq!(problem.code, "invalid_request");
    assert_eq!(problem.reason.as_deref(), Some("bad input"));
    assert_eq!(problem.fields.len(), 1);
    assert_eq!(problem.fields[0].field, "lapTimeMs");
    assert_eq!(problem.fields[0].code, "out_of_range");
    assert_eq!(problem.retry_after_sec, Some(30));
}

#[test]
fn published_lap_uses_camel_case_json() {
    let lap = PublishedLap {
        id: "lap-1".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
    };
    let json = serde_json::to_string(&lap).unwrap();
    assert_eq!(
        json,
        r#"{"id":"lap-1","publishedAt":"2026-12-12T00:00:00Z"}"#
    );
    let decoded: PublishedLap = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, lap);
}

#[test]
fn event_body_round_trips() {
    let event = EventBody {
        id: "manual-1".to_owned(),
        kind: "championship".to_owned(),
        label: "World Series".to_owned(),
        start_ms: Some(1),
        end_ms: Some(2),
    };
    let json = serde_json::to_string(&event).unwrap();
    assert_eq!(serde_json::from_str::<EventBody>(&json).unwrap(), event);
}

#[test]
fn lap_metadata_can_be_built_directly() {
    let metadata = LapMetadata {
        id: "lap-1".to_owned(),
        state: "draft".to_owned(),
        check_status: "pending".to_owned(),
        check_reason: None,
        lap_time_ms: 90_000,
        span_ms: 90_000,
        sample_rate_hz: 60,
        track_id: String::new(),
        track_label: String::new(),
        car_code: 1,
        car_name: "Car".to_owned(),
        driver_psn_id: None,
        driver_country: None,
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        tyre: None,
        tcs: None,
        brake_balance: None,
        event: None,
        telemetry: None,
        published_at: None,
    };
    let record = record_of(&metadata);
    assert_eq!(record.origin, LapOrigin::Fetched);
    assert_eq!(record.end_tick_nanos, 90_000_000_000);
}

#[test]
fn account_profile_carries_account_id() {
    let body: AccountBody =
        serde_json::from_str(r#"{"id":"account-1","email":"driver@example.com","psn":"Skino"}"#)
            .unwrap();
    let profile = body.profile();
    assert_eq!(profile.id, "account-1");
    assert_eq!(profile.email, "driver@example.com");
    assert_eq!(profile.psn.as_deref(), Some("Skino"));
}
