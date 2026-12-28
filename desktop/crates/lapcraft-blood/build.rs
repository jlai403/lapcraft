use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let blood_root = manifest.join("../../../blood");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = match (
        env::var("CARGO_CFG_TARGET_OS").as_deref(),
        env::var("CARGO_CFG_TARGET_ARCH").as_deref(),
    ) {
        (Ok(os), Ok(arch)) if os == "linux" && arch == "x86_64" => "linux-x64",
        (Ok(os), Ok(arch)) if os == "macos" && arch == "aarch64" => "macos-arm64",
        (os, arch) => panic!("lapcraft-blood does not support this target: {os:?} {arch:?}"),
    };
    let blood = env::var("BLOOD_BIN")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env::var("HOME").unwrap_or_default();
            let local = PathBuf::from(&home).join(".blood/bin/blood");
            if local.exists() {
                local
            } else {
                PathBuf::from("blood")
            }
        });
    let archive = out_dir.join("liblapcraft_telemetry.a");
    let status = Command::new(&blood)
        .current_dir(blood_root.join("telemetry"))
        .env("BLOOD_TOOLCHAIN_AUTO", "1")
        .args([
            "build",
            "lapcraft.telemetry.lc_tel_abi_version",
            "--emit",
            "staticlib",
            "--target",
            target,
            "-o",
        ])
        .arg(&archive)
        .status()
        .unwrap_or_else(|error| panic!("could not run Blood at {}: {error}", blood.display()));
    if !status.success() || !archive.exists() {
        panic!("blood build failed for lapcraft telemetry");
    }
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=lapcraft_telemetry");
    println!(
        "cargo:rerun-if-changed={}",
        blood_root.join("telemetry").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        blood_root.join("package.lock").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        blood_root.join("workspace.blood").display()
    );
    println!("cargo:rerun-if-env-changed=BLOOD_BIN");
}
