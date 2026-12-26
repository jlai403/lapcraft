use std::path::PathBuf;
use std::sync::Arc;

use lapcraft_platform::SystemSecretStore;
use lapcraft_ui::BuildInfo;

fn main() {
    let build = BuildInfo::current();
    let secrets = Arc::new(SystemSecretStore::new(build.app_id));
    let launch_args = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if let Err(error) = lapcraft_ui::run_app(secrets, launch_args) {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
