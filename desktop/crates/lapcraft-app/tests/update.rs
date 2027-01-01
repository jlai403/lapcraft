use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lapcraft_app::{
    BuildChannel, BuildInfo, UpdateError, UpdateManifest, parse_update_manifest,
    verify_update_manifest,
};
use lapcraft_storage::default_paths;

const PUBLIC_KEY_B64: &str = "+pqTSriAb4JDYzgqE+rytTzxJTzMmRSrFJp3YRg1aJA=";

const VALID_PAYLOAD: &str = r#"{"channel":"preview","version":"0.2.0","build":200,"url":"https://github.com/jlai403/lapcraft/releases/download/v0.2.0/LapCraft-Preview.dmg","notes":"Faster lap review.","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#;
const VALID_SIGNATURE_B64: &str =
    "2de16MxOhdWx43lqRoUve5ZYo7/MnUDCQuqsy4NiuKq3hQFotFBUQNfQqnU2G3X/7Gqz7yqdKW0RQMcpN+IwAg==";

const STABLE_PAYLOAD: &str = r#"{"channel":"stable","version":"0.2.0","build":200,"url":"https://github.com/jlai403/lapcraft/releases/download/v0.2.0/LapCraft.dmg","notes":"Stable release.","sha256":"fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"}"#;
const STABLE_SIGNATURE_B64: &str =
    "Pg6EXoejbXC6xlxtFjXM0kKG01B87XefWK5Myzn0JsXerp6el3hrR1sisJK+VCUE+gipPN3XV6lWX8E8uZqaBA==";

const OLDER_PAYLOAD: &str = r#"{"channel":"preview","version":"0.1.9","build":190,"url":"https://github.com/jlai403/lapcraft/releases/download/preview-latest/LapCraft-Preview.dmg","notes":"Older preview.","sha256":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"}"#;
const OLDER_SIGNATURE_B64: &str =
    "9LywDzWGw9Dy6a8cff36Y853V+Kfz5BW8DLpzCoXE6TNgBXx3h8crtX5Yq7iXdqoT/utRIq/YI3NSOOIkGfTDQ==";

fn valid_manifest() -> UpdateManifest {
    parse_update_manifest(VALID_PAYLOAD).unwrap()
}

fn stable_manifest() -> UpdateManifest {
    parse_update_manifest(STABLE_PAYLOAD).unwrap()
}

fn older_manifest() -> UpdateManifest {
    parse_update_manifest(OLDER_PAYLOAD).unwrap()
}

#[test]
fn valid_newer_manifest_verifies_and_exposes_fields() {
    let manifest = valid_manifest();
    assert_eq!(manifest.canonical_bytes(), VALID_PAYLOAD.as_bytes());
    let verified = verify_update_manifest(
        &manifest,
        VALID_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.1.0",
    )
    .unwrap();
    assert_eq!(verified.channel, BuildChannel::Preview);
    assert_eq!(verified.version, "0.2.0");
    assert_eq!(verified.build, 200);
    assert_eq!(verified.notes, "Faster lap review.");
    assert_eq!(
        verified.url,
        "https://github.com/jlai403/lapcraft/releases/download/v0.2.0/LapCraft-Preview.dmg"
    );
    assert_eq!(verified.manifest, manifest);
    assert_eq!(verified.parsed_version, semver::Version::new(0, 2, 0));
}

#[test]
fn cross_channel_manifest_is_rejected_in_both_directions() {
    let stable = verify_update_manifest(
        &stable_manifest(),
        STABLE_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.1.0",
    )
    .unwrap_err();
    assert_eq!(
        stable,
        UpdateError::ChannelMismatch {
            expected: BuildChannel::Preview,
            found: BuildChannel::Stable,
        }
    );
    let preview = verify_update_manifest(
        &valid_manifest(),
        VALID_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Stable,
        "0.1.0",
    )
    .unwrap_err();
    assert_eq!(
        preview,
        UpdateError::ChannelMismatch {
            expected: BuildChannel::Stable,
            found: BuildChannel::Preview,
        }
    );
}

#[test]
fn same_and_older_versions_are_rejected() {
    let older = verify_update_manifest(
        &older_manifest(),
        OLDER_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.2.0",
    )
    .unwrap_err();
    assert_eq!(
        older,
        UpdateError::NotNewer {
            current: "0.2.0".to_owned(),
            candidate: "0.1.9".to_owned(),
        }
    );
    let same = verify_update_manifest(
        &valid_manifest(),
        VALID_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.2.0",
    )
    .unwrap_err();
    assert_eq!(
        same,
        UpdateError::NotNewer {
            current: "0.2.0".to_owned(),
            candidate: "0.2.0".to_owned(),
        }
    );
    let already_newer = verify_update_manifest(
        &valid_manifest(),
        VALID_SIGNATURE_B64,
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.3.0",
    )
    .unwrap_err();
    assert_eq!(
        already_newer,
        UpdateError::NotNewer {
            current: "0.3.0".to_owned(),
            candidate: "0.2.0".to_owned(),
        }
    );
}

#[test]
fn tampered_manifest_and_malformed_signatures_are_rejected() {
    let mut tampered = valid_manifest();
    tampered.notes = "Replaced notes.".to_owned();
    assert_eq!(
        verify_update_manifest(
            &tampered,
            VALID_SIGNATURE_B64,
            PUBLIC_KEY_B64,
            BuildChannel::Preview,
            "0.1.0",
        ),
        Err(UpdateError::InvalidSignature)
    );

    let mut bit_flipped = VALID_SIGNATURE_B64.to_owned();
    bit_flipped.replace_range(0..1, "3");
    assert_eq!(
        verify_update_manifest(
            &valid_manifest(),
            &bit_flipped,
            PUBLIC_KEY_B64,
            BuildChannel::Preview,
            "0.1.0",
        ),
        Err(UpdateError::InvalidSignature)
    );
    assert_eq!(
        verify_update_manifest(
            &valid_manifest(),
            "not base64!",
            PUBLIC_KEY_B64,
            BuildChannel::Preview,
            "0.1.0",
        ),
        Err(UpdateError::InvalidSignature)
    );
    assert_eq!(
        verify_update_manifest(
            &valid_manifest(),
            "AAAA",
            PUBLIC_KEY_B64,
            BuildChannel::Preview,
            "0.1.0",
        ),
        Err(UpdateError::InvalidSignature)
    );
}

#[test]
fn malformed_pinned_key_is_rejected() {
    let short = STANDARD.encode([0u8; 31]);
    let long = STANDARD.encode([0u8; 33]);
    for key in ["", "not base64!", "AAAA", &short, &long] {
        assert_eq!(
            verify_update_manifest(
                &valid_manifest(),
                VALID_SIGNATURE_B64,
                key,
                BuildChannel::Preview,
                "0.1.0",
            ),
            Err(UpdateError::InvalidKey),
            "key {key:?} should be rejected"
        );
    }
    let other_key = STANDARD.encode([7u8; 32]);
    assert_eq!(
        verify_update_manifest(
            &valid_manifest(),
            VALID_SIGNATURE_B64,
            &other_key,
            BuildChannel::Preview,
            "0.1.0",
        ),
        Err(UpdateError::InvalidSignature)
    );
}

#[test]
fn malformed_versions_are_rejected() {
    for version in ["0.2", "v0.2.0", "0.2.0.1", "", "not-a-version"] {
        let mut manifest = valid_manifest();
        manifest.version = version.to_owned();
        assert_eq!(
            verify_update_manifest(
                &manifest,
                VALID_SIGNATURE_B64,
                PUBLIC_KEY_B64,
                BuildChannel::Preview,
                "0.1.0",
            ),
            Err(UpdateError::InvalidVersion(version.to_owned())),
            "manifest version {version:?} should be rejected"
        );
        assert_eq!(
            verify_update_manifest(
                &valid_manifest(),
                VALID_SIGNATURE_B64,
                PUBLIC_KEY_B64,
                BuildChannel::Preview,
                version,
            ),
            Err(UpdateError::InvalidVersion(version.to_owned())),
            "current version {version:?} should be rejected"
        );
    }
}

#[test]
fn manifest_parsing_rejects_bad_shapes_and_unknown_channels() {
    let parsed = parse_update_manifest(VALID_PAYLOAD).unwrap();
    assert_eq!(parsed, valid_manifest());
    assert!(matches!(
        parse_update_manifest("{}"),
        Err(UpdateError::InvalidManifest(_))
    ));
    assert!(matches!(
        parse_update_manifest(&VALID_PAYLOAD.replace("\"preview\"", "\"beta\"")),
        Err(UpdateError::InvalidManifest(_))
    ));
    assert!(matches!(
        parse_update_manifest("not json"),
        Err(UpdateError::InvalidManifest(_))
    ));
}

#[test]
fn build_channels_define_separate_identities_paths_api_and_feeds() {
    #[cfg(target_os = "macos")]
    let (preview_feed, stable_feed) = (
        "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-macos-aarch64.json",
        "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-macos-aarch64.json",
    );
    #[cfg(target_os = "linux")]
    let (preview_feed, stable_feed) = (
        "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-linux-x86_64.json",
        "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-linux-x86_64.json",
    );
    #[cfg(target_os = "windows")]
    let (preview_feed, stable_feed) = (
        "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-windows-x86_64.json",
        "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-windows-x86_64.json",
    );
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let (preview_feed, stable_feed) = (
        "https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest.json",
        "https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest.json",
    );
    let preview = BuildInfo::for_channel(BuildChannel::Preview);
    let stable = BuildInfo::for_channel(BuildChannel::Stable);
    assert_eq!(preview.channel, BuildChannel::Preview);
    assert_eq!(preview.app_id, "io.github.jlai403.lapcraft.preview");
    assert_eq!(preview.app_name, "LapCraft Preview");
    assert_eq!(preview.data_dir_name, "lapcraft-preview");
    assert_eq!(preview.api_base, "https://preview.api.lapcraft.jlai.ca");
    assert_eq!(preview.update_feed_url, preview_feed);
    assert_eq!(stable.channel, BuildChannel::Stable);
    assert_eq!(stable.app_id, "io.github.jlai403.lapcraft");
    assert_eq!(stable.app_name, "LapCraft");
    assert_eq!(stable.data_dir_name, "lapcraft");
    assert_eq!(stable.api_base, "https://api.lapcraft.jlai.ca");
    assert_eq!(stable.update_feed_url, stable_feed);
    assert_ne!(preview.app_id, stable.app_id);
    assert_ne!(preview.app_name, stable.app_name);
    assert_ne!(preview.data_dir_name, stable.data_dir_name);
    assert_ne!(preview.api_base, stable.api_base);
    assert_ne!(preview.update_feed_url, stable.update_feed_url);
    assert_eq!(preview.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(stable.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(preview.build_number, stable.build_number);
    assert_eq!(preview.public_key_b64, stable.public_key_b64);

    let preview_paths = default_paths(BuildChannel::Preview);
    let stable_paths = default_paths(BuildChannel::Stable);
    assert_eq!(preview_paths, preview.paths());
    assert_eq!(stable_paths, stable.paths());
    assert_ne!(preview_paths.data_dir, stable_paths.data_dir);
    assert_ne!(preview_paths.config_dir, stable_paths.config_dir);
    assert_ne!(preview_paths.cache_dir, stable_paths.cache_dir);
    assert!(
        preview_paths
            .data_dir
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains("preview")
    );
    assert!(
        !stable_paths
            .data_dir
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains("preview")
    );
}

#[test]
fn build_channel_parsing_and_current_default_are_consistent() {
    assert_eq!(
        BuildChannel::from_env_value("preview"),
        Some(BuildChannel::Preview)
    );
    assert_eq!(
        BuildChannel::from_env_value(" STABLE "),
        Some(BuildChannel::Stable)
    );
    assert_eq!(BuildChannel::from_env_value("beta"), None);
    assert_eq!(BuildChannel::Preview.as_str(), "preview");
    assert_eq!(BuildChannel::Stable.as_str(), "stable");
    assert_eq!(BuildChannel::Preview.to_string(), "preview");
    let expected = option_env!("LAPCRAFT_CHANNEL")
        .and_then(BuildChannel::from_env_value)
        .unwrap_or(BuildChannel::Preview);
    assert_eq!(BuildInfo::current().channel, expected);
    assert_eq!(BuildChannel::current(), expected);
    assert_eq!(
        parse_update_manifest(VALID_PAYLOAD).unwrap().channel,
        BuildChannel::Preview
    );
    let json = serde_json::to_string(&BuildChannel::Stable).unwrap();
    assert_eq!(json, "\"stable\"");
    assert_eq!(
        serde_json::from_str::<BuildChannel>("\"preview\"").unwrap(),
        BuildChannel::Preview
    );
    assert!(serde_json::from_str::<BuildChannel>("\"beta\"").is_err());
}
