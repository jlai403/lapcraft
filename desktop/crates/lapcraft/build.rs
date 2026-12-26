fn main() {
    println!("cargo:rerun-if-env-changed=LAPCRAFT_CHANNEL");
    let channel = match std::env::var("LAPCRAFT_CHANNEL") {
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "preview" => "preview",
            "stable" => "stable",
            _ => panic!("LAPCRAFT_CHANNEL must be preview or stable, got {value}"),
        },
        Err(_) => "preview",
    };
    println!("cargo:rustc-env=LAPCRAFT_BUILD_CHANNEL_MARKER=LAPCRAFT_BUILD_CHANNEL={channel}");
}
