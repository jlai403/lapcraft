use std::path::{Path, PathBuf};

use lapcraft_media::{
    extract_frame_at, extract_hud_frame, frame_scales, frame_times_us, keyframe_times_ms,
    probe_clip,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn probe_clip_reports_duration_and_frame_step() {
    let probe = probe_clip(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    assert!((1900..=2100).contains(&probe.duration_ms));
    assert_eq!(probe.frame_duration_us, 33_333);
    assert_eq!(probe.frame_ms(), 33);
}

#[test]
fn frame_times_lists_every_video_frame_in_order() {
    let times = frame_times_us(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    assert_eq!(times.len(), 60);
    assert_eq!(times[0], 0);
    for pair in times.windows(2) {
        assert!(pair[1] > pair[0]);
    }
    assert!(times[59] >= 1_960_000);
    assert!(times[59] <= 1_970_000);
}

#[test]
fn keyframe_times_are_sorted_and_include_the_start() {
    let times = keyframe_times_ms(&fixture("color_bars_320x180_30fps.mp4")).unwrap();
    assert!(!times.is_empty());
    assert!(times.contains(&0));
    for pair in times.windows(2) {
        assert!(pair[1] > pair[0]);
    }
}

#[test]
fn extracts_the_frame_at_the_requested_time_with_scale_limits() {
    let scaled = frame_scales(&fixture("color_bars_320x180_30fps.mp4"), 160, 90).unwrap();
    assert_eq!(scaled, (160, 90));
    let frame = extract_frame_at(&fixture("color_bars_320x180_30fps.mp4"), 500, 160, 90)
        .unwrap()
        .unwrap();
    assert_eq!(frame.width, 160);
    assert_eq!(frame.height, 90);
    assert_eq!(frame.rgba.len(), 160 * 90 * 4);
    assert!(frame.timestamp_ms >= 495 && frame.timestamp_ms <= 520);

    let hud = extract_hud_frame(&fixture("color_bars_320x180_30fps.mp4"), 1000)
        .unwrap()
        .unwrap();
    assert_eq!(hud.width, 320);
    assert_eq!(hud.height, 180);
    assert_eq!(hud.thumbnail().unwrap().width, 320);
    let crop = hud.crop(10, 10, 49, 49).unwrap();
    assert_eq!((crop.width, crop.height), (40, 40));
    assert_eq!(crop.rgba.len(), 40 * 40 * 4);
}

use std::sync::atomic::AtomicBool;

use lapcraft_media::{
    AudioMode, TranscodeProfile, TrimWindow, VideoCodec, has_software_video_encoder, transcode,
    trim_remux,
};

fn output_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lapcraft-media-encode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn h264_profile(width: u32, height: u32) -> TranscodeProfile {
    TranscodeProfile {
        width,
        height,
        codec: VideoCodec::H264,
        video_bitrate: 1_000_000,
        keyframe_interval_seconds: 0.5,
        audio: AudioMode::Stereo,
        audio_bitrate: 96_000,
    }
}

#[test]
fn transcode_h264_scales_and_keeps_stereo_audio() {
    if !has_software_video_encoder(VideoCodec::H264) {
        return;
    }
    let output = output_path("transcode-h264.mp4");
    let profile = h264_profile(160, 90);
    let mut updates = Vec::new();
    transcode(
        &fixture("color_bars_320x180_30fps.mp4"),
        &output,
        &profile,
        &mut |progress| updates.push(progress),
        &AtomicBool::new(false),
    )
    .unwrap();
    let probe = lapcraft_media::probe(&output).unwrap();
    assert_eq!(probe.video.codec, "h264");
    assert_eq!(probe.video.width, 160);
    assert_eq!(probe.video.height, 90);
    let duration = probe.duration.unwrap().as_millis() as i64;
    assert!((1800..=2200).contains(&duration));
    assert_eq!(probe.audio.unwrap().channels, 2);
    assert!(!updates.is_empty());
    assert!(updates.last().copied().unwrap() >= 1.0 - f32::EPSILON);
    let keyframes = keyframe_times_ms(&output).unwrap();
    assert!(keyframes.len() >= 3, "keyframes: {keyframes:?}");
    assert!(keyframes[0] == 0);
    assert!(keyframes[1] <= 600 && keyframes[1] >= 450);
    let _ = std::fs::remove_file(output);
}

#[test]
fn transcode_hevc_720p_and_mono_audio() {
    if !has_software_video_encoder(VideoCodec::Hevc) {
        return;
    }
    let output = output_path("transcode-hevc.mp4");
    let profile = TranscodeProfile {
        width: 128,
        height: 72,
        codec: VideoCodec::Hevc,
        video_bitrate: 500_000,
        keyframe_interval_seconds: 0.5,
        audio: AudioMode::Mono,
        audio_bitrate: 64_000,
    };
    transcode(
        &fixture("color_bars_320x180_30fps.mp4"),
        &output,
        &profile,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let probe = lapcraft_media::probe(&output).unwrap();
    assert_eq!(probe.video.codec, "hevc");
    assert_eq!(probe.video.width, 128);
    assert_eq!(probe.video.height, 72);
    let audio = probe.audio.unwrap();
    assert_eq!(audio.codec, "aac");
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.sample_rate, 48_000);
    let _ = std::fs::remove_file(output);
}

#[test]
fn transcode_removes_audio_and_cancels_cleanly() {
    if !has_software_video_encoder(VideoCodec::H264) {
        return;
    }
    let output = output_path("transcode-remove.mp4");
    let profile = TranscodeProfile {
        width: 160,
        height: 90,
        codec: VideoCodec::H264,
        video_bitrate: 800_000,
        keyframe_interval_seconds: 0.1,
        audio: AudioMode::Remove,
        audio_bitrate: 0,
    };
    transcode(
        &fixture("color_bars_320x180_30fps.mp4"),
        &output,
        &profile,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let probe = lapcraft_media::probe(&output).unwrap();
    assert!(probe.audio.is_none());
    let keyframes = keyframe_times_ms(&output).unwrap();
    assert!(keyframes.len() >= 10, "keyframes: {keyframes:?}");
    let _ = std::fs::remove_file(&output);

    let cancelled = output_path("transcode-cancel.mp4");
    let result = transcode(
        &fixture("color_bars_320x180_30fps.mp4"),
        &cancelled,
        &profile,
        &mut |_| {},
        &AtomicBool::new(true),
    );
    assert_eq!(result, Err(lapcraft_media::MediaError::Cancelled));
    assert!(!cancelled.exists());
}

#[test]
fn trim_remux_starts_at_keyframe_and_reports_lead_in() {
    if !has_software_video_encoder(VideoCodec::H264) {
        return;
    }
    let encoded = output_path("trim-source.mp4");
    let profile = h264_profile(160, 90);
    transcode(
        &fixture("color_bars_320x180_30fps.mp4"),
        &encoded,
        &profile,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(keyframe_times_ms(&encoded).unwrap().contains(&500));

    let trimmed = output_path("trimmed.mp4");
    let output = trim_remux(
        &encoded,
        &trimmed,
        TrimWindow {
            start_ms: 700,
            end_ms: 1_500,
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(output.start_offset_ms, 200);
    let probe = lapcraft_media::probe(&trimmed).unwrap();
    let duration = probe.duration.unwrap().as_millis() as i64;
    assert!((900..=1_200).contains(&duration), "duration {duration}");
    assert_eq!(probe.video.codec, "h264");
    assert_eq!(probe.audio.unwrap().codec, "aac");
    let frames = frame_times_us(&trimmed).unwrap();
    assert_eq!(frames[0], 0);
    assert!(frames.last().copied().unwrap() >= 900_000);
    assert!(frames.last().copied().unwrap() <= 1_100_000);

    assert_eq!(
        trim_remux(
            &encoded,
            &trimmed,
            TrimWindow {
                start_ms: 700,
                end_ms: 700,
            },
            &AtomicBool::new(false),
        ),
        Err(lapcraft_media::MediaError::NoKeyframe)
    );
    let _ = std::fs::remove_file(encoded);
    let _ = std::fs::remove_file(trimmed);
}

#[test]
fn trim_remux_handles_committed_fixture_frames() {
    let trimmed = output_path("fixture-trim.mp4");
    let output = trim_remux(
        &fixture("color_bars_320x180_30fps.mp4"),
        &trimmed,
        TrimWindow {
            start_ms: 500,
            end_ms: 1_500,
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(output.start_offset_ms >= 0);
    let probe = lapcraft_media::probe(&trimmed).unwrap();
    let duration = probe.duration.unwrap().as_millis() as i64;
    assert!((900..=1_600).contains(&duration));
    let frames = frame_times_us(&trimmed).unwrap();
    assert!(frames.len() >= 25, "frames {}", frames.len());
    assert!(frames[0] >= 0);
    let mut decoder = lapcraft_media::VideoDecoder::open(&trimmed).unwrap();
    let mut count = 0;
    while decoder.next_frame().unwrap().is_some() {
        count += 1;
    }
    assert!(count >= 25, "decoded {count}");
    let _ = std::fs::remove_file(trimmed);
}

#[test]
fn frame_extraction_picks_the_closest_frame_to_the_request() {
    let after = extract_frame_at(&fixture("color_bars_320x180_30fps.mp4"), 555, 320, 180)
        .unwrap()
        .unwrap();
    assert_eq!(after.timestamp_ms, 566);
    let before = extract_frame_at(&fixture("color_bars_320x180_30fps.mp4"), 534, 320, 180)
        .unwrap()
        .unwrap();
    assert_eq!(before.timestamp_ms, 533);
    let end = extract_frame_at(&fixture("color_bars_320x180_30fps.mp4"), 5_000, 320, 180)
        .unwrap()
        .unwrap();
    assert!(end.timestamp_ms >= 1_960);
}
