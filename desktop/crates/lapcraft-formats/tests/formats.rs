use lapcraft_domain::Sample;
use lapcraft_formats::{
    EventKind, EventTag, LapOrigin, LapRecord, LapTimeSource, TyreCompound, decode_telemetry,
    encode_telemetry, export_csv, setup_label, validate_telemetry_header,
};

#[test]
fn lap_record_round_trips_with_android_field_names() {
    let mut record = LapRecord::new("2026-11-22T10:00:00Z", 90_000);
    record.track_id = "suzuka".to_owned();
    record.track_label = "Suzuka Circuit".to_owned();
    record.car_code = 3474;
    record.car_name = "Honda NSX".to_owned();
    record.tyre = Some(TyreCompound::RacingSoft);
    record.tcs = Some(2);
    record.brake_balance = Some(-1);
    record.event = Some(EventTag {
        id: "daily-1".to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race A".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: true,
        start_ms: None,
        end_ms: None,
    });
    record.origin = LapOrigin::Captured;
    let json = record.to_json_pretty().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["schemaVersion"], 4);
    assert_eq!(value["circuitId"], "suzuka");
    assert_eq!(value["circuitLabel"], "Suzuka Circuit");
    assert_eq!(value["lapTimeSource"], "Reported");
    assert_eq!(value["tyre"], "RS");
    assert_eq!(value["origin"], "captured");
    assert_eq!(value["event"]["kind"], "daily");
    assert_eq!(LapRecord::from_json(&json).unwrap(), record);
}

#[test]
fn lap_record_reads_schema_two_and_ignores_unknown_fields() {
    let json = r#"{
        "schemaVersion": 2,
        "capturedAt": "2026-11-22T10:00:00Z",
        "lapTimeMs": 90000,
        "circuitLabel": "Monza",
        "futureField": true
    }"#;
    let record = LapRecord::from_json(json).unwrap();
    assert_eq!(record.schema_version, 2);
    assert_eq!(record.track_label, "Monza");
    assert_eq!(record.lap_time_source, LapTimeSource::Reported);
}

#[test]
fn telemetry_round_trips_version_two() {
    let mut first = Sample::test_sample(1_000_000_000, 2, 7);
    first.speed_mps = 42.5;
    first.throttle = 200;
    first.brake = 10;
    first.gear = 4;
    first.rpm = 7000.0;
    first.position_x = 1.5;
    first.position_y = -2.25;
    first.position_z = 3.75;
    first.last_lap_time_ms = 90_000;
    first.best_lap_time_ms = 88_000;
    first.flags = 0x8001;
    first.car_code = 3474;
    first.fuel = 45.5;
    first.tyre_temp_fl = 80.0;
    first.tyre_temp_fr = 81.0;
    first.tyre_temp_rl = 82.0;
    first.tyre_temp_rr = 83.0;
    first.steering = Some(0.25);
    first.current_lap_time_ms = 1234;
    let mut second = first.clone();
    second.time_nanos = 2_000_000_000;
    second.steering = None;

    let bytes = encode_telemetry(&[first.clone(), second.clone()]);
    assert_eq!(&bytes[0..4], b"G7LP");
    assert_eq!(bytes.len(), 32 + 2 * 76);
    assert_eq!(validate_telemetry_header(&bytes), Ok((2, 2)));
    let decoded = decode_telemetry(&bytes).unwrap();
    assert_eq!(decoded.len(), 2);
    assert_eq!(
        decoded[0],
        Sample {
            packet_id: 0,
            ..first.clone()
        }
    );
    assert_eq!(decoded[1].steering, None);
    assert_eq!(decoded[1].packet_id, 0);
    assert_eq!(decoded[1].time_nanos, 2_000_000_000);
}

#[test]
fn telemetry_reads_version_one_and_drops_empty_steering() {
    let mut bytes = vec![0u8; 32 + 79];
    bytes[0..4].copy_from_slice(b"G7LP");
    bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&32u16.to_le_bytes());
    bytes[8..12].copy_from_slice(&1i32.to_le_bytes());
    let mut offset = 32;
    bytes[offset..offset + 8].copy_from_slice(&5_000_000i64.to_le_bytes());
    offset += 8;
    bytes[offset..offset + 4].copy_from_slice(&12.5f32.to_le_bytes());
    offset += 4;
    bytes[offset] = 50;
    bytes[offset + 1] = 0;
    bytes[offset + 2] = 3;
    offset += 3;
    bytes[offset..offset + 4].copy_from_slice(&6000f32.to_le_bytes());
    offset += 4;
    offset += 12;
    bytes[offset..offset + 2].copy_from_slice(&2i16.to_le_bytes());
    offset += 2;
    bytes[offset..offset + 4].copy_from_slice(&90_000i32.to_le_bytes());
    offset += 4;
    bytes[offset..offset + 4].copy_from_slice(&88_000i32.to_le_bytes());
    offset += 4;
    bytes[offset..offset + 2].copy_from_slice(&1i16.to_le_bytes());
    offset += 2;
    bytes[offset..offset + 4].copy_from_slice(&3474i32.to_le_bytes());
    offset += 4;
    bytes[offset..offset + 4].copy_from_slice(&45.5f32.to_le_bytes());
    offset += 4;
    offset += 16;
    bytes[offset..offset + 4].copy_from_slice(&42i32.to_le_bytes());
    offset += 4;
    offset += 4;
    bytes[offset..offset + 4].copy_from_slice(&777i32.to_le_bytes());

    let decoded = decode_telemetry(&bytes).unwrap();
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].packet_id, 42);
    assert_eq!(decoded[0].current_lap_time_ms, 777);
    assert_eq!(decoded[0].steering, None);
    assert_eq!(decoded[0].speed_mps, 12.5);
}

#[test]
fn telemetry_rejects_malformed_headers() {
    assert!(validate_telemetry_header(&[0u8; 10]).is_err());
    let mut bytes = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    bytes[0] = b'X';
    assert!(decode_telemetry(&bytes).is_err());
    let mut bytes = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    bytes[4..6].copy_from_slice(&9u16.to_le_bytes());
    assert!(decode_telemetry(&bytes).is_err());
    let mut bytes = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    bytes.pop();
    assert!(decode_telemetry(&bytes).is_err());
}

#[test]
fn setup_labels_and_csv_match_android_copy() {
    assert_eq!(setup_label(None, None), None);
    assert_eq!(
        setup_label(Some(0), Some(-1)),
        Some("TCS off · BB -1".to_owned())
    );
    assert_eq!(
        setup_label(Some(3), Some(2)),
        Some("TCS 3 · BB +2".to_owned())
    );

    let mut sample = Sample::test_sample(1_000_000_000, 2, 0);
    sample.speed_mps = 10.0;
    sample.throttle = 100;
    sample.brake = 25;
    sample.gear = 3;
    sample.rpm = 5000.0;
    sample.steering = Some(0.5);
    sample.current_lap_time_ms = 1000;
    let mut later = sample.clone();
    later.time_nanos += 500_000_000;
    let csv = export_csv(&[sample, later]);
    let mut lines = csv.lines();
    assert_eq!(
        lines.next().unwrap(),
        "timeMs,speedMps,speedKph,throttle,brake,gear,rpm,positionX,positionY,positionZ,lapCount,lastLapTimeMs,bestLapTimeMs,flags,carCode,fuel,tyreTempFL,tyreTempFR,tyreTempRL,tyreTempRR,steering,currentLapTimeMs"
    );
    assert!(lines.next().unwrap().starts_with("0,10.00,36.00,100,25,3,5000.00,0.00,0.00,0.00,2,0,0,1,3474,0.00,0.00,0.00,0.00,0.00,0.50,1000"));
    assert!(lines.next().unwrap().starts_with("500,10.00,36.00"));
}

#[test]
fn lap_record_v4_round_trips_account_id_and_reads_v3() {
    let mut record = LapRecord::new("2026-11-22T10:00:00Z", 90_000);
    record.published = Some(lapcraft_formats::PublishedRef {
        id: "lap-server-1".to_owned(),
        published_at: Some("2026-11-22T11:00:00Z".to_owned()),
        account_id: Some("account-1".to_owned()),
    });
    let json = record.to_json_pretty().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["schemaVersion"], 4);
    assert_eq!(value["published"]["accountId"], "account-1");
    let parsed = LapRecord::from_json(&json).unwrap();
    assert_eq!(
        parsed.published.as_ref().unwrap().account_id.as_deref(),
        Some("account-1")
    );
    assert!(lapcraft_formats::validate_record(&parsed).is_ok());

    let legacy = r#"{
        "schemaVersion": 3,
        "capturedAt": "2026-11-22T10:00:00Z",
        "lapTimeMs": 90000,
        "published": {
            "id": "lap-server-1",
            "publishedAt": "2026-11-22T11:00:00Z"
        }
    }"#;
    let parsed = LapRecord::from_json(legacy).unwrap();
    assert_eq!(parsed.schema_version, 3);
    assert_eq!(parsed.published.as_ref().unwrap().account_id, None);
    assert!(
        !parsed
            .published
            .as_ref()
            .unwrap()
            .is_active_for(Some("account-1"))
    );

    let mut future = record.clone();
    future.schema_version = 5;
    assert!(lapcraft_formats::validate_record(&future).is_err());
}
