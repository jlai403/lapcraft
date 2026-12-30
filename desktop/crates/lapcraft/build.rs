use std::env;

fn main() {
    for key in [
        "LAPCRAFT_CHANNEL",
        "LAPCRAFT_BUILD_NUMBER",
        "LAPCRAFT_UPDATE_PUBLIC_KEY",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let channel = match env::var("LAPCRAFT_CHANNEL") {
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "preview" => "preview",
            "stable" => "stable",
            _ => panic!("LAPCRAFT_CHANNEL must be preview or stable, got {value}"),
        },
        Err(_) => "preview",
    };
    let build = match env::var("LAPCRAFT_BUILD_NUMBER") {
        Ok(value) => value.trim().parse::<u64>().unwrap_or_else(|_| {
            panic!("LAPCRAFT_BUILD_NUMBER must be an unsigned integer, got {value}")
        }),
        Err(_) => 0,
    };
    let public_key = env::var("LAPCRAFT_UPDATE_PUBLIC_KEY")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let version = env!("CARGO_PKG_VERSION");
    println!("cargo:rustc-env=LAPCRAFT_BUILD_CHANNEL_MARKER=LAPCRAFT_BUILD_CHANNEL={channel}");
    println!(
        "cargo:rustc-env=LAPCRAFT_BUILD_INFO_RECORD=LAPCRAFT_BUILD_INFO channel={channel} version={version} build={build} public_key={public_key} end"
    );
}
