use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use lapcraft_platform::SystemSecretStore;
use lapcraft_ui::BuildInfo;

const BUILD_CHANNEL_MARKER: &str = env!("LAPCRAFT_BUILD_CHANNEL_MARKER");

fn main() {
    let build = BuildInfo::current();
    let raw_args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if raw_args.len() == 1 && raw_args[0] == "--build-info" {
        println!("{}", BUILD_CHANNEL_MARKER);
        println!(
            "channel={} app_id={} version={} build={}",
            build.channel, build.app_id, build.version, build.build_number
        );
        return;
    }
    let secrets = Arc::new(SystemSecretStore::new(build.app_id));
    let launch_args = raw_args.into_iter().map(PathBuf::from).collect();
    if let Err(error) = lapcraft_ui::run_app(secrets, launch_args) {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
