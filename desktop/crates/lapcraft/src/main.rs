use std::path::PathBuf;
use std::sync::Arc;

use lapcraft_platform::SystemSecretStore;

fn main() {
    let secrets = Arc::new(SystemSecretStore::new("io.github.jlai403.lapcraft.preview"));
    let launch_args = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if let Err(error) = lapcraft_ui::run_app(secrets, launch_args) {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
