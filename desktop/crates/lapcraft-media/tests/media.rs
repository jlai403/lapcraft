use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lapcraft_media::{AudioDecoder, AudioOutput, MediaError, PixelLayout, VideoDecoder, probe};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn corpus_clip() -> Option<PathBuf> {
    let desktop = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut candidates = Vec::new();
    if let Ok(path) = std::env::var("LAPCRAFT_ACCEPTANCE_CORPUS") {
        candidates.push(PathBuf::from(path));
    }
    candidates.push(desktop.join(".test-corpus/seed-laps-1080p"));
    candidates.push(desktop.join("../.test-corpus/seed-laps-1080p"));
    for directory in candidates {
        if directory.is_file() {
            return Some(directory);
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        let mut clips: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        matches!(
                            extension.to_ascii_lowercase().as_str(),
                            "mp4" | "mkv" | "mov" | "m4v"
                        )
                    })
            })
            .collect();
        clips.sort();
        if let Some(clip) = clips.into_iter().next() {
            return Some(clip);
        }
    }
    let missing = desktop.join(".test-corpus/seed-laps-1080p");
    println!("acceptance corpus missing: {}", missing.display());
    None
}

fn non_ascii_copy(source: &Path, name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "lapcraft-media-{}-{}",
        std::process::id(),
        name.len()
    ));
    fs::create_dir_all(&directory).unwrap();
    let target = directory.join(name);
    fs::copy(source, &target).unwrap();
    target
}

fn remove_copy(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = fs::remove_dir_all(parent);
    }
}

#[test]
fn probes_video_and_audio_fixture() {
    let result = probe(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    let duration = result.duration.unwrap();
    assert!(duration >= Duration::from_millis(1900));
    assert!(duration <= Duration::from_millis(2100));
    assert_eq!(result.video.codec, "h264");
    assert_eq!(result.video.width, 320);
    assert_eq!(result.video.height, 180);
    assert_eq!(result.video.pixel_format, "yuv420p");
    let frame_rate = result.video.frame_rate.unwrap();
    assert!((frame_rate - 30.0).abs() < 0.01);
    let audio = result.audio.unwrap();
    assert_eq!(audio.codec, "aac");
    assert_eq!(audio.sample_rate, 48000);
    assert_eq!(audio.channels, 2);
}

#[test]
fn probe_reports_missing_and_unsupported_inputs() {
    let missing = fixture("does-not-exist.mp4");
    assert_eq!(probe(&missing), Err(MediaError::NotFound(missing.clone())));

    let error = probe(&fixture("tone_only.m4a")).unwrap_err();
    assert!(matches!(error, MediaError::UnsupportedStream(_)));
}

#[test]
fn video_decoder_presents_timestamped_rgba_frames() {
    let mut decoder = VideoDecoder::open(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 180);
        assert_eq!(frame.layout, PixelLayout::Rgba);
        assert_eq!(frame.data.len(), 320 * 180 * 4);
        assert!(frame.data.iter().any(|byte| *byte != 0));
        frames.push(frame);
    }
    assert_eq!(frames.len(), 60);
    assert_eq!(frames[0].timestamp, Duration::ZERO);
    for pair in frames.windows(2) {
        assert!(pair[1].timestamp > pair[0].timestamp);
        assert!(pair[1].pts > pair[0].pts);
    }
    let last = frames.last().unwrap().timestamp;
    assert!(last >= Duration::from_millis(1960));
    assert!(last <= Duration::from_millis(1970));
}

#[test]
fn video_decoder_emits_rgba_pixels_for_a_known_color() {
    let mut decoder = VideoDecoder::open(&fixture("solid_red_16x16_30fps.mp4")).unwrap();
    let frame = decoder.next_frame().unwrap().unwrap();
    assert_eq!(frame.layout, PixelLayout::Rgba);
    assert_eq!((frame.width, frame.height), (16, 16));
    let [red, green, blue, alpha] = [frame.data[0], frame.data[1], frame.data[2], frame.data[3]];
    assert!(red > 200, "red channel was {red}");
    assert!(green < 40, "green channel was {green}");
    assert!(blue < 40, "blue channel was {blue}");
    assert_eq!(alpha, 255);
}

#[test]
fn video_decoder_seeks_and_steps_by_real_timestamps() {
    let mut decoder = VideoDecoder::open(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    decoder.seek(Duration::from_millis(500)).unwrap();
    let frame = decoder.next_frame().unwrap().unwrap();
    assert!(frame.timestamp >= Duration::from_millis(500));
    assert!(frame.timestamp < Duration::from_millis(520));

    let previous = decoder
        .frame_before(Duration::from_millis(500))
        .unwrap()
        .unwrap();
    assert!(previous.timestamp < Duration::from_millis(500));
    assert!(previous.timestamp >= Duration::from_millis(460));
    assert!(previous.timestamp <= Duration::from_millis(475));

    decoder.seek(Duration::ZERO).unwrap();
    let first = decoder.next_frame().unwrap().unwrap();
    assert_eq!(first.timestamp, Duration::ZERO);
}

#[test]
fn audio_decoder_decodes_and_resamples_to_requested_rate() {
    let mut decoder = AudioDecoder::open(&fixture("color_bars_320x180_30fps.mp4"), 48000)
        .unwrap()
        .unwrap();
    let mut frames = 0usize;
    let mut chunks = 0usize;
    let mut peak = 0.0f32;
    let mut last_timestamp = Duration::ZERO;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(chunk.sample_rate, 48000);
        assert_eq!(chunk.channels, 2);
        assert_eq!(chunk.samples.len() % 2, 0);
        assert!(!chunk.samples.is_empty());
        assert!(chunk.timestamp >= last_timestamp);
        last_timestamp = chunk.timestamp;
        frames += chunk.samples.len() / 2;
        chunks += 1;
        for sample in chunk.samples {
            peak = peak.max(sample.abs());
        }
    }
    assert!(chunks > 10);
    assert!(peak > 0.01);
    let seconds = frames as f64 / 48000.0;
    assert!(seconds > 1.9);
    assert!(seconds < 2.2);

    let mut resampled = AudioDecoder::open(&fixture("color_bars_320x180_30fps.mp4"), 24000)
        .unwrap()
        .unwrap();
    let mut half_frames = 0usize;
    while let Some(chunk) = resampled.next_chunk().unwrap() {
        assert_eq!(chunk.sample_rate, 24000);
        half_frames += chunk.samples.len() / 2;
    }
    let half_seconds = half_frames as f64 / 24000.0;
    assert!(half_seconds > 1.9);
    assert!(half_seconds < 2.2);
}

#[test]
fn audio_decoder_seeks_to_requested_timestamp() {
    let mut decoder = AudioDecoder::open(&fixture("color_bars_320x180_30fps.mp4"), 48000)
        .unwrap()
        .unwrap();
    let first = decoder.next_chunk().unwrap().unwrap();
    assert!(first.timestamp <= Duration::from_millis(10));
    decoder.seek(Duration::from_millis(1000)).unwrap();
    let chunk = decoder.next_chunk().unwrap().unwrap();
    assert!(chunk.timestamp >= Duration::from_millis(990));
    assert!(chunk.timestamp < Duration::from_millis(1060));
}

#[test]
fn decoders_accept_non_ascii_paths_with_spaces() {
    let source = fixture("color_bars_320x180_30fps.mp4");
    let copy = non_ascii_copy(&source, "lap café 日本語 with spaces.mp4");
    let result = probe(&copy).unwrap();
    assert_eq!(result.video.width, 320);
    assert_eq!(result.video.height, 180);
    let mut decoder = VideoDecoder::open(&copy).unwrap();
    assert!(decoder.next_frame().unwrap().is_some());
    drop(decoder);
    let mut audio = AudioDecoder::open(&copy, 48000).unwrap().unwrap();
    assert!(audio.next_chunk().unwrap().is_some());
    drop(audio);
    remove_copy(&copy);
}

#[test]
fn audio_output_open_reports_device_state_without_panicking() {
    match AudioOutput::open() {
        Ok(output) => {
            output.reset(Duration::ZERO);
            output.set_playing(false);
            let stats = output.stats();
            assert_eq!(stats.underruns, 0);
            assert_eq!(stats.buffer_depth, Duration::ZERO);
        }
        Err(MediaError::Audio(_)) => {}
        Err(other) => panic!("unexpected audio output error: {other}"),
    }
}

#[test]
fn probes_acceptance_corpus_when_present() {
    let Some(clip) = corpus_clip() else {
        return;
    };
    let primary = probe(&clip).unwrap();
    assert_eq!(primary.video.width, 1920);
    assert_eq!(primary.video.height, 1080);
    assert!(!primary.video.codec.is_empty());

    let copy = non_ascii_copy(&clip, "acceptance café 日本語.mp4");
    let mirrored = probe(&copy).unwrap();
    assert_eq!(mirrored.video.width, 1920);
    assert_eq!(mirrored.video.height, 1080);
    remove_copy(&copy);
}
