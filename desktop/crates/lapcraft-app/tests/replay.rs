use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use lapcraft_app::{
    ReplayEvent, ReplayHandle, ReplaySaveOutcome, discard_pending, frame_step, lap_span_ms,
    remove_replay, snap_to_frame, start_replay_import, start_replay_save, sync_preview,
};
use lapcraft_domain::Sample;
use lapcraft_formats::{
    LapOrigin, LapRecord, PublishedRef, ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset,
    ReplayResolution, encode_telemetry, replay_profile,
};
use lapcraft_storage::LapStore;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-app-replay-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../lapcraft-media/tests/fixtures")
}

fn save_lap(root: &Path, lap_time_ms: i32) {
    let store = LapStore::new(root);
    let mut record = LapRecord::new("2026-11-22T10:00:00Z", lap_time_ms);
    record.start_tick_nanos = 1_000_000_000;
    record.end_tick_nanos = 1_000_000_000 + i64::from(lap_time_ms) * 1_000_000;
    store.save("lap-1", &record).unwrap();
}

fn wait_events(handle: &ReplayHandle, timeout: Duration) -> Vec<ReplayEvent> {
    let start = Instant::now();
    let mut events = Vec::new();
    loop {
        while let Ok(event) = handle.events.try_recv() {
            let terminal = matches!(
                event,
                ReplayEvent::SyncFinished { .. }
                    | ReplayEvent::SaveFinished { .. }
                    | ReplayEvent::Stills { .. }
                    | ReplayEvent::Failed { .. }
                    | ReplayEvent::Cancelled { .. }
            );
            events.push(event);
            if terminal {
                return events;
            }
        }
        if start.elapsed() > timeout {
            panic!("timed out waiting for replay job events: {events:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn missing_import_source_reports_failure_without_pending_file() {
    let root = temp_root("missing");
    save_lap(&root, 1_000);
    let handle = start_replay_import(&root, "lap-1", Some(root.join("missing.mp4")));
    let events = wait_events(&handle, Duration::from_secs(5));
    assert!(matches!(events.last(), Some(ReplayEvent::Failed { .. })));
    let dir = root.join("laps/lap-1");
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("replay.mp4").exists());
}

#[test]
fn unreadable_import_reports_failure_and_removes_pending_source() {
    let root = temp_root("unreadable");
    save_lap(&root, 1_000);
    let bogus = root.join("bogus.mp4");
    fs::write(&bogus, b"not a video").unwrap();
    let handle = start_replay_import(&root, "lap-1", Some(bogus));
    let events = wait_events(&handle, Duration::from_secs(10));
    assert!(matches!(events.last(), Some(ReplayEvent::Failed { .. })));
    assert!(!root.join("laps/lap-1/source.mp4").exists());
}

#[test]
fn import_copies_source_probes_clip_and_reports_failed_hud_sync() {
    let root = temp_root("import");
    save_lap(&root, 1_000);
    let source = fixture().join("color_bars_320x180_30fps.mp4");
    let handle = start_replay_import(&root, "lap-1", Some(source));
    let events = wait_events(&handle, Duration::from_secs(20));
    let prepared = events
        .iter()
        .find_map(|event| match event {
            ReplayEvent::SourcePrepared {
                duration_ms,
                frame_duration_us,
                frame_times,
                had_clip,
                ..
            } => Some((
                *duration_ms,
                *frame_duration_us,
                frame_times.len(),
                *had_clip,
            )),
            _ => None,
        })
        .expect("source prepared event");
    assert!((1900..=2100).contains(&prepared.0));
    assert_eq!(prepared.1, 33_333);
    assert_eq!(prepared.2, 60);
    assert!(!prepared.3);
    assert!(matches!(
        events.last(),
        Some(ReplayEvent::SyncFinished { outcome: None, .. })
    ));
    let dir = root.join("laps/lap-1");
    assert!(dir.join("source.mp4").is_file());
    assert!(!dir.join("replay.mp4").exists());

    let resumed = start_replay_import(&root, "lap-1", None);
    let events = wait_events(&resumed, Duration::from_secs(20));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, ReplayEvent::SourcePrepared { .. }))
    );
    assert!(matches!(
        events.last(),
        Some(ReplayEvent::SyncFinished { outcome: None, .. })
    ));
}

#[test]
fn save_with_original_profile_attaches_trimmed_clip_and_clears_source() {
    let root = temp_root("save-original");
    save_lap(&root, 1_000);
    let store = LapStore::new(&root);
    let source = root.join("source.mp4");
    fs::copy(fixture().join("color_bars_320x180_30fps.mp4"), &source).unwrap();
    store.copy_source("lap-1", &source).unwrap();
    let profile = replay_profile(
        ReplayPreset::Original,
        ReplayKeyframes::Frame,
        ReplayAudio::Stereo,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    let handle = start_replay_save(&root, "lap-1", 200, profile);
    let events = wait_events(&handle, Duration::from_secs(20));
    assert!(matches!(
        events.last(),
        Some(ReplayEvent::SaveFinished {
            outcome: ReplaySaveOutcome::Saved {
                compact_failed: false
            },
            ..
        })
    ));
    let dir = root.join("laps/lap-1");
    assert!(dir.join("replay.mp4").is_file());
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("replay.mp4.tmp").exists());
    let loaded = store.load("lap-1").unwrap();
    let probe = lapcraft_media::probe_clip(&dir.join("replay.mp4")).unwrap();
    assert!(loaded.lead_in_ms >= 0);
    assert!(loaded.lead_in_ms <= 200);
    assert!(probe.duration_ms >= 900);
    let summary = store.summary("lap-1").unwrap();
    assert!(summary.has_replay);
    assert!(!summary.replay_pending);
}

#[test]
fn save_with_transcoding_profile_compacts_clip() {
    if !lapcraft_media::has_software_video_encoder(lapcraft_media::VideoCodec::H264) {
        return;
    }
    let root = temp_root("save-compact");
    save_lap(&root, 500);
    let store = LapStore::new(&root);
    let source = root.join("source.mp4");
    fs::copy(fixture().join("color_bars_320x180_30fps.mp4"), &source).unwrap();
    store.copy_source("lap-1", &source).unwrap();
    let mut profile = replay_profile(
        ReplayPreset::Compact,
        ReplayKeyframes::Fast,
        ReplayAudio::Mono,
        ReplayResolution::Hd,
        ReplayCodec::H264,
    );
    profile.width = 160;
    profile.height = 90;
    profile.video_bitrate = 600_000;
    profile.audio_bitrate = 64_000;
    let handle = start_replay_save(&root, "lap-1", 100, profile);
    let events = wait_events(&handle, Duration::from_secs(30));
    assert!(matches!(
        events.last(),
        Some(ReplayEvent::SaveFinished {
            outcome: ReplaySaveOutcome::Saved {
                compact_failed: false
            },
            ..
        })
    ));
    let dir = root.join("laps/lap-1");
    let probe = lapcraft_media::probe(&dir.join("replay.mp4")).unwrap();
    assert_eq!(probe.video.codec, "h264");
    assert_eq!(probe.video.width, 160);
    assert_eq!(probe.video.height, 90);
    assert_eq!(probe.audio.unwrap().channels, 1);
    assert!(!dir.join("replay.mp4.compact.mp4").exists());
    assert!(!dir.join("source.mp4").exists());
}

#[test]
fn save_without_pending_source_fails_and_keeps_existing_replay() {
    let root = temp_root("save-missing");
    save_lap(&root, 1_000);
    let dir = root.join("laps/lap-1");
    fs::write(dir.join("replay.mp4"), b"old-clip").unwrap();
    let profile = replay_profile(
        ReplayPreset::Balanced,
        ReplayKeyframes::Frame,
        ReplayAudio::Stereo,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    let handle = start_replay_save(&root, "lap-1", 0, profile);
    let events = wait_events(&handle, Duration::from_secs(5));
    assert!(matches!(
        events.last(),
        Some(ReplayEvent::SaveFinished {
            outcome: ReplaySaveOutcome::Failed { .. },
            ..
        })
    ));
    assert_eq!(fs::read(dir.join("replay.mp4")).unwrap(), b"old-clip");
}

#[test]
fn fetched_lap_blocks_replay_import_save_and_remove() {
    let root = temp_root("fetched-replay");
    let store = LapStore::new(&root);
    let id = "lap-fetched";
    let mut record = LapRecord::new("2026-12-11T20:00:00Z", 1_000);
    record.origin = LapOrigin::Fetched;
    record.published = Some(PublishedRef {
        id: id.to_owned(),
        published_at: Some("2026-12-12T00:00:00Z".to_owned()),
        account_id: None,
    });
    store
        .write_fetched(
            id,
            &record,
            &encode_telemetry(&[Sample::test_sample(0, 1, 0)]),
        )
        .unwrap();
    let dir = root.join("laps").join(id);
    let source = fixture().join("color_bars_320x180_30fps.mp4");

    let handle = start_replay_import(&root, id, Some(source.clone()));
    let events = wait_events(&handle, Duration::from_secs(5));
    match events.last() {
        Some(ReplayEvent::Failed { message, .. }) => assert!(message.contains("read-only")),
        other => panic!("unexpected import events: {other:?}"),
    }
    assert!(!dir.join("source.mp4").exists());
    assert!(!dir.join("replay.mp4").exists());

    fs::copy(&source, dir.join("source.mp4")).unwrap();
    let profile = replay_profile(
        ReplayPreset::Original,
        ReplayKeyframes::Frame,
        ReplayAudio::Stereo,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    let handle = start_replay_save(&root, id, 0, profile);
    let events = wait_events(&handle, Duration::from_secs(5));
    match events.last() {
        Some(ReplayEvent::SaveFinished {
            outcome: ReplaySaveOutcome::Failed { message },
            ..
        }) => assert!(message.contains("read-only")),
        other => panic!("unexpected save events: {other:?}"),
    }
    assert!(!dir.join("replay.mp4").exists());

    fs::write(dir.join("replay.mp4"), b"downloaded-clip").unwrap();
    let error = remove_replay(&root, id).unwrap_err();
    assert!(error.contains("read-only"));
    assert_eq!(
        fs::read(dir.join("replay.mp4")).unwrap(),
        b"downloaded-clip"
    );
    assert_eq!(store.load(id).unwrap().lead_in_ms, 0);
}

#[test]
fn discard_and_remove_replay_helpers_update_store() {
    let root = temp_root("helpers");
    save_lap(&root, 1_000);
    let store = LapStore::new(&root);
    let source = fixture().join("color_bars_320x180_30fps.mp4");
    store.copy_source("lap-1", &source).unwrap();
    assert!(discard_pending(&root, "lap-1").unwrap());
    assert!(!root.join("laps/lap-1/source.mp4").exists());
    fs::write(root.join("laps/lap-1/replay.mp4"), b"clip").unwrap();
    assert!(remove_replay(&root, "lap-1").unwrap());
    assert!(!root.join("laps/lap-1/replay.mp4").exists());
    assert_eq!(store.load("lap-1").unwrap().lead_in_ms, 0);
}

#[test]
fn sync_preview_and_frame_helpers_match_models() {
    let root = temp_root("preview");
    let store = LapStore::new(&root);
    let mut record = LapRecord::new("2026-11-22T10:00:00Z", 90_000);
    record.start_tick_nanos = 1_000_000_000;
    record.end_tick_nanos = 1_000_000_000 + 90_000_000_000;
    store.save("lap-1", &record).unwrap();
    let source = fixture().join("color_bars_320x180_30fps.mp4");
    store.copy_source("lap-1", &source).unwrap();
    let preview = sync_preview(&root, "lap-1", Some(200)).unwrap();
    assert!(preview.duration_ms >= 1900);
    assert_eq!(preview.frame_times.len(), 60);
    assert_eq!(preview.frame_duration_us, 33_333);
    assert!(preview.range.is_none());
    assert!(matches!(
        preview.check,
        Some(lapcraft_domain::clip::SyncCheck::EndBeforeLine { .. })
    ));
    assert_eq!(snap_to_frame(&preview.frame_times, 510), 500);
    let frames = [0, 1_000_000, 2_000_000];
    assert_eq!(frame_step(&frames, 0, 1, 33_333), 1_500);
    assert_eq!(frame_step(&frames, 2_000, -1, 33_333), 1_500);
    assert_eq!(frame_step(&[], 1_000, 1, 33_333), 1_034);
    assert_eq!(frame_step(&[], 1_000, -5, 33_333), 834);

    record.end_tick_nanos = 1_000_000_000 + 91_500_000_000;
    assert_eq!(lap_span_ms(&record), 91_500);
    record.end_tick_nanos = record.start_tick_nanos;
    assert_eq!(lap_span_ms(&record), 90_000);
}
