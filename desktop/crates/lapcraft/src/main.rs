use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use lapcraft_platform::SystemSecretStore;
use lapcraft_ui::BuildInfo;

const BUILD_CHANNEL_MARKER: &str = env!("LAPCRAFT_BUILD_CHANNEL_MARKER");
const BUILD_INFO_RECORD: &str = env!("LAPCRAFT_BUILD_INFO_RECORD");

fn main() {
    let build = BuildInfo::current();
    let raw_args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if raw_args.len() == 1 && raw_args[0] == "--build-info" {
        println!("{BUILD_CHANNEL_MARKER}");
        println!("{BUILD_INFO_RECORD}");
        println!("channel={}", build.channel);
        println!("app_id={}", build.app_id);
        println!("version={}", build.version);
        println!("build={}", build.build_number);
        println!("public_key={}", build.public_key_b64);
        return;
    }
    let secrets = Arc::new(SystemSecretStore::new(build.app_id));
    let launch_args = raw_args.into_iter().map(PathBuf::from).collect();
    if let Err(error) = lapcraft_ui::run_app(secrets, launch_args) {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
