use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use lapcraft_app::{ReencodeEvent, start_reencode};
use lapcraft_formats::LapRecord;
use lapcraft_media::{VideoCodec, has_software_video_encoder, keyframe_times_ms};
use lapcraft_storage::LapStore;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lapcraft-app-reencode-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4")
}

fn save_lap(root: &Path) {
    let store = LapStore::new(root);
    let record = LapRecord::new("2026-11-22T10:00:00Z", 2_000);
    store.save("lap-1", &record).unwrap();
}

fn wait_finished(handle: &lapcraft_app::ReencodeHandle, timeout: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        while let Ok(event) = handle.events.try_recv() {
            if let ReencodeEvent::Finished { result, .. } = event {
                return result;
            }
        }
        if start.elapsed() > timeout {
            panic!("timed out waiting for re-encode");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn reencode_rebuilds_keyframes_and_replaces_the_clip() {
    if !has_software_video_encoder(VideoCodec::H264) {
        return;
    }
    let root = temp_root("ok");
    save_lap(&root);
    let dir = root.join("laps/lap-1");
    let replay = dir.join("replay.mp4");
    fs::copy(fixture(), &replay).unwrap();
    let handle = start_reencode(&root, "lap-1");
    wait_finished(&handle, Duration::from_secs(60)).unwrap();
    assert!(replay.is_file());
    assert!(!dir.join("replay.mp4.bak").exists());
    assert!(!dir.join("replay.mp4.reencode.mp4").exists());
    let keyframes = keyframe_times_ms(&replay).unwrap();
    assert!(keyframes.len() >= 8, "keyframes: {keyframes:?}");
}

#[test]
fn reencode_without_a_clip_reports_failure_without_creating_files() {
    let root = temp_root("missing");
    save_lap(&root);
    let handle = start_reencode(&root, "lap-1");
    let result = wait_finished(&handle, Duration::from_secs(5));
    assert_eq!(result, Err("No replay clip".to_owned()));
    let dir = root.join("laps/lap-1");
    assert!(!dir.join("replay.mp4").exists());
    assert!(!dir.join("replay.mp4.reencode.mp4").exists());
}
