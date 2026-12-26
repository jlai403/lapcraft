use std::fs;
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_domain::Sample;
use lapcraft_formats::{LapRecord, TyreCompound, encode_telemetry};
use lapcraft_storage::{LapError, LapStore, Settings, export_archive, import_archive};
use zip::write::SimpleFileOptions;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> std::path::PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-storage-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn save_empty(store: &LapStore, id: &str) {
    store
        .save(id, &LapRecord::new("2026-11-22T10:00:00Z", 90_000))
        .unwrap();
}

#[test]
fn setup_metadata_round_trips_through_lap_json() {
    let root = temp_root("roundtrip");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    store
        .set_tyre("lap-1", Some(TyreCompound::RacingSoft))
        .unwrap()
        .unwrap();
    store.set_tcs("lap-1", Some(2)).unwrap();
    store.set_brake_balance("lap-1", Some(-1)).unwrap();

    let loaded = LapStore::new(&root).load("lap-1").unwrap();
    assert_eq!(loaded.tyre, Some(TyreCompound::RacingSoft));
    assert_eq!(loaded.tcs, Some(2));
    assert_eq!(loaded.brake_balance, Some(-1));
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("laps/lap-1/lap.json")).unwrap())
            .unwrap();
    assert_eq!(raw["schemaVersion"], 4);
    assert_eq!(raw["tyre"], "RS");
    assert!(!root.join("laps/lap-1/lap.json.tmp").exists());
}

#[test]
fn setup_values_clamp_and_clear_to_nulls() {
    let root = temp_root("clamp");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    store.set_tcs("lap-1", Some(9)).unwrap();
    store.set_brake_balance("lap-1", Some(-9)).unwrap();
    let loaded = store.load("lap-1").unwrap();
    assert_eq!(loaded.tcs, Some(5));
    assert_eq!(loaded.brake_balance, Some(-5));

    store.set_tcs("lap-1", None).unwrap();
    store.set_brake_balance("lap-1", None).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("laps/lap-1/lap.json")).unwrap())
            .unwrap();
    assert!(raw["tcs"].is_null());
    assert!(raw["brakeBalance"].is_null());
}

#[test]
fn remove_replay_deletes_clip_but_keeps_telemetry_and_metadata() {
    let root = temp_root("replay");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    store.set_tcs("lap-1", Some(2)).unwrap();
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"clip").unwrap();
    fs::write(dir.join("source.mp4"), b"source").unwrap();
    fs::write(dir.join("replay.mp4.tmp"), b"tmp").unwrap();
    fs::write(
        dir.join("lap.gt7lap"),
        encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    )
    .unwrap();
    let record = store.load("lap-1").unwrap();
    store
        .save(
            "lap-1",
            &LapRecord {
                lead_in_ms: 120,
                ..record
            },
        )
        .unwrap();

    assert!(store.summaries(None).single_one().has_replay);
    assert!(store.remove_replay("lap-1").unwrap());
    let after = store.load("lap-1").unwrap();
    assert_eq!(after.lead_in_ms, 0);
    assert_eq!(after.tcs, Some(2));
    assert!(!dir.join("replay.mp4").exists());
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("replay.mp4.tmp").exists());
    assert!(dir.join("lap.gt7lap").exists());
    assert!(dir.join("lap.json").exists());
    assert!(!store.summaries(None).single_one().has_replay);
    assert!(!store.remove_replay("lap-1").unwrap());
}

#[test]
fn summaries_carry_sizes_metadata_and_order() {
    let root = temp_root("summaries");
    let store = LapStore::new(&root);
    store
        .save(
            "older",
            &LapRecord {
                captured_at: "2026-11-21T10:00:00Z".to_owned(),
                ..LapRecord::new("2026-11-21T10:00:00Z", 91_000)
            },
        )
        .unwrap();
    store
        .save(
            "newer",
            &LapRecord {
                captured_at: "2026-11-22T10:00:00Z".to_owned(),
                ..LapRecord::new("2026-11-22T10:00:00Z", 90_000)
            },
        )
        .unwrap();
    store
        .set_tyre("newer", Some(TyreCompound::RacingMedium))
        .unwrap();
    store.set_tcs("newer", Some(4)).unwrap();
    let dir = root.join("laps/newer");
    fs::write(dir.join("replay.mp4"), b"12345").unwrap();
    fs::write(dir.join("lap.gt7lap"), [0u8; 7]).unwrap();
    fs::write(dir.join("source.mp4"), b"12").unwrap();

    let summaries = store.summaries(None);
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].lap_id, "newer");
    assert_eq!(summaries[0].tyre, Some(TyreCompound::RacingMedium));
    assert_eq!(summaries[0].tcs, Some(4));
    assert_eq!(summaries[0].video_bytes, 5);
    assert_eq!(summaries[0].telemetry_bytes, 7);
    assert_eq!(summaries[0].pending_bytes, 2);
    assert!(summaries[0].replay_pending);
}

trait SingleOne<T> {
    fn single_one(self) -> T;
}

impl<T> SingleOne<T> for Vec<T> {
    fn single_one(mut self) -> T {
        assert_eq!(self.len(), 1);
        self.remove(0)
    }
}

#[test]
fn invalid_and_corrupt_laps_are_skipped_and_ids_are_checked() {
    let root = temp_root("corrupt");
    let store = LapStore::new(&root);
    save_empty(&store, "good");
    let dir = root.join("laps/bad");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("lap.json"), b"{nope").unwrap();
    fs::create_dir_all(root.join("laps/.hidden")).unwrap();
    assert!(store.list_ids().contains(&"good".to_owned()));
    assert!(!store.list_ids().contains(&".hidden".to_owned()));
    assert_eq!(store.summaries(None).len(), 1);
    assert!(!store.delete("../good"));
    assert!(store.has_lap("good"));
    assert_eq!(store.summaries(None).len(), 1);
}

fn archive_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn valid_lap_entries(prefix: &str) -> Vec<(String, Vec<u8>)> {
    let record = LapRecord::new("2026-11-22T10:00:00Z", 90_000);
    vec![
        (
            format!("{prefix}/lap.json"),
            record.to_json_pretty().unwrap().into_bytes(),
        ),
        (
            format!("{prefix}/lap.gt7lap"),
            encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        ),
    ]
}

#[test]
fn archive_import_merges_skips_existing_and_counts_corrupt() {
    let root = temp_root("archive");
    let store = LapStore::new(&root);
    save_empty(&store, "existing");
    let manifest = r#"{"format":2,"exportedAt":"2026-11-22T10:00:00Z","laps":2,"bytes":0}"#;
    let good = valid_lap_entries("library/fresh");
    let existing = valid_lap_entries("library/existing");
    let mut entries: Vec<(&str, &[u8])> = vec![("library.json", manifest.as_bytes())];
    for (name, data) in good.iter().chain(existing.iter()) {
        entries.push((name.as_str(), data.as_slice()));
    }
    let bad_json = b"{broken";
    let bad_telemetry = b"broken";
    entries.push(("library/bad-json/lap.json", bad_json.as_slice()));
    entries.push(("library/bad-json/lap.gt7lap", bad_telemetry.as_slice()));
    let bytes = archive_bytes(&entries);
    let report = import_archive(&root, &bytes).unwrap();
    assert_eq!(report.laps, 1);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.failed, 1);
    assert!(store.has_lap("fresh"));
    assert!(!store.has_lap("bad-json"));
    let fresh = store.load("fresh").unwrap();
    assert_eq!(fresh.lap_time_ms, 90_000);
    assert!(store.read_samples("fresh").is_ok());
    let leftovers: Vec<_> = fs::read_dir(root.join("laps"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".import-"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn archive_import_rejects_unsafe_paths_and_bad_manifests() {
    let root = temp_root("unsafe");
    let manifest = r#"{"format":2,"exportedAt":"2026-11-22T10:00:00Z","laps":1,"bytes":0}"#;
    let bytes = archive_bytes(&[
        ("library.json", manifest.as_bytes()),
        ("library/../evil/lap.json", b"{}"),
    ]);
    assert!(import_archive(&root, &bytes).is_err());

    let bytes = archive_bytes(&[("/library/evil/lap.json", b"{}")]);
    assert!(import_archive(&root, &bytes).is_err());

    let bytes = archive_bytes(&[("library/evil/lap.json", b"{}")]);
    assert!(import_archive(&root, &bytes).is_err());

    let wrong_format = r#"{"format":1,"exportedAt":"2026-11-22T10:00:00Z","laps":0,"bytes":0}"#;
    let bytes = archive_bytes(&[("library.json", wrong_format.as_bytes())]);
    assert!(import_archive(&root, &bytes).is_err());
    assert!(
        fs::read_dir(root.join("laps"))
            .unwrap()
            .flatten()
            .all(|entry| !entry.path().is_dir())
    );
}

#[test]
fn settings_round_trip_with_safe_defaults() {
    let root = temp_root("settings");
    let path = root.join("settings.json");
    let defaults = Settings::default();
    assert!(!defaults.analytics_enabled);
    assert_eq!(defaults.ps5_ip, "");
    assert!(!defaults.first_run_complete);

    let mut settings = Settings::default();
    assert!(!settings.set_ps5_ip("not-an-ip"));
    assert!(settings.set_ps5_ip(" 192.168.1.50 "));
    assert_eq!(settings.ps5_ip, "192.168.1.50");
    settings.chart_window_seconds = 50;
    settings.replay_preset = lapcraft_formats::ReplayPreset::Compact;
    settings.replay_keyframes = lapcraft_formats::ReplayKeyframes::Sparse;
    settings.replay_audio = lapcraft_formats::ReplayAudio::Mono;
    settings.replay_resolution = lapcraft_formats::ReplayResolution::Hd;
    settings.replay_codec = lapcraft_formats::ReplayCodec::H264;
    settings.save(&path).unwrap();
    let loaded = Settings::load(&path);
    assert_eq!(loaded.ps5_ip, "192.168.1.50");
    assert_eq!(loaded.chart_window_seconds, 10);
    assert_eq!(
        loaded.replay_preset,
        lapcraft_formats::ReplayPreset::Compact
    );
    assert_eq!(
        loaded.replay_keyframes,
        lapcraft_formats::ReplayKeyframes::Sparse
    );
    assert_eq!(loaded.replay_audio, lapcraft_formats::ReplayAudio::Mono);
    assert_eq!(
        loaded.replay_resolution,
        lapcraft_formats::ReplayResolution::Hd
    );
    assert_eq!(loaded.replay_codec, lapcraft_formats::ReplayCodec::H264);
    fs::write(&path, b"corrupt").unwrap();
    assert_eq!(Settings::load(&path), Settings::default());
}

#[test]
fn settings_load_old_json_with_new_field_defaults() {
    let root = temp_root("settings-legacy");
    let path = root.join("settings.json");
    fs::write(&path, br#"{"ps5_ip":"192.168.1.50"}"#).unwrap();
    let loaded = Settings::load(&path);
    assert_eq!(loaded.ps5_ip, "192.168.1.50");
    assert!(!loaded.event_tags);
    assert!(loaded.open_edit_after_capture);
    assert!(!loaded.first_run_complete);
    assert_eq!(loaded.analytics_internal, None);

    let completed = Settings {
        first_run_complete: true,
        ..Settings::default()
    };
    completed.save(&path).unwrap();
    assert!(Settings::load(&path).first_run_complete);
}

#[test]
fn settings_round_trip_new_fields_and_reset_on_corrupt_json() {
    let root = temp_root("settings-new");
    let path = root.join("settings.json");
    let settings = Settings {
        event_tags: true,
        open_edit_after_capture: false,
        analytics_internal: Some(true),
        ..Settings::default()
    };
    settings.save(&path).unwrap();
    let loaded = Settings::load(&path);
    assert!(loaded.event_tags);
    assert!(!loaded.open_edit_after_capture);
    assert_eq!(loaded.analytics_internal, Some(true));

    fs::write(&path, b"corrupt").unwrap();
    let corrupt = Settings::load(&path);
    assert_eq!(corrupt, Settings::default());
    assert!(!corrupt.event_tags);
    assert!(corrupt.open_edit_after_capture);
    assert_eq!(corrupt.analytics_internal, None);
}

#[test]
fn settings_hide_from_dock_defaults_round_trips_and_sanitizes() {
    let root = temp_root("hide-from-dock");
    let path = root.join("settings.json");
    fs::write(&path, br#"{"ps5_ip":"192.168.1.50"}"#).unwrap();
    assert!(!Settings::load(&path).hide_from_dock);

    let mut settings = Settings::default();
    assert!(!settings.hide_from_dock);
    settings.hide_from_dock = true;
    settings.save(&path).unwrap();
    let loaded = Settings::load(&path);
    assert!(loaded.hide_from_dock);
    assert!(
        Settings {
            hide_from_dock: true,
            ..Settings::default()
        }
        .sanitize()
        .hide_from_dock
    );
}

#[test]
fn android_library_archive_fixture_imports_with_metadata_and_clip() {
    let root = temp_root("android-archive-fixture");
    let bytes =
        lapcraft_conformance::fixture_bytes("archive/library-format2").expect("archive fixture");
    let report = import_archive(&root, &bytes).unwrap();
    assert_eq!(report.laps, 1);
    assert_eq!(report.skipped, 0);
    assert_eq!(report.failed, 0);
    assert!(!root.join("laps/.import").exists());

    let store = LapStore::new(&root);
    let loaded = store.load("lap-archive-1").expect("imported lap");
    assert_eq!(loaded.lap_time_ms, 90_000);
    assert_eq!(loaded.track_label, "Suzuka Circuit");
    assert_eq!(loaded.tyre, Some(TyreCompound::RacingSoft));
    assert_eq!(loaded.tcs, Some(2));
    assert_eq!(loaded.brake_balance, Some(-1));

    let samples = store
        .read_samples("lap-archive-1")
        .expect("imported telemetry");
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].speed_mps, 42.5);
    assert_eq!(samples[0].steering, Some(0.25));

    let summary = store.summaries(None).into_iter().next().unwrap();
    assert!(summary.has_replay);
    assert_eq!(summary.video_bytes, 5);
    assert_eq!(
        fs::read(root.join("laps/lap-archive-1/replay.mp4")).unwrap(),
        vec![1, 2, 3, 4, 5]
    );

    let second = import_archive(&root, &bytes).unwrap();
    assert_eq!(second.laps, 0);
    assert_eq!(second.skipped, 1);
    assert_eq!(second.failed, 0);
}

#[test]
fn copy_source_writes_pending_file_without_touching_replay() {
    let root = temp_root("copy-source");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"old-clip").unwrap();
    let incoming = root.join("incoming.mp4");
    fs::write(&incoming, b"new-source").unwrap();

    let destination = store.copy_source("lap-1", &incoming).unwrap();
    assert_eq!(destination, dir.join("source.mp4"));
    assert_eq!(fs::read(dir.join("source.mp4")).unwrap(), b"new-source");
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"old-clip");
    assert!(!dir.join("source.mp4.tmp").exists());

    let summary = store.summary("lap-1").unwrap();
    assert!(summary.has_replay);
    assert!(summary.replay_pending);
    assert_eq!(summary.video_bytes, 8);
    assert_eq!(summary.pending_bytes, 10);

    fs::write(&incoming, b"replacement").unwrap();
    store.copy_source("lap-1", &incoming).unwrap();
    assert_eq!(fs::read(dir.join("source.mp4")).unwrap(), b"replacement");
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"old-clip");
    assert!(!dir.join("source.mp4.tmp").exists());
}

#[test]
fn copy_source_rejects_missing_empty_and_missing_lap() {
    let root = temp_root("bad-source");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    assert!(matches!(
        store.copy_source("lap-1", &root.join("missing.mp4")),
        Err(lapcraft_storage::LapError::MissingSource)
    ));
    let empty = root.join("empty.mp4");
    fs::write(&empty, b"").unwrap();
    assert!(matches!(
        store.copy_source("lap-1", &empty),
        Err(lapcraft_storage::LapError::EmptyClip)
    ));
    assert!(!dir.join("source.mp4").exists());
    assert!(matches!(
        store.copy_source("missing-lap", &empty),
        Err(lapcraft_storage::LapError::MissingRecord)
    ));
}

#[test]
fn discard_source_deletes_pending_file_and_temporaries() {
    let root = temp_root("discard-source");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"clip").unwrap();
    fs::write(dir.join("source.mp4"), b"pending").unwrap();
    fs::write(dir.join("source.mp4.tmp"), b"temp").unwrap();
    assert!(store.discard_source("lap-1").unwrap());
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("source.mp4.tmp").exists());
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"clip");
    assert!(!store.discard_source("lap-1").unwrap());
}

#[test]
fn attach_trimmed_clip_replaces_replay_and_clears_source() {
    let root = temp_root("attach-trimmed");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"old-clip").unwrap();
    fs::write(dir.join("replay.mp4.bak"), b"stale-backup").unwrap();
    fs::write(dir.join("source.mp4"), b"source").unwrap();
    fs::write(dir.join("source.mp4.tmp"), b"temp").unwrap();
    let trimmed = root.join("trimmed.mp4");
    fs::write(&trimmed, b"new-trimmed-clip").unwrap();

    let updated = store
        .attach_trimmed_clip("lap-1", &trimmed, 250)
        .unwrap()
        .unwrap();
    assert_eq!(updated.lead_in_ms, 250);
    assert_eq!(store.load("lap-1").unwrap().lead_in_ms, 250);
    assert_eq!(
        fs::read(dir.join("replay.mp4")).unwrap(),
        b"new-trimmed-clip"
    );
    assert!(!dir.join("replay.mp4.bak").exists());
    assert!(!dir.join("replay.mp4.tmp").exists());
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("source.mp4.tmp").exists());
    let summary = store.summary("lap-1").unwrap();
    assert!(summary.has_replay);
    assert!(!summary.replay_pending);
    assert_eq!(summary.video_bytes, 16);
}

#[test]
fn attach_trimmed_clip_keeps_old_replay_when_input_is_missing() {
    let root = temp_root("attach-bad");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"old-clip").unwrap();
    let error = store
        .attach_trimmed_clip("lap-1", &root.join("missing.mp4"), 100)
        .unwrap_err();
    assert!(matches!(error, lapcraft_storage::LapError::MissingSource));
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"old-clip");
    assert_eq!(store.load("lap-1").unwrap().lead_in_ms, 0);
}

#[test]
fn attach_trimmed_clip_accepts_a_staged_output() {
    let root = temp_root("attach-stage");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    let staged = dir.join("replay.mp4.tmp");
    fs::write(&staged, b"staged-clip").unwrap();
    store.attach_trimmed_clip("lap-1", &staged, 0).unwrap();
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"staged-clip");
    assert!(!staged.exists());
    assert!(matches!(
        store.attach_trimmed_clip("missing-lap", &staged, 0),
        Ok(None)
    ));
}

#[test]
fn recovery_restores_backup_and_cleans_scrub_artifacts() {
    let root = temp_root("recover");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4.bak"), b"previous-clip").unwrap();
    fs::write(dir.join("replay.mp4.tmp"), b"partial").unwrap();
    fs::write(dir.join("replay.mp4.compact.mp4"), b"compact").unwrap();
    fs::create_dir_all(dir.join("replay.preview")).unwrap();
    fs::write(dir.join("replay.preview/frame.bin"), b"x").unwrap();
    store.recover_replay_artifacts("lap-1").unwrap();
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"previous-clip");
    assert!(!dir.join("replay.mp4.bak").exists());
    assert!(!dir.join("replay.mp4.tmp").exists());
    assert!(!dir.join("replay.mp4.compact.mp4").exists());
    assert!(!dir.join("replay.preview").exists());

    fs::write(dir.join("replay.mp4"), b"current-clip").unwrap();
    fs::write(dir.join("replay.mp4.bak"), b"stale").unwrap();
    store.recover_replay_artifacts("lap-1").unwrap();
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"current-clip");
    assert!(!dir.join("replay.mp4.bak").exists());
}

#[test]
fn compare_requires_same_track_and_matching_event_when_tagged() {
    use lapcraft_formats::{EventKind, EventTag};
    let root = temp_root("compare-scope");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-a");
    save_empty(&store, "lap-b");
    let summaries = store.summaries(None);
    let mut primary = summaries[0].clone();
    let mut candidate = summaries[1].clone();
    primary.track_id = "suzuka".to_owned();
    primary.track_label = "Suzuka".to_owned();
    candidate.track_id = "suzuka".to_owned();
    candidate.track_label = "Suzuka".to_owned();
    assert!(candidate.can_compare_with(&primary));
    candidate.track_id = "monza".to_owned();
    assert!(!candidate.can_compare_with(&primary));
    candidate.track_id = "suzuka".to_owned();
    primary.event = Some(EventTag {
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
    assert!(!candidate.can_compare_with(&primary));
    candidate.event = Some(EventTag {
        id: "manual-Daily  Race A".to_owned(),
        kind: EventKind::Daily,
        label: "Daily Race A".to_owned(),
        series: None,
        round: None,
        car_class: None,
        auto: false,
        start_ms: None,
        end_ms: None,
    });
    assert_ne!(
        candidate.event.as_ref().unwrap().match_key(),
        primary.event.as_ref().unwrap().match_key()
    );
    candidate.event = primary.event.clone();
    assert!(candidate.can_compare_with(&primary));
}

#[test]
fn export_archive_round_trips_selected_local_laps_and_skips_fetched() {
    let source = temp_root("export-source");
    let store = LapStore::new(&source);
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    for id in ["lap-a", "lap-b"] {
        save_empty(&store, id);
        let dir = source.join("laps").join(id);
        fs::write(dir.join("lap.gt7lap"), &telemetry).unwrap();
        fs::write(dir.join("replay.mp4"), b"video").unwrap();
    }
    save_empty(&store, "fetched");
    let dir = source.join("laps/fetched");
    let mut record = store.load("fetched").unwrap();
    record.origin = lapcraft_formats::LapOrigin::Fetched;
    store.save("fetched", &record).unwrap();
    fs::write(dir.join("lap.gt7lap"), &telemetry).unwrap();

    let (bytes, report) = export_archive(
        &source,
        &[
            "lap-a".to_owned(),
            "fetched".to_owned(),
            "missing".to_owned(),
        ],
        "2026-11-22T10:00:00Z",
        None,
    )
    .unwrap();
    assert_eq!(report.laps, 1);
    assert!(report.bytes > 0);
    let target = temp_root("export-target");
    let report = import_archive(&target, &bytes).unwrap();
    assert_eq!(report.laps, 1);
    assert_eq!(report.failed, 0);
    assert!(!target.join("laps/fetched").exists());
    assert_eq!(
        fs::read(target.join("laps/lap-a/replay.mp4")).unwrap(),
        b"video"
    );
    assert_eq!(
        fs::read(target.join("laps/lap-a/lap.gt7lap")).unwrap(),
        telemetry
    );

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let manifest: serde_json::Value = {
        use std::io::Read;
        let mut text = String::new();
        archive
            .by_name("library.json")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(manifest["format"], 2);
    assert_eq!(manifest["laps"], 1);
    assert_eq!(manifest["exportedAt"], "2026-11-22T10:00:00Z");
}

#[test]
fn update_metadata_rejects_fetched_laps_and_saves_edits() {
    let root = temp_root("metadata-edit");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    let updated = store
        .update_metadata("lap-1", |record| {
            record.track_label = "Suzuka Circuit".to_owned();
            record.driver_psn_id = Some("driver".to_owned());
            record.tyre = Some(lapcraft_formats::TyreCompound::RacingSoft);
            record.tcs = Some(2);
            record.brake_balance = Some(-1);
        })
        .unwrap()
        .unwrap();
    assert_eq!(updated.track_label, "Suzuka Circuit");
    assert_eq!(updated.driver_psn_id.as_deref(), Some("driver"));
    assert_eq!(
        updated.tyre,
        Some(lapcraft_formats::TyreCompound::RacingSoft)
    );
    assert_eq!(updated.tcs, Some(2));
    assert_eq!(updated.brake_balance, Some(-1));
    assert_eq!(store.load("lap-1").unwrap().track_label, "Suzuka Circuit");

    let event = store
        .set_event(
            "lap-1",
            Some(lapcraft_formats::EventTag {
                id: "manual-1".to_owned(),
                kind: lapcraft_formats::EventKind::TimeTrial,
                label: "Daily B".to_owned(),
                series: None,
                round: None,
                car_class: None,
                auto: false,
                start_ms: None,
                end_ms: None,
            }),
        )
        .unwrap()
        .unwrap();
    assert_eq!(event.event.unwrap().label, "Daily B");

    let mut record = store.load("lap-1").unwrap();
    record.origin = lapcraft_formats::LapOrigin::Fetched;
    store.save("lap-1", &record).unwrap();
    assert!(matches!(
        store.update_metadata("lap-1", |record| record.track_label = "Changed".to_owned()),
        Err(LapError::ReadOnly)
    ));
    assert_eq!(store.load("lap-1").unwrap().track_label, "Suzuka Circuit");
}

#[test]
fn fetched_laps_reject_replay_and_metadata_mutations() {
    let root = temp_root("fetched-readonly");
    let store = LapStore::new(&root);
    let id = "lap-fetched-1";
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    store
        .write_fetched(id, &fetched_record(id), &telemetry)
        .unwrap();
    let dir = root.join("laps").join(id);
    fs::write(dir.join("replay.mp4"), b"downloaded-clip").unwrap();
    fs::write(dir.join("source.mp4"), b"pending-source").unwrap();
    let trimmed = root.join("trimmed.mp4");
    fs::write(&trimmed, b"new-trimmed-clip").unwrap();
    let external = root.join("external.mp4");
    fs::write(&external, b"external").unwrap();

    assert!(matches!(
        store.set_tyre(id, Some(TyreCompound::RacingSoft)),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.set_tcs(id, Some(2)),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.set_brake_balance(id, Some(-1)),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.set_driver(id, Some("driver".to_owned())),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(store.set_event(id, None), Err(LapError::ReadOnly)));
    assert!(matches!(
        store.rename_track(id, "Changed".to_owned()),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.attach_clip(id, 100),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.attach_trimmed_clip(id, &trimmed, 100),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(store.remove_replay(id), Err(LapError::ReadOnly)));
    assert!(matches!(
        store.copy_source(id, &external),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(store.discard_source(id), Err(LapError::ReadOnly)));
    assert!(matches!(
        store.write_samples(id, &[Sample::test_sample(0, 1, 0)]),
        Err(LapError::ReadOnly)
    ));

    let loaded = store.load(id).unwrap();
    assert_eq!(loaded.track_label, "Suzuka Circuit");
    assert_eq!(loaded.lead_in_ms, 0);
    assert_eq!(
        fs::read(dir.join("replay.mp4")).unwrap(),
        b"downloaded-clip"
    );
    assert_eq!(fs::read(dir.join("source.mp4")).unwrap(), b"pending-source");
}

#[test]
fn archive_export_includes_profiles_and_import_reports_valid_entries() {
    let source = temp_root("profiles-export");
    let store = LapStore::new(&source);
    save_empty(&store, "lap-a");
    let dir = source.join("laps/lap-a");
    fs::write(
        dir.join("lap.gt7lap"),
        encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
    )
    .unwrap();
    let profiles_json = r#"[{"psnId":"driver_test","nickname":"Driver One","countryCode":"JP","dr":"B","sr":"S","fetchedAtMs":1798113600000,"notFound":false}]"#;
    let (bytes, report) = export_archive(
        &source,
        &["lap-a".to_owned()],
        "2026-11-22T10:00:00Z",
        Some(profiles_json),
    )
    .unwrap();
    assert_eq!(report.laps, 1);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    assert!(archive.by_name("profiles.json").is_ok());

    let target = temp_root("profiles-import");
    let report = import_archive(&target, &bytes).unwrap();
    assert_eq!(report.laps, 1);
    assert_eq!(report.profiles.len(), 1);
    assert_eq!(report.profiles[0].psn_id, "driver_test");
    assert_eq!(report.profiles[0].dr.as_deref(), Some("B"));
    assert_eq!(report.profiles[0].fetched_at_ms, Some(1798113600000));
}

#[test]
fn archive_import_skips_invalid_profiles_and_still_imports_laps() {
    let root = temp_root("profiles-invalid");
    let manifest = r#"{"format":2,"exportedAt":"2026-11-22T10:00:00Z","laps":1,"bytes":0}"#;
    let good_lap = valid_lap_entries("library/fresh");
    let profiles = r#"[
        {"psnId":"driver_test","nickname":"Driver One","countryCode":null,"dr":null,"sr":null,"fetchedAtMs":null,"notFound":false},
        {"psnId":"   ","nickname":"Blank","countryCode":null,"dr":null,"sr":null,"fetchedAtMs":null,"notFound":false},
        {"psnId":"lower_country","nickname":"Lower","countryCode":"jp","dr":null,"sr":null,"fetchedAtMs":null,"notFound":false},
        {"psnId":"long_rating","nickname":"Long","countryCode":null,"dr":"ABCD","sr":null,"fetchedAtMs":null,"notFound":false}
    ]"#;
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("library.json", manifest.as_bytes()),
        ("profiles.json", profiles.as_bytes()),
    ];
    for (name, data) in &good_lap {
        entries.push((name.as_str(), data.as_slice()));
    }
    let report = import_archive(&root, &archive_bytes(&entries)).unwrap();
    assert_eq!(report.laps, 1);
    assert_eq!(report.failed, 0);
    assert_eq!(report.profiles.len(), 1);
    assert_eq!(report.profiles[0].psn_id, "driver_test");
    assert!(LapStore::new(&root).has_lap("fresh"));
}

#[test]
fn archive_import_rejects_profiles_over_one_megabyte() {
    let root = temp_root("profiles-too-big");
    let manifest = r#"{"format":2,"exportedAt":"2026-11-22T10:00:00Z","laps":0,"bytes":0}"#;
    let mut profiles = String::with_capacity(1024 * 1024 + 16);
    profiles.push('[');
    while profiles.len() < 1024 * 1024 {
        profiles.push(' ');
    }
    profiles.push(']');
    let bytes = archive_bytes(&[
        ("library.json", manifest.as_bytes()),
        ("profiles.json", profiles.as_bytes()),
    ]);
    assert!(import_archive(&root, &bytes).is_err());
}

#[test]
fn archive_import_ignores_malformed_profiles_json() {
    let root = temp_root("profiles-malformed");
    let manifest = r#"{"format":2,"exportedAt":"2026-11-22T10:00:00Z","laps":1,"bytes":0}"#;
    let good_lap = valid_lap_entries("library/fresh");
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("library.json", manifest.as_bytes()),
        ("profiles.json", b"{broken"),
    ];
    for (name, data) in &good_lap {
        entries.push((name.as_str(), data.as_slice()));
    }
    let report = import_archive(&root, &archive_bytes(&entries)).unwrap();
    assert_eq!(report.laps, 1);
    assert!(report.profiles.is_empty());
}

fn fetched_record(server_id: &str) -> LapRecord {
    LapRecord {
        captured_at: "2026-12-11T20:00:00Z".to_owned(),
        lap_time_ms: 95_842,
        track_id: "suzuka".to_owned(),
        track_label: "Suzuka Circuit".to_owned(),
        car_code: 3529,
        car_name: "Dallara SF23".to_owned(),
        start_tick_nanos: 0,
        end_tick_nanos: 95_842_000_000,
        driver_psn_id: Some("other_driver".to_owned()),
        origin: lapcraft_formats::LapOrigin::Captured,
        published: Some(lapcraft_formats::PublishedRef {
            id: server_id.to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: None,
        }),
        ..LapRecord::new("2026-12-11T20:00:00Z", 95_842)
    }
}

#[test]
fn settings_account_sync_and_analytics_fields_round_trip_with_defaults() {
    let root = temp_root("settings-community");
    let path = root.join("settings.json");
    let defaults = Settings::default();
    assert_eq!(defaults.account_email, "");
    assert!(defaults.sync_settings);
    assert!(!defaults.analytics_enabled);
    assert!(!defaults.analytics_prompt_shown);
    assert_eq!(defaults.analytics_internal, None);

    let settings = Settings {
        account_email: "driver@example.com".to_owned(),
        sync_settings: false,
        analytics_enabled: true,
        analytics_prompt_shown: true,
        analytics_internal: Some(true),
        ..Settings::default()
    };
    settings.save(&path).unwrap();
    let loaded = Settings::load(&path);
    assert_eq!(loaded.account_email, "driver@example.com");
    assert!(!loaded.sync_settings);
    assert!(loaded.analytics_enabled);
    assert!(loaded.analytics_prompt_shown);
    assert_eq!(loaded.analytics_internal, Some(true));

    fs::write(&path, br#"{"ps5_ip":"192.168.1.50"}"#).unwrap();
    let legacy = Settings::load(&path);
    assert_eq!(legacy.account_email, "");
    assert!(legacy.sync_settings);
    assert!(!legacy.analytics_prompt_shown);
}

#[test]
fn fetched_helpers_store_read_only_laps_and_never_replace_captured() {
    let root = temp_root("fetched-helper");
    let store = LapStore::new(&root);
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    let record = fetched_record("lap-fetched-1");

    assert!(
        store
            .write_fetched("lap-fetched-1", &record, &telemetry)
            .unwrap()
    );
    let loaded = store.load("lap-fetched-1").unwrap();
    assert_eq!(loaded.origin, lapcraft_formats::LapOrigin::Fetched);
    assert_eq!(
        loaded
            .published
            .as_ref()
            .map(|reference| reference.id.as_str()),
        Some("lap-fetched-1")
    );
    assert!(store.read_samples("lap-fetched-1").is_ok());
    assert!(matches!(
        store.update_metadata("lap-fetched-1", |lap| lap.track_label =
            "Changed".to_owned()),
        Err(LapError::ReadOnly)
    ));
    assert!(
        !store
            .write_fetched("lap-fetched-1", &record, &telemetry)
            .unwrap()
    );

    let mut updated = loaded.clone();
    updated.track_label = "Suzuka East".to_owned();
    let updated = store
        .update_fetched("lap-fetched-1", &updated)
        .unwrap()
        .unwrap();
    assert_eq!(updated.origin, lapcraft_formats::LapOrigin::Fetched);
    assert_eq!(
        store.load("lap-fetched-1").unwrap().track_label,
        "Suzuka East"
    );

    save_empty(&store, "lap-captured");
    assert!(matches!(
        store.write_fetched("lap-captured", &record, &telemetry),
        Ok(false)
    ));
    let captured = store.load("lap-captured").unwrap();
    assert_eq!(captured.origin, lapcraft_formats::LapOrigin::Captured);
    assert!(matches!(
        store.update_fetched("lap-captured", &record),
        Err(LapError::ReadOnly)
    ));
    assert_eq!(
        store.load("lap-captured").unwrap().origin,
        lapcraft_formats::LapOrigin::Captured
    );
    assert!(
        store
            .update_fetched("lap-missing", &record)
            .unwrap()
            .is_none()
    );

    let bad_telemetry = store
        .write_fetched("lap-bad", &record, b"not telemetry")
        .unwrap_err();
    assert!(matches!(bad_telemetry, LapError::InvalidTelemetry(_)));
    assert!(!store.has_lap("lap-bad"));

    let (bytes, report) = export_archive(
        &root,
        &["lap-fetched-1".to_owned(), "lap-captured".to_owned()],
        "2026-12-11T20:00:00Z",
        None,
    )
    .unwrap();
    assert_eq!(report.laps, 1);
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(archive.by_name("library/lap-captured/lap.json").is_ok());
    assert!(archive.by_name("library/lap-fetched-1/lap.json").is_err());
}

#[test]
fn fetched_replay_staging_refuses_captured_and_missing_laps() {
    let root = temp_root("fetched-replay");
    let store = LapStore::new(&root);
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    store
        .write_fetched(
            "lap-fetched-1",
            &fetched_record("lap-fetched-1"),
            &telemetry,
        )
        .unwrap();
    save_empty(&store, "lap-captured");

    let target = store.fetched_replay_target("lap-fetched-1").unwrap();
    assert_eq!(target, root.join("laps/lap-fetched-1/replay.mp4"));
    let staging = store.fetched_replay_staging_path("lap-fetched-1").unwrap();
    assert_eq!(staging, root.join("laps/lap-fetched-1/replay.mp4.tmp"));
    assert!(matches!(
        store.fetched_replay_target("lap-captured"),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.fetched_replay_staging_path("lap-captured"),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        store.fetched_replay_target("missing"),
        Err(LapError::MissingRecord)
    ));
}

#[test]
fn unpublish_retires_the_published_id_and_blocks_reuse() {
    let root = temp_root("retire-published");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-own");
    store
        .mark_published(
            "lap-own",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-one".to_owned(),
                published_at: Some("2026-12-12T00:00:00Z".to_owned()),
                account_id: None,
            }),
        )
        .unwrap()
        .unwrap();
    assert!(!store.is_published_id_retired("lap-server-one"));

    let cleared = store.mark_published("lap-own", None).unwrap().unwrap();
    assert!(cleared.published.is_none());
    assert!(store.is_published_id_retired("lap-server-one"));
    assert_eq!(
        store.retired_published_ids(),
        vec!["lap-server-one".to_owned()]
    );
    assert!(matches!(
        store.mark_published(
            "lap-own",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-one".to_owned(),
                published_at: None,
                account_id: None,
            }),
        ),
        Err(LapError::PublishedIdRetired)
    ));
    let reopened = LapStore::new(&root);
    assert!(reopened.is_published_id_retired("lap-server-one"));

    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    assert!(matches!(
        reopened.write_fetched(
            "lap-fetched-retired",
            &fetched_record("lap-server-one"),
            &telemetry,
        ),
        Err(LapError::PublishedIdRetired)
    ));

    reopened
        .mark_published(
            "lap-own",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-two".to_owned(),
                published_at: None,
                account_id: None,
            }),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        reopened.load("lap-own").unwrap().published.unwrap().id,
        "lap-server-two"
    );
    reopened
        .mark_published(
            "lap-own",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-three".to_owned(),
                published_at: None,
                account_id: None,
            }),
        )
        .unwrap()
        .unwrap();
    assert!(reopened.is_published_id_retired("lap-server-two"));
    assert_eq!(
        reopened.load("lap-own").unwrap().published.unwrap().id,
        "lap-server-three"
    );
    assert!(matches!(
        reopened.mark_published(
            "lap-own",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-two".to_owned(),
                published_at: None,
                account_id: None,
            }),
        ),
        Err(LapError::PublishedIdRetired)
    ));
    let mut fresh_record = fetched_record("lap-server-four");
    fresh_record.published = Some(lapcraft_formats::PublishedRef {
        id: "lap-server-four".to_owned(),
        published_at: None,
        account_id: None,
    });
    assert!(matches!(
        reopened.write_fetched("lap-server-one", &fresh_record, &telemetry),
        Err(LapError::PublishedIdRetired)
    ));

    let mut fetched = fetched_record("lap-fetched-2");
    fetched.origin = lapcraft_formats::LapOrigin::Fetched;
    reopened.save("lap-fetched-2", &fetched).unwrap();
    assert!(matches!(
        reopened.mark_published("lap-fetched-2", None),
        Err(LapError::ReadOnly)
    ));
    assert!(matches!(
        reopened.retire_published_id("../bad"),
        Err(LapError::InvalidId)
    ));
}

#[test]
fn summaries_mark_published_refs_for_the_signed_in_account() {
    let root = temp_root("summaries-account");
    let store = LapStore::new(&root);
    save_empty(&store, "lap-1");
    store
        .mark_published(
            "lap-1",
            Some(lapcraft_formats::PublishedRef {
                id: "lap-server-1".to_owned(),
                published_at: Some("2026-11-22T11:00:00Z".to_owned()),
                account_id: Some("acct-a".to_owned()),
            }),
        )
        .unwrap();

    let own = store.summaries(Some("acct-a")).into_iter().next().unwrap();
    assert!(own.published_here);
    assert!(!own.published_elsewhere);

    let other = store.summaries(Some("acct-b")).into_iter().next().unwrap();
    assert!(!other.published_here);
    assert!(other.published_elsewhere);

    let signed_out = store.summaries(None).into_iter().next().unwrap();
    assert!(!signed_out.published_here);
    assert!(!signed_out.published_elsewhere);
}

#[test]
fn write_restored_writes_a_captured_lap_and_is_idempotent() {
    let root = temp_root("write-restored");
    let store = LapStore::new(&root);
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    let record = fetched_record("server-1");
    let record = LapRecord {
        origin: lapcraft_formats::LapOrigin::Fetched,
        published: Some(lapcraft_formats::PublishedRef {
            id: "server-1".to_owned(),
            published_at: Some("2026-12-12T00:00:00Z".to_owned()),
            account_id: Some("acct-a".to_owned()),
        }),
        ..record
    };

    assert!(
        store
            .write_restored("lap-restored", &record, &telemetry)
            .unwrap()
    );
    let loaded = store.load("lap-restored").unwrap();
    assert_eq!(loaded.origin, lapcraft_formats::LapOrigin::Captured);
    assert_eq!(loaded.schema_version, 4);
    assert_eq!(loaded.published, record.published);
    assert_eq!(store.read_samples("lap-restored").unwrap().len(), 1);
    let summary = store.summaries(Some("acct-a")).into_iter().next().unwrap();
    assert!(summary.published_here);

    let replacement = encode_telemetry(&[
        Sample::test_sample(0, 2, 0),
        Sample::test_sample(1_000_000_000, 3, 0),
    ]);
    assert!(
        !store
            .write_restored("lap-restored", &record, &replacement)
            .unwrap()
    );
    assert_eq!(
        store.load("lap-restored").unwrap().lap_time_ms,
        record.lap_time_ms
    );
    assert_eq!(store.read_samples("lap-restored").unwrap().len(), 1);
}

#[test]
fn v3_record_loads_and_upgrades_to_v4_on_write() {
    let root = temp_root("v3-upgrade");
    let dir = root.join("laps/lap-v3");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("lap.json"),
        r#"{
            "schemaVersion": 3,
            "capturedAt": "2026-11-22T10:00:00Z",
            "lapTimeMs": 90000,
            "published": {
                "id": "server-1",
                "publishedAt": "2026-11-22T11:00:00Z"
            }
        }"#,
    )
    .unwrap();

    let store = LapStore::new(&root);
    let loaded = store.load("lap-v3").unwrap();
    assert_eq!(loaded.schema_version, 3);
    assert_eq!(loaded.published.as_ref().unwrap().account_id, None);

    let updated = store
        .mark_published(
            "lap-v3",
            Some(lapcraft_formats::PublishedRef {
                id: "server-1".to_owned(),
                published_at: Some("2026-11-22T11:00:00Z".to_owned()),
                account_id: Some("acct-a".to_owned()),
            }),
        )
        .unwrap()
        .unwrap();
    assert_eq!(updated.schema_version, 4);
    assert_eq!(store.load("lap-v3").unwrap().schema_version, 4);
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("lap.json")).unwrap()).unwrap();
    assert_eq!(raw["schemaVersion"], 4);
    assert_eq!(raw["published"]["accountId"], "acct-a");
}

#[test]
fn write_restored_rejects_invalid_telemetry_and_retired_published_ids() {
    let root = temp_root("write-restored-validation");
    let store = LapStore::new(&root);
    let telemetry = encode_telemetry(&[Sample::test_sample(0, 1, 0)]);
    let mut record = fetched_record("server-1");
    record.origin = lapcraft_formats::LapOrigin::Fetched;
    record.published = Some(lapcraft_formats::PublishedRef {
        id: "server-1".to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        account_id: Some("acct-a".to_owned()),
    });

    let invalid = store
        .write_restored("lap-bad-telemetry", &record, b"not-telemetry")
        .unwrap_err();
    assert!(matches!(invalid, LapError::InvalidTelemetry(_)));
    assert!(!store.has_lap("lap-bad-telemetry"));

    store.retire_published_id("server-retired").unwrap();
    let mut retired_ref = record.clone();
    retired_ref.published = Some(lapcraft_formats::PublishedRef {
        id: "server-retired".to_owned(),
        published_at: None,
        account_id: Some("acct-a".to_owned()),
    });
    let retired = store
        .write_restored("lap-retired-ref", &retired_ref, &telemetry)
        .unwrap_err();
    assert!(matches!(retired, LapError::PublishedIdRetired));
    assert!(!store.has_lap("lap-retired-ref"));

    store.retire_published_id("lap-retired-id").unwrap();
    let retired = store
        .write_restored("lap-retired-id", &record, &telemetry)
        .unwrap_err();
    assert!(matches!(retired, LapError::PublishedIdRetired));
    assert!(!store.has_lap("lap-retired-id"));
}
