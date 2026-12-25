use std::sync::Arc;

use lapcraft_platform::SystemSecretStore;

fn main() {
    let secrets = Arc::new(SystemSecretStore::new("io.github.jlai403.lapcraft.preview"));
    if let Err(error) = lapcraft_ui::run_app(secrets) {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
