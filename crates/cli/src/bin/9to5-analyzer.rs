#[path = "../lsp.rs"]
mod lsp;

fn main() {
    if let Err(error) = lsp::run() {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
