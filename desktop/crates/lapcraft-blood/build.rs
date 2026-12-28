use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn build_staticlib(
    blood: &Path,
    blood_root: &Path,
    package: &str,
    entry: &str,
    target: &str,
    archive: &Path,
    rt_prefix: &str,
) {
    let status = Command::new(blood)
        .current_dir(blood_root.join(package))
        .env("BLOOD_TOOLCHAIN_AUTO", "1")
        .args([
            "build",
            entry,
            "--emit",
            "staticlib",
            "--target",
            target,
            "--rt-prefix",
            rt_prefix,
            "-o",
        ])
        .arg(archive)
        .status()
        .unwrap_or_else(|error| panic!("could not run Blood at {}: {error}", blood.display()));
    if !status.success() || !archive.exists() {
        panic!("blood build failed for lapcraft {package}");
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let blood_root = manifest.join("../../../blood");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = match (
        env::var("CARGO_CFG_TARGET_OS").as_deref(),
        env::var("CARGO_CFG_TARGET_ARCH").as_deref(),
    ) {
        (Ok(os), Ok(arch)) if os == "linux" && arch == "x86_64" => "linux-x64",
        _ => {
            println!("cargo:rerun-if-changed=build.rs");
            return;
        }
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
    let telemetry_archive = out_dir.join("liblapcraft_telemetry.a");
    build_staticlib(
        &blood,
        &blood_root,
        "telemetry",
        "lapcraft.telemetry.lc_tel_abi_version",
        target,
        &telemetry_archive,
        "lapcraft_telemetry",
    );
    let hud_archive = out_dir.join("liblapcraft_hud.a");
    build_staticlib(
        &blood,
        &blood_root,
        "hud",
        "lapcraft.hud.lc_hud_abi_version",
        target,
        &hud_archive,
        "lapcraft_hud",
    );
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=lapcraft_telemetry");
    println!("cargo:rustc-link-lib=static=lapcraft_hud");
    println!(
        "cargo:rerun-if-changed={}",
        blood_root.join("telemetry").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        blood_root.join("hud").display()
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
