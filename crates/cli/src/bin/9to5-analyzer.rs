fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [] => nineto5_cli::lsp::run(),
        [mode] if mode == "--debug-adapter" => nineto5_cli::debug_adapter::run(),
        _ => {
            eprintln!("Unknown 9to5-analyzer mode");
            std::process::exit(2);
        }
    };

    if let Err(error) = result {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
