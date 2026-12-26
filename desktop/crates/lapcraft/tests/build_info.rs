use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn output_lines() -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_lapcraft"))
        .arg("--build-info")
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn field(lines: &[String], key: &str) -> String {
    let prefix = format!("{key}=");
    lines
        .iter()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("missing {key} in build info: {lines:?}"))
        .to_owned()
}

fn workspace_package_version() -> String {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let manifest = fs::read_to_string(manifest).unwrap();
    let mut in_workspace_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_workspace_package = line == "[workspace.package]";
            continue;
        }
        if in_workspace_package
            && let Some(value) = line
                .strip_prefix("version = \"")
                .and_then(|value| value.strip_suffix('"'))
        {
            return value.to_owned();
        }
    }
    panic!("workspace package version not found");
}

#[test]
fn build_info_flag_reports_embedded_channel_marker() {
    let expected_channel = option_env!("LAPCRAFT_CHANNEL")
        .map(|value| match value.trim().to_ascii_lowercase().as_str() {
            "stable" => "stable".to_owned(),
            _ => "preview".to_owned(),
        })
        .unwrap_or_else(|| "preview".to_owned());
    let expected_version = env!("CARGO_PKG_VERSION");
    let expected_build = option_env!("LAPCRAFT_BUILD_NUMBER")
        .map(|value| value.trim().parse::<u64>().unwrap())
        .unwrap_or(0);
    let expected_key = option_env!("LAPCRAFT_UPDATE_PUBLIC_KEY")
        .map(str::trim)
        .unwrap_or("");
    let lines = output_lines();
    assert!(lines.contains(&format!("LAPCRAFT_BUILD_CHANNEL={expected_channel}")));
    assert_eq!(field(&lines, "channel"), expected_channel);
    assert_eq!(field(&lines, "version"), expected_version);
    assert_eq!(field(&lines, "build"), expected_build.to_string());
    assert_eq!(field(&lines, "public_key"), expected_key);
    let record = lines
        .iter()
        .find(|line| line.starts_with("LAPCRAFT_BUILD_INFO "))
        .expect("embedded build info record");
    assert_eq!(
        record,
        &format!(
            "LAPCRAFT_BUILD_INFO channel={expected_channel} version={expected_version} build={expected_build} public_key={expected_key} end"
        )
    );
}

#[test]
fn workspace_package_version_matches_runtime_build_info() {
    let expected = workspace_package_version();
    assert_eq!(expected, env!("CARGO_PKG_VERSION"));
    let lines = output_lines();
    assert_eq!(field(&lines, "version"), expected);
}
