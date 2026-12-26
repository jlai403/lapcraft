use lapcraft_formats::{
    ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayResolution, audio_caption,
    codec_caption, estimate_replay_bytes, estimated_original_bytes, keyframes_caption,
    preset_caption, replay_profile, resolution_caption,
};

#[test]
fn balanced_defaults_match_android() {
    let profile = replay_profile(
        ReplayPreset::Balanced,
        ReplayKeyframes::Frame,
        ReplayAudio::Stereo,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    assert!(profile.transcode);
    assert_eq!(profile.width, 1920);
    assert_eq!(profile.height, 1080);
    assert_eq!(profile.video_mime(), "video/hevc");
    assert_eq!(profile.video_bitrate, 5_000_000);
    assert_eq!(profile.keyframe_interval_seconds, 0.1);
    assert_eq!(profile.audio_bitrate, 96_000);
    assert_eq!(estimate_replay_bytes(&profile, 90_000), 77_395_500);
}

#[test]
fn original_stores_without_transcoding_or_estimate() {
    let profile = replay_profile(
        ReplayPreset::Original,
        ReplayKeyframes::Frame,
        ReplayAudio::Stereo,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    assert!(!profile.transcode);
    assert_eq!(profile.video_bitrate, 5_000_000);
    assert_eq!(estimate_replay_bytes(&profile, 90_000), 0);
}

#[test]
fn compact_720p_h264_mono_matches_android() {
    let profile = replay_profile(
        ReplayPreset::Compact,
        ReplayKeyframes::Fast,
        ReplayAudio::Mono,
        ReplayResolution::Hd,
        ReplayCodec::H264,
    );
    assert_eq!(profile.width, 1280);
    assert_eq!(profile.height, 720);
    assert_eq!(profile.video_mime(), "video/avc");
    assert_eq!(profile.video_bitrate, 3_000_000);
    assert_eq!(profile.keyframe_interval_seconds, 0.5);
    assert_eq!(profile.audio_bitrate, 64_000);
    assert_eq!(estimate_replay_bytes(&profile, 60_000), 22_980_000);
    assert_eq!(
        estimated_original_bytes(10_000_000, 60_000, 120_000),
        5_000_000
    );
}

#[test]
fn estimates_handle_removed_audio_and_invalid_inputs() {
    let profile = replay_profile(
        ReplayPreset::Balanced,
        ReplayKeyframes::Sparse,
        ReplayAudio::Remove,
        ReplayResolution::FullHd,
        ReplayCodec::Hevc,
    );
    assert_eq!(profile.audio_bitrate, 0);
    assert!(!profile.audio_enabled());
    assert_eq!(estimate_replay_bytes(&profile, 90_000), 56_250_000);
    assert_eq!(estimate_replay_bytes(&profile, 0), 0);
    assert_eq!(estimated_original_bytes(0, 10_000, 100_000), 0);
    assert_eq!(estimated_original_bytes(100, 0, 100_000), 0);
    assert_eq!(estimated_original_bytes(100, 10_000, 0), 0);
}

#[test]
fn captions_match_android_copy() {
    assert_eq!(
        preset_caption(ReplayPreset::Original),
        "Stores the trimmed clip as-is. Largest files, no quality loss, slowest scrubbing."
    );
    assert!(preset_caption(ReplayPreset::Balanced).contains("about 5 Mbps"));
    assert!(preset_caption(ReplayPreset::Compact).contains("~3 Mbps"));
    assert_eq!(
        keyframes_caption(ReplayKeyframes::Standard),
        "Balanced scrub speed and size."
    );
    assert_eq!(
        audio_caption(ReplayAudio::Stereo),
        "Keeps engine audio in stereo."
    );
    assert_eq!(
        resolution_caption(ReplayResolution::Hd),
        "About 25% smaller than 1080p; slightly softer on large screens."
    );
    assert_eq!(
        codec_caption(ReplayCodec::H264),
        "Larger files, but plays on older devices without HEVC."
    );
    assert_eq!(ReplayPreset::Compact.label(), "Compact");
    assert_eq!(ReplayKeyframes::Frame.label(), "Frame (0.1 s)");
    assert_eq!(ReplayAudio::Mono.label(), "Mono 64 kbps");
    assert_eq!(ReplayResolution::FullHd.label(), "1080p");
    assert_eq!(ReplayCodec::Hevc.label(), "HEVC");
}
