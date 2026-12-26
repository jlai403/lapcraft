use std::cell::Cell;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lapcraft_app::{BuildChannel, UpdateError, UpdateManifest, VerifiedUpdate};
use lapcraft_platform::{
    InstallError, InstallFileOps, InstallOutcome, InstallPlan, InstallPlatform, UpdateAssetError,
    UpdateDownloadError, UpdateDownloadEvent, UpdateFeed, UpdateRequest, UpdateResponse,
    UpdateTransport, download_update_asset, fetch_and_verify_update, install_verified_update,
    install_verified_update_with, parse_update_feed, start_update_download,
    verify_update_asset_file, verify_update_feed,
};
use ring::digest::{Context, SHA256};
use ring::signature::{Ed25519KeyPair, KeyPair};

const PUBLIC_KEY_B64: &str = "+pqTSriAb4JDYzgqE+rytTzxJTzMmRSrFJp3YRg1aJA=";
const VALID_FEED_JSON: &str = r#"{"manifest":{"channel":"preview","version":"0.2.0","build":200,"url":"https://github.com/jlai403/lapcraft/releases/download/v0.2.0/LapCraft-Preview.dmg","notes":"Faster lap review.","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"},"signature":"2de16MxOhdWx43lqRoUve5ZYo7/MnUDCQuqsy4NiuKq3hQFotFBUQNfQqnU2G3X/7Gqz7yqdKW0RQMcpN+IwAg=="}"#;

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lapcraft-update-install-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut context = Context::new(&SHA256);
    context.update(bytes);
    let digest = context.finish();
    let mut hex = String::with_capacity(digest.as_ref().len() * 2);
    for byte in digest.as_ref() {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

fn signed_update(bytes: &[u8]) -> (VerifiedUpdate, String) {
    let keypair = Ed25519KeyPair::from_seed_unchecked(&[7_u8; 32]).unwrap();
    let public_key = STANDARD.encode(keypair.public_key().as_ref());
    let manifest = UpdateManifest {
        channel: BuildChannel::Preview,
        version: "0.2.0".to_owned(),
        build: 200,
        url:
            "https://github.com/jlai403/lapcraft/releases/download/v0.2.0/LapCraft-Preview.AppImage"
                .to_owned(),
        notes: "Test update.".to_owned(),
        sha256: sha256_hex(bytes),
    };
    let signature = STANDARD.encode(keypair.sign(&manifest.canonical_bytes()).as_ref());
    let feed = UpdateFeed {
        manifest,
        signature,
    };
    let verified = verify_update_feed(&feed, &public_key, BuildChannel::Preview, "0.1.0").unwrap();
    (verified, public_key)
}

struct FakeTransport {
    status: u16,
    content_length: Option<u64>,
    body: Arc<Vec<u8>>,
    chunk_size: usize,
}

impl FakeTransport {
    fn ok(body: &[u8]) -> Self {
        Self {
            status: 200,
            content_length: Some(body.len() as u64),
            body: Arc::new(body.to_vec()),
            chunk_size: 1024,
        }
    }

    fn chunked(body: &[u8], chunk_size: usize) -> Self {
        Self {
            status: 200,
            content_length: Some(body.len() as u64),
            body: Arc::new(body.to_vec()),
            chunk_size,
        }
    }
}

struct ChunkReader {
    data: Arc<Vec<u8>>,
    offset: usize,
    chunk_size: usize,
}

impl Read for ChunkReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.offset >= self.data.len() {
            return Ok(0);
        }
        let remaining = self.data.len() - self.offset;
        let count = buffer.len().min(self.chunk_size).min(remaining);
        buffer[..count].copy_from_slice(&self.data[self.offset..self.offset + count]);
        self.offset += count;
        Ok(count)
    }
}

impl UpdateTransport for FakeTransport {
    fn get(&self, _request: &UpdateRequest) -> Result<UpdateResponse, String> {
        Ok(UpdateResponse {
            status: self.status,
            content_length: self.content_length,
            body: Box::new(ChunkReader {
                data: Arc::clone(&self.body),
                offset: 0,
                chunk_size: self.chunk_size,
            }),
        })
    }
}

struct FailingOps {
    fail_rename_call: Option<usize>,
    fail_remove_call: Option<usize>,
    renames: AtomicUsize,
    removes: AtomicUsize,
    inner: lapcraft_platform::SystemInstallFileOps,
}

impl FailingOps {
    fn fail_rename(call: usize) -> Self {
        Self {
            fail_rename_call: Some(call),
            fail_remove_call: None,
            renames: AtomicUsize::new(0),
            removes: AtomicUsize::new(0),
            inner: lapcraft_platform::SystemInstallFileOps,
        }
    }

    fn fail_remove(call: usize) -> Self {
        Self {
            fail_rename_call: None,
            fail_remove_call: Some(call),
            renames: AtomicUsize::new(0),
            removes: AtomicUsize::new(0),
            inner: lapcraft_platform::SystemInstallFileOps,
        }
    }
}

impl InstallFileOps for FailingOps {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let call = self.renames.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_rename_call == Some(call) {
            return Err(io::Error::other("injected rename failure"));
        }
        self.inner.rename(from, to)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        let call = self.removes.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_remove_call == Some(call) {
            return Err(io::Error::other("injected remove failure"));
        }
        self.inner.remove_file(path)
    }

    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        let call = self.removes.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_remove_call == Some(call) {
            return Err(io::Error::other("injected remove failure"));
        }
        self.inner.remove_dir_all(path)
    }

    fn copy_file(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.copy_file(from, to)
    }

    fn copy_dir_all(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.copy_dir_all(from, to)
    }

    fn set_executable(&self, path: &Path) -> io::Result<()> {
        self.inner.set_executable(path)
    }
}

fn env_map<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |key| {
        pairs
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| OsString::from(value))
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

#[test]
fn feed_fetch_parses_verifies_and_rejects_wrong_channel_or_status() {
    let transport = FakeTransport::ok(VALID_FEED_JSON.as_bytes());
    let verified = fetch_and_verify_update(
        &transport,
        "https://example.invalid/desktop-latest.json",
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.1.0",
    )
    .unwrap();
    assert_eq!(verified.channel, BuildChannel::Preview);
    assert_eq!(verified.version, "0.2.0");
    assert_eq!(verified.notes, "Faster lap review.");

    let wrong_channel = fetch_and_verify_update(
        &transport,
        "https://example.invalid/desktop-latest.json",
        PUBLIC_KEY_B64,
        BuildChannel::Stable,
        "0.1.0",
    )
    .unwrap_err();
    assert_eq!(
        wrong_channel,
        lapcraft_platform::UpdateFeedError::Rejected(UpdateError::ChannelMismatch {
            expected: BuildChannel::Stable,
            found: BuildChannel::Preview,
        })
    );

    let failed = FakeTransport {
        status: 404,
        content_length: Some(0),
        body: Arc::new(Vec::new()),
        chunk_size: 16,
    };
    let error = fetch_and_verify_update(
        &failed,
        "https://example.invalid/desktop-latest.json",
        PUBLIC_KEY_B64,
        BuildChannel::Preview,
        "0.1.0",
    )
    .unwrap_err();
    assert_eq!(error, lapcraft_platform::UpdateFeedError::HttpStatus(404));

    let malformed = parse_update_feed("not json").unwrap_err();
    assert!(matches!(
        malformed,
        lapcraft_platform::UpdateFeedError::Malformed(_)
    ));
}

#[test]
fn download_asset_verifies_hash_reports_progress_and_replaces_destination() {
    let dir = TempDir::new("download-ok");
    let body = b"new-appimage-payload-0123456789";
    let (update, _) = signed_update(body);
    let destination = dir.path.join("updates").join("LapCraft-Preview.AppImage");
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, b"previous").unwrap();
    let transport = FakeTransport::chunked(body, 5);
    let mut progress = Vec::new();
    let downloaded = download_update_asset(
        &transport,
        &update,
        &destination,
        &mut |update| progress.push(update),
        &|| false,
    )
    .unwrap();
    assert_eq!(downloaded.path, destination);
    assert_eq!(downloaded.bytes, body.len() as u64);
    assert_eq!(downloaded.sha256, sha256_hex(body));
    assert_eq!(fs::read(&destination).unwrap(), body);
    assert!(!sibling(&destination, ".partial").exists());
    assert!(progress.len() > 1);
    assert!(
        progress
            .windows(2)
            .all(|pair| pair[0].downloaded < pair[1].downloaded)
    );
    assert_eq!(progress.last().unwrap().downloaded, body.len() as u64);
    assert_eq!(progress.last().unwrap().total, Some(body.len() as u64));
}

#[test]
fn download_asset_rejects_bad_hash_and_keeps_destination() {
    let dir = TempDir::new("download-hash");
    let (update, _) = signed_update(b"expected-content");
    let destination = dir.path.join("update.bin");
    fs::write(&destination, b"old-content").unwrap();
    let transport = FakeTransport::ok(b"tampered-content");
    let error = download_update_asset(&transport, &update, &destination, &mut |_| {}, &|| false)
        .unwrap_err();
    assert_eq!(
        error,
        UpdateDownloadError::HashMismatch {
            expected: sha256_hex(b"expected-content"),
            actual: sha256_hex(b"tampered-content"),
        }
    );
    assert_eq!(fs::read(&destination).unwrap(), b"old-content");
    assert!(!sibling(&destination, ".partial").exists());
}

#[test]
fn download_asset_rejects_truncated_body_and_keeps_destination() {
    let dir = TempDir::new("download-truncated");
    let body = b"short";
    let (update, _) = signed_update(body);
    let destination = dir.path.join("update.bin");
    fs::write(&destination, b"old-content").unwrap();
    let transport = FakeTransport {
        status: 200,
        content_length: Some(12),
        body: Arc::new(body.to_vec()),
        chunk_size: 2,
    };
    let error = download_update_asset(&transport, &update, &destination, &mut |_| {}, &|| false)
        .unwrap_err();
    assert_eq!(
        error,
        UpdateDownloadError::SizeMismatch {
            expected: 12,
            actual: 5,
        }
    );
    assert_eq!(fs::read(&destination).unwrap(), b"old-content");
    assert!(!sibling(&destination, ".partial").exists());
}

#[test]
fn download_asset_cancel_removes_partial_and_keeps_destination() {
    let dir = TempDir::new("download-cancel");
    let body = b"cancelled-update-payload";
    let (update, _) = signed_update(body);
    let destination = dir.path.join("update.bin");
    fs::write(&destination, b"old-content").unwrap();
    let transport = FakeTransport::chunked(body, 4);
    let cancelled = Cell::new(false);
    let mut calls = 0;
    let error = download_update_asset(
        &transport,
        &update,
        &destination,
        &mut |_| {
            calls += 1;
            cancelled.set(true);
        },
        &|| cancelled.get(),
    )
    .unwrap_err();
    assert_eq!(error, UpdateDownloadError::Cancelled);
    assert_eq!(calls, 1);
    assert_eq!(fs::read(&destination).unwrap(), b"old-content");
    assert!(!sibling(&destination, ".partial").exists());
}

#[test]
fn background_download_reports_progress_and_finishes() {
    let dir = TempDir::new("download-background");
    let body = b"background-update-payload";
    let (update, _) = signed_update(body);
    let destination = dir.path.join("update.bin");
    let transport: Arc<dyn UpdateTransport> = Arc::new(FakeTransport::chunked(body, 3));
    let handle = start_update_download(transport, update, destination.clone());
    let mut progress_calls = 0;
    let result = loop {
        match handle
            .events
            .recv_timeout(Duration::from_secs(5))
            .expect("download event")
        {
            UpdateDownloadEvent::Progress(progress) => {
                assert!(progress.downloaded > 0);
                progress_calls += 1;
            }
            UpdateDownloadEvent::Finished(result) => break result,
        }
    };
    handle.join();
    let downloaded = result.unwrap();
    assert!(progress_calls > 1);
    assert_eq!(downloaded.bytes, body.len() as u64);
    assert_eq!(fs::read(&destination).unwrap(), body);
}

#[test]
fn verify_asset_file_rejects_bad_hash_and_empty_file() {
    let dir = TempDir::new("verify-file");
    let (update, _) = signed_update(b"expected-bytes");
    let wrong = dir.path.join("wrong.bin");
    fs::write(&wrong, b"other-bytes").unwrap();
    let error = verify_update_asset_file(&wrong, &update.manifest).unwrap_err();
    assert_eq!(
        error,
        UpdateAssetError::HashMismatch {
            expected: sha256_hex(b"expected-bytes"),
            actual: sha256_hex(b"other-bytes"),
        }
    );
    let empty = dir.path.join("empty.bin");
    fs::write(&empty, b"").unwrap();
    assert_eq!(
        verify_update_asset_file(&empty, &update.manifest).unwrap_err(),
        UpdateAssetError::Empty(empty)
    );
}

#[test]
fn install_appimage_replaces_file_and_returns_relaunch() {
    let dir = TempDir::new("appimage-ok");
    let installed = dir.path.join("LapCraft-Preview-x86_64.AppImage");
    fs::write(&installed, b"old-binary").unwrap();
    let downloaded = dir.path.join("downloaded.AppImage");
    let body = b"new-binary";
    fs::write(&downloaded, body).unwrap();
    let (update, _) = signed_update(body);
    let plan = InstallPlan::LinuxAppImage {
        installed_path: installed.clone(),
    };
    let outcome = install_verified_update(&plan, &downloaded, &update).unwrap();
    let InstallOutcome::Installed {
        installed_path,
        relaunch,
    } = outcome
    else {
        panic!("expected installed outcome");
    };
    assert_eq!(installed_path, installed);
    assert_eq!(relaunch.program, installed);
    assert!(relaunch.args.is_empty());
    assert_eq!(fs::read(&installed).unwrap(), body);
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
    assert_eq!(fs::read(&downloaded).unwrap(), body);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&installed).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0);
    }
}

#[test]
fn install_appimage_rejects_bad_hash_and_leaves_installed_untouched() {
    let dir = TempDir::new("appimage-hash");
    let installed = dir.path.join("LapCraft-Preview-x86_64.AppImage");
    fs::write(&installed, b"old-binary").unwrap();
    let downloaded = dir.path.join("downloaded.AppImage");
    fs::write(&downloaded, b"tampered-binary").unwrap();
    let (update, _) = signed_update(b"expected-binary");
    let plan = InstallPlan::LinuxAppImage {
        installed_path: installed.clone(),
    };
    let error = install_verified_update(&plan, &downloaded, &update).unwrap_err();
    assert_eq!(
        error,
        InstallError::Verification(UpdateAssetError::HashMismatch {
            expected: sha256_hex(b"expected-binary"),
            actual: sha256_hex(b"tampered-binary"),
        })
    );
    assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn install_appimage_rolls_back_when_swap_fails() {
    let dir = TempDir::new("appimage-rollback");
    let installed = dir.path.join("LapCraft-Preview-x86_64.AppImage");
    fs::write(&installed, b"old-binary").unwrap();
    let downloaded = dir.path.join("downloaded.AppImage");
    let body = b"new-binary";
    fs::write(&downloaded, body).unwrap();
    let (update, _) = signed_update(body);
    let plan = InstallPlan::LinuxAppImage {
        installed_path: installed.clone(),
    };
    let ops = FailingOps::fail_rename(2);
    let error = install_verified_update_with(&plan, &downloaded, &update, &ops).unwrap_err();
    assert!(matches!(error, InstallError::SwapFailed { .. }));
    assert_eq!(ops.renames.load(Ordering::SeqCst), 3);
    assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn install_appimage_rolls_back_when_backup_cleanup_fails() {
    let dir = TempDir::new("appimage-cleanup");
    let installed = dir.path.join("LapCraft-Preview-x86_64.AppImage");
    fs::write(&installed, b"old-binary").unwrap();
    let downloaded = dir.path.join("downloaded.AppImage");
    let body = b"new-binary";
    fs::write(&downloaded, body).unwrap();
    let (update, _) = signed_update(body);
    let plan = InstallPlan::LinuxAppImage {
        installed_path: installed.clone(),
    };
    let ops = FailingOps::fail_remove(1);
    let error = install_verified_update_with(&plan, &downloaded, &update, &ops).unwrap_err();
    assert!(matches!(error, InstallError::SwapFailed { .. }));
    assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn install_recovers_interrupted_previous_swap_before_replacing() {
    let dir = TempDir::new("appimage-recover");
    let installed = dir.path.join("LapCraft-Preview-x86_64.AppImage");
    fs::write(sibling(&installed, ".update-backup"), b"old-binary").unwrap();
    fs::write(sibling(&installed, ".update-new"), b"partial-new").unwrap();
    let downloaded = dir.path.join("downloaded.AppImage");
    let body = b"new-binary";
    fs::write(&downloaded, body).unwrap();
    let (update, _) = signed_update(body);
    let plan = InstallPlan::LinuxAppImage {
        installed_path: installed.clone(),
    };
    install_verified_update(&plan, &downloaded, &update).unwrap();
    assert_eq!(fs::read(&installed).unwrap(), body);
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn install_mac_bundle_replaces_bundle_and_returns_open_relaunch() {
    let dir = TempDir::new("mac-ok");
    let installed = dir.path.join("LapCraft Preview.app");
    fs::create_dir_all(installed.join("Contents/MacOS")).unwrap();
    fs::write(installed.join("Contents/MacOS/lapcraft"), b"old-binary").unwrap();
    fs::write(installed.join("Contents/old-only"), b"old").unwrap();
    let staged_root = dir.path.join("staged");
    let staged = staged_root.join("LapCraft Preview.app");
    fs::create_dir_all(staged.join("Contents/MacOS")).unwrap();
    fs::write(staged.join("Contents/MacOS/lapcraft"), b"new-binary").unwrap();
    fs::write(staged.join("Contents/new-only"), b"new").unwrap();
    let artifact = dir.path.join("update.dmg");
    let artifact_bytes = b"verified-dmg-artifact";
    fs::write(&artifact, artifact_bytes).unwrap();
    let (update, _) = signed_update(artifact_bytes);
    let plan = InstallPlan::MacOsAppBundle {
        installed_app: installed.clone(),
        staged_app: staged.clone(),
    };
    let outcome = install_verified_update(&plan, &artifact, &update).unwrap();
    let InstallOutcome::Installed {
        installed_path,
        relaunch,
    } = outcome
    else {
        panic!("expected installed outcome");
    };
    assert_eq!(installed_path, installed);
    assert_eq!(relaunch.program, PathBuf::from("/usr/bin/open"));
    assert_eq!(
        relaunch.args,
        vec![OsString::from("-n"), installed.as_os_str().to_os_string()]
    );
    assert_eq!(
        fs::read(installed.join("Contents/MacOS/lapcraft")).unwrap(),
        b"new-binary"
    );
    assert!(installed.join("Contents/new-only").is_file());
    assert!(!installed.join("Contents/old-only").exists());
    assert!(staged.join("Contents/MacOS/lapcraft").is_file());
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn install_mac_bundle_rolls_back_when_swap_fails() {
    let dir = TempDir::new("mac-rollback");
    let installed = dir.path.join("LapCraft Preview.app");
    fs::create_dir_all(installed.join("Contents/MacOS")).unwrap();
    fs::write(installed.join("Contents/MacOS/lapcraft"), b"old-binary").unwrap();
    let staged = dir.path.join("staged").join("LapCraft Preview.app");
    fs::create_dir_all(staged.join("Contents/MacOS")).unwrap();
    fs::write(staged.join("Contents/MacOS/lapcraft"), b"new-binary").unwrap();
    let artifact = dir.path.join("update.dmg");
    let artifact_bytes = b"verified-dmg-artifact";
    fs::write(&artifact, artifact_bytes).unwrap();
    let (update, _) = signed_update(artifact_bytes);
    let plan = InstallPlan::MacOsAppBundle {
        installed_app: installed.clone(),
        staged_app: staged,
    };
    let ops = FailingOps::fail_rename(2);
    let error = install_verified_update_with(&plan, &artifact, &update, &ops).unwrap_err();
    assert!(matches!(error, InstallError::SwapFailed { .. }));
    assert_eq!(
        fs::read(installed.join("Contents/MacOS/lapcraft")).unwrap(),
        b"old-binary"
    );
    assert!(!sibling(&installed, ".update-new").exists());
    assert!(!sibling(&installed, ".update-backup").exists());
}

#[test]
fn package_manager_plan_refuses_without_writing() {
    let dir = TempDir::new("package-managed");
    let installed = dir.path.join("lapcraft");
    fs::write(&installed, b"installed").unwrap();
    let before: Vec<_> = fs::read_dir(&dir.path)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    let (update, _) = signed_update(b"new-binary");
    let plan = InstallPlan::PackageManagerOwned {
        manager: "AUR".to_owned(),
    };
    let outcome = install_verified_update(&plan, &dir.path.join("missing"), &update).unwrap();
    assert_eq!(
        outcome,
        InstallOutcome::PackageManagerOwned {
            manager: "AUR".to_owned(),
        }
    );
    assert_eq!(outcome.package_manager(), Some("AUR"));
    assert!(outcome.relaunch_command().is_none());
    assert_eq!(fs::read(&installed).unwrap(), b"installed");
    let after: Vec<_> = fs::read_dir(&dir.path)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn install_plan_resolves_package_manager_and_appimage_environments() {
    let staging = Path::new("/tmp/lapcraft-stage");
    let exe = Path::new("/usr/bin/lapcraft");

    let package_manager = env_map(&[
        ("APPIMAGE", "/home/user/LapCraft.AppImage"),
        ("LAPCRAFT_PACKAGE_MANAGER", "AUR"),
    ]);
    assert_eq!(
        InstallPlan::resolve(InstallPlatform::Linux, exe, staging, package_manager).unwrap(),
        InstallPlan::PackageManagerOwned {
            manager: "AUR".to_owned(),
        }
    );

    let appimage = env_map(&[("APPIMAGE", "/home/user/LapCraft.AppImage")]);
    assert_eq!(
        InstallPlan::resolve(InstallPlatform::Linux, exe, staging, appimage).unwrap(),
        InstallPlan::LinuxAppImage {
            installed_path: PathBuf::from("/home/user/LapCraft.AppImage"),
        }
    );

    let no_appimage = env_map(&[]);
    assert_eq!(
        InstallPlan::resolve(InstallPlatform::Linux, exe, staging, no_appimage).unwrap(),
        InstallPlan::PackageManagerOwned {
            manager: "AUR".to_owned(),
        }
    );

    let mac_exe = Path::new("/Applications/LapCraft Preview.app/Contents/MacOS/lapcraft");
    let mac_plan =
        InstallPlan::resolve(InstallPlatform::MacOs, mac_exe, staging, env_map(&[])).unwrap();
    assert_eq!(
        mac_plan,
        InstallPlan::MacOsAppBundle {
            installed_app: PathBuf::from("/Applications/LapCraft Preview.app"),
            staged_app: PathBuf::from("/tmp/lapcraft-stage/LapCraft Preview.app"),
        }
    );

    let mac_package_manager = env_map(&[("LAPCRAFT_PACKAGE_MANAGER", "AUR")]);
    assert_eq!(
        InstallPlan::resolve(
            InstallPlatform::MacOs,
            mac_exe,
            staging,
            mac_package_manager
        )
        .unwrap(),
        InstallPlan::PackageManagerOwned {
            manager: "AUR".to_owned(),
        }
    );

    let outside_bundle = Path::new("/usr/local/bin/lapcraft");
    assert_eq!(
        InstallPlan::resolve(
            InstallPlatform::MacOs,
            outside_bundle,
            staging,
            env_map(&[])
        )
        .unwrap_err(),
        InstallError::NoAppBundle(outside_bundle.to_path_buf())
    );
}

#[test]
fn outcome_helpers_expose_installed_path_and_relaunch() {
    let dir = TempDir::new("outcome-helpers");
    let installed = dir.path.join("LapCraft.AppImage");
    fs::write(&installed, b"old").unwrap();
    let downloaded = dir.path.join("downloaded");
    fs::write(&downloaded, b"new-bytes").unwrap();
    let (update, _) = signed_update(b"new-bytes");
    let outcome = install_verified_update(
        &InstallPlan::LinuxAppImage {
            installed_path: installed.clone(),
        },
        &downloaded,
        &update,
    )
    .unwrap();
    assert_eq!(outcome.installed_path(), Some(installed.as_path()));
    assert_eq!(
        outcome.relaunch_command().unwrap().program,
        installed.as_path()
    );
    assert!(outcome.package_manager().is_none());
}
