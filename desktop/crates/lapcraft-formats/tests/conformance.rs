use lapcraft_formats::{
    EventKind, LapOrigin, LapRecord, LapTimeSource, TyreCompound, decode_telemetry,
};

fn fixture(id: &str) -> serde_json::Value {
    serde_json::from_slice(&lapcraft_conformance::fixture_bytes(id).expect("fixture"))
        .expect("json")
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
        .collect()
}

fn bits(value: &serde_json::Value, key: &str) -> u32 {
    u32::from_str_radix(value[key].as_str().expect("bits string"), 16).expect("hex bits")
}

#[test]
fn android_lap_record_fixture_matches_rust_fields() {
    let value = fixture("records/lap-record-v3");
    let record = LapRecord::from_json(&value.to_string()).expect("record");
    assert_eq!(record.schema_version, 3);
    assert_eq!(record.captured_at, "2026-11-22T10:00:00Z");
    assert_eq!(record.lap_time_ms, 90_000);
    assert_eq!(record.lap_time_source, LapTimeSource::Reported);
    assert_eq!(record.track_id, "suzuka");
    assert_eq!(record.track_label, "Suzuka Circuit");
    assert_eq!(record.car_code, 3474);
    assert_eq!(record.car_name, "Honda NSX");
    assert_eq!(record.start_tick_nanos, 1_000_000_000);
    assert_eq!(record.end_tick_nanos, 91_000_000_000);
    assert_eq!(record.sample_rate_hz, 60);
    assert_eq!(record.lead_in_ms, 120);
    assert_eq!(record.driver_psn_id.as_deref(), Some("driver_1"));
    assert_eq!(record.driver_country.as_deref(), Some("JP"));
    let event = record.event.as_ref().expect("event");
    assert_eq!(event.id, "daily-1");
    assert_eq!(event.kind, EventKind::Daily);
    assert_eq!(event.label, "Daily Race A");
    assert_eq!(event.series.as_deref(), Some("Daily"));
    assert_eq!(event.round, Some(2));
    assert_eq!(event.car_class.as_deref(), Some("Gr.3"));
    assert!(event.auto);
    assert_eq!(event.start_ms, Some(1_700_000_000_000));
    assert_eq!(event.end_ms, Some(1_700_003_600_000));
    assert_eq!(record.tyre, Some(TyreCompound::RacingSoft));
    assert_eq!(record.tcs, Some(2));
    assert_eq!(record.brake_balance, Some(-1));
    assert_eq!(record.lap_count, 3);
    assert_eq!(record.origin, LapOrigin::Captured);
    let published = record.published.as_ref().expect("published");
    assert_eq!(published.id, "lap-public-1");
    assert_eq!(
        published.published_at.as_deref(),
        Some("2026-11-22T11:00:00Z")
    );
}

#[test]
fn android_telemetry_fixture_decodes_to_recorded_samples() {
    let value = fixture("telemetry/lap-telemetry-v2");
    let bytes = hex_to_bytes(value["telemetry_hex"].as_str().expect("hex"));
    let decoded = decode_telemetry(&bytes).expect("telemetry");
    let expected = value["expected_samples"].as_array().expect("samples");
    assert_eq!(decoded.len(), expected.len());
    for (sample, want) in decoded.iter().zip(expected) {
        assert_eq!(
            sample.time_nanos.to_string(),
            want["time_nanos"].as_str().expect("time")
        );
        assert_eq!(sample.speed_mps.to_bits(), bits(want, "speed_mps_bits"));
        assert_eq!(sample.throttle, want["throttle"].as_i64().unwrap() as i32);
        assert_eq!(sample.brake, want["brake"].as_i64().unwrap() as i32);
        assert_eq!(sample.gear, want["gear"].as_i64().unwrap() as i32);
        assert_eq!(sample.rpm.to_bits(), bits(want, "rpm_bits"));
        assert_eq!(sample.position_x.to_bits(), bits(want, "position_x_bits"));
        assert_eq!(sample.position_y.to_bits(), bits(want, "position_y_bits"));
        assert_eq!(sample.position_z.to_bits(), bits(want, "position_z_bits"));
        assert_eq!(sample.lap_count, want["lap_count"].as_i64().unwrap() as i32);
        assert_eq!(
            sample.best_lap_time_ms,
            want["best_lap_time_ms"].as_i64().unwrap() as i32
        );
        assert_eq!(
            sample.last_lap_time_ms,
            want["last_lap_time_ms"].as_i64().unwrap() as i32
        );
        assert_eq!(sample.flags, want["flags"].as_i64().unwrap() as i32);
        assert_eq!(sample.car_code, want["car_code"].as_i64().unwrap() as i32);
        assert_eq!(sample.fuel.to_bits(), bits(want, "fuel_bits"));
        assert_eq!(
            sample.tyre_temp_fl.to_bits(),
            bits(want, "tyre_temp_fl_bits")
        );
        assert_eq!(
            sample.tyre_temp_fr.to_bits(),
            bits(want, "tyre_temp_fr_bits")
        );
        assert_eq!(
            sample.tyre_temp_rl.to_bits(),
            bits(want, "tyre_temp_rl_bits")
        );
        assert_eq!(
            sample.tyre_temp_rr.to_bits(),
            bits(want, "tyre_temp_rr_bits")
        );
        assert_eq!(sample.packet_id, want["packet_id"].as_i64().unwrap() as i32);
        let steering_present = want["steering_present"].as_bool().unwrap();
        if steering_present {
            assert_eq!(
                sample.steering.expect("steering").to_bits(),
                bits(want, "steering_bits")
            );
        } else {
            assert_eq!(sample.steering, None);
        }
        assert_eq!(
            sample.current_lap_time_ms,
            want["current_lap_time_ms"].as_i64().unwrap() as i32
        );
    }
}

#[test]
fn android_lap_record_v4_fixture_matches_account_scoped_fields() {
    let value = fixture("records/lap-record-v4");
    let record = LapRecord::from_json(&value.to_string()).expect("record");
    assert_eq!(record.schema_version, 4);
    let published = record.published.as_ref().expect("published");
    assert_eq!(published.id, "lap-public-1");
    assert_eq!(published.account_id.as_deref(), Some("account-1"));
    assert!(published.is_active_for(Some("account-1")));
    assert!(!published.is_active_for(Some("account-2")));
}

#[test]
fn android_lap_record_v3_fixture_stays_readable_without_account_id() {
    let value = fixture("records/lap-record-v3");
    let record = LapRecord::from_json(&value.to_string()).expect("record");
    assert_eq!(record.schema_version, 3);
    let published = record.published.as_ref().expect("published");
    assert_eq!(published.account_id, None);
    assert!(!published.is_active_for(Some("account-1")));
}
