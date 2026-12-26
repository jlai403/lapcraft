fn main() {
    if let Err(error) = lapcraft_ui::run_app() {
        eprintln!("lapcraft failed: {error}");
        std::process::exit(1);
    }
}
