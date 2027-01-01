use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lapcraft_app::{BuildChannel, parse_update_manifest, verify_update_manifest};
use ring::digest::{SHA256, digest};
use ring::signature::{Ed25519KeyPair, KeyPair};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn desktop_latest_script_writes_a_verifiable_signed_feed() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "lapcraft-desktop-latest-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    let asset = root.join("LapCraft-Preview.dmg");
    let asset_bytes = b"signed desktop artifact";
    fs::write(&asset, asset_bytes).unwrap();
    let seed = [0_u8; 32];
    let keypair = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
    let public_key = STANDARD.encode(keypair.public_key().as_ref());
    let private_key = STANDARD.encode(seed);
    let output = root.join("desktop-latest-macos-aarch64.json");

    let result = Command::new("node")
        .arg(repo_root().join("tools/desktop-latest.mjs"))
        .arg("--channel")
        .arg("preview")
        .arg("--version")
        .arg("9.9.9")
        .arg("--build")
        .arg("777")
        .arg("--url")
        .arg("https://github.com/jlai403/lapcraft/releases/download/preview-latest/LapCraft-Preview.dmg")
        .arg("--notes")
        .arg("Preview build test")
        .arg("--asset")
        .arg(&asset)
        .arg("--staged-sha256")
        .arg("a".repeat(64))
        .arg("--private-key")
        .arg(&private_key)
        .arg("--public-key")
        .arg(&public_key)
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let feed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&output).unwrap()).unwrap();
    let manifest_text = feed["manifest"].to_string();
    let signature = feed["signature"].as_str().unwrap();
    let manifest = parse_update_manifest(&manifest_text).unwrap();
    assert_eq!(manifest.version, "9.9.9");
    assert_eq!(manifest.build, 777);
    assert_eq!(hex(digest(&SHA256, asset_bytes).as_ref()), manifest.sha256);
    let staged = "a".repeat(64);
    assert_eq!(manifest.staged_sha256.as_deref(), Some(staged.as_str()));
    verify_update_manifest(
        &manifest,
        signature,
        &public_key,
        BuildChannel::Preview,
        "0.1.0",
    )
    .unwrap();
    fs::remove_dir_all(&root).unwrap();
}
