use std::process::Command;

#[test]
fn build_info_flag_reports_embedded_channel_marker() {
    let expected = std::env::var("LAPCRAFT_CHANNEL")
        .map(|value| match value.trim().to_ascii_lowercase().as_str() {
            "stable" => "stable".to_owned(),
            _ => "preview".to_owned(),
        })
        .unwrap_or_else(|_| "preview".to_owned());
    let output = Command::new(env!("CARGO_BIN_EXE_lapcraft"))
        .arg("--build-info")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(&format!("LAPCRAFT_BUILD_CHANNEL={expected}")));
    assert!(stdout.contains(&format!("channel={expected}")));
    assert!(stdout.contains(&format!("version={}", env!("CARGO_PKG_VERSION"))));
}
