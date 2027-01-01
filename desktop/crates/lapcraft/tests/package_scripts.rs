#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const KEY_A: &str = "+pqTSriAb4JDYzgqE+rytTzxJTzMmRSrFJp3YRg1aJA=";
const KEY_B: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    binary: PathBuf,
    icon: PathBuf,
    output: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "lapcraft-package-script-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let binary = root.join("lapcraft");
        let icon = root.join("icon.png");
        fs::write(&icon, b"icon").unwrap();
        let output = root.join("dist");
        Self {
            root,
            binary,
            icon,
            output,
        }
    }

    fn write_runnable_binary(&self, channel: &str, version: &str, build: &str, public_key: &str) {
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"--build-info\" ]; then\n\
             printf '%s\\n' 'LAPCRAFT_BUILD_CHANNEL={channel}'\n\
             printf '%s\\n' 'channel={channel}'\n\
             printf '%s\\n' 'app_id=io.github.jlai403.lapcraft.preview'\n\
             printf '%s\\n' 'version={version}'\n\
             printf '%s\\n' 'build={build}'\n\
             printf '%s\\n' 'public_key={public_key}'\n\
             exit 0\n\
             fi\n\
             exit 1\n"
        );
        self.write_script(&script);
    }

    fn write_cross_compiled_binary(
        &self,
        channel: &str,
        version: &str,
        build: &str,
        public_key: &str,
    ) {
        let script = format!(
            "#!/bin/sh\n\
             record='LAPCRAFT_BUILD_INFO channel={channel} version={version} build={build} public_key={public_key} end'\n\
             exit 1\n"
        );
        self.write_script(&script);
    }

    fn write_script(&self, script: &str) {
        fs::write(&self.binary, script).unwrap();
        let mut permissions = fs::metadata(&self.binary).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&self.binary, permissions).unwrap();
    }

    fn run_script(
        &self,
        script: &str,
        version: &str,
        build: &str,
        channel: &str,
        key: &str,
    ) -> Output {
        let script_path = repo_root().join("desktop/scripts").join(script);
        Command::new("sh")
            .arg(script_path)
            .arg(&self.binary)
            .arg(version)
            .arg(build)
            .arg(&self.output)
            .arg(&self.icon)
            .arg(channel)
            .arg(key)
            .env("APPIMAGETOOL", "missing-lapcraft-appimagetool")
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_rejected(output: Output, expected: &str) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains(expected),
        "stderr {:?} did not contain {expected:?}",
        stderr(&output)
    );
}

#[test]
fn package_scripts_reject_compiled_identity_mismatches() {
    for script in ["package-linux-appimage.sh", "package-macos.sh"] {
        let fixture = Fixture::new("version-mismatch");
        fixture.write_runnable_binary("preview", "0.1.0", "42", "");
        let output = fixture.run_script(script, "0.2.0", "42", "preview", "");
        assert_rejected(output, "does not match package version");

        let fixture = Fixture::new("build-mismatch");
        fixture.write_runnable_binary("preview", "0.2.0", "41", "");
        let output = fixture.run_script(script, "0.2.0", "42", "preview", "");
        assert_rejected(output, "does not match package build");

        let fixture = Fixture::new("key-mismatch");
        fixture.write_runnable_binary("preview", "0.2.0", "42", KEY_A);
        let output = fixture.run_script(script, "0.2.0", "42", "preview", KEY_B);
        assert_rejected(output, "does not match package update public key");

        let fixture = Fixture::new("channel-mismatch");
        fixture.write_runnable_binary("stable", "0.2.0", "42", KEY_A);
        let output = fixture.run_script(script, "0.2.0", "42", "preview", KEY_A);
        assert_rejected(output, "does not match preview");
    }
}

#[test]
fn package_scripts_fallback_to_embedded_record_for_cross_compiled_binaries() {
    for script in ["package-linux-appimage.sh", "package-macos.sh"] {
        let fixture = Fixture::new("cross-compiled");
        fixture.write_cross_compiled_binary("preview", "0.1.0", "41", KEY_A);
        let output = fixture.run_script(script, "0.2.0", "41", "preview", KEY_A);
        assert_rejected(output, "does not match package version");

        let fixture = Fixture::new("cross-compiled-build");
        fixture.write_cross_compiled_binary("preview", "0.2.0", "41", KEY_A);
        let output = fixture.run_script(script, "0.2.0", "42", "preview", KEY_A);
        assert_rejected(output, "does not match package build");

        let fixture = Fixture::new("cross-compiled-key");
        fixture.write_cross_compiled_binary("preview", "0.2.0", "42", KEY_A);
        let output = fixture.run_script(script, "0.2.0", "42", "preview", KEY_B);
        assert_rejected(output, "does not match package update public key");
    }
}

#[test]
fn package_linux_script_accepts_matching_build_info_and_continues() {
    let fixture = Fixture::new("linux-match");
    fixture.write_runnable_binary("preview", "0.2.0", "42", "");
    let output = fixture.run_script("package-linux-appimage.sh", "0.2.0", "42", "preview", "");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("missing appimagetool"),
        "unexpected stderr: {}",
        stderr(&output)
    );
}

#[test]
fn bundle_sha256_script_matches_rust_digest() {
    let fixture = Fixture::new("bundle-hash");
    let app = fixture.root.join("LapCraft.app");
    fs::create_dir_all(app.join("Contents/Frameworks")).unwrap();
    fs::write(app.join("Contents/Info.plist"), b"plist").unwrap();
    fs::write(app.join("Contents/Frameworks/libavcodec.dylib"), b"codec").unwrap();
    std::os::unix::fs::symlink(
        "libavcodec.dylib",
        app.join("Contents/Frameworks/libavcodec.61.dylib"),
    )
    .unwrap();
    let output = Command::new("python3")
        .arg(repo_root().join("desktop/scripts/bundle-sha256.py"))
        .arg(&app)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let expected = lapcraft_platform::staged_bundle_sha256(&app)
        .unwrap()
        .sha256;
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), expected);
}
