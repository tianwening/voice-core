fn main() {
    if let Err(err) = voice_runtime::run_cli() {
        eprintln!("{err:#}");
        std::process::exit(1);
    }
}
