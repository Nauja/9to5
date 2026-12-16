fn main() {
    if let Err(error) = nineto5_cli::lsp::run() {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
