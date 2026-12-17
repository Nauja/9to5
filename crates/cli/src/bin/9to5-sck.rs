//! `9to5-sck` — Schedule Compiler Kit CLI.
//!
//! Subcommands:
//! - `9to5-sck pack <schedule>` — compile into a `.9t5c` package
//!   (or a calendar PNG with `--png`)
//! - `9to5-sck format <schedule>` — format a `.9t5` schedule source in place
//! - `9to5-sck unpack <package>` — restore `.9t5` sources from a `.9t5c` / PNG
//!   (supports `http(s)` URLs)
//! - `9to5-sck info <input>` — print metadata from `.9t5` source, `.9t5c`, or PNG
//! - `9to5-sck version` / `9to5-sck -v` — print the crate version

use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};
#[cfg(feature = "sck")]
use nineto5_cli::cli::ConvertArgs;
#[cfg(feature = "sck")]
use nineto5_cli::cli::PackArgs;
use nineto5_cli::cli::{FormatArgs, InfoArgs, UnpackArgs};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(
    name = "9to5-sck",
    about = "9to5 Schedule Compiler Kit: pack and unpack .9t5c packages",
    disable_version_flag = true,
    arg_required_else_help = true
)]
struct Cli {
    /// Print version number and exit.
    #[arg(short = 'v', long = "version")]
    version: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print version number and exit.
    Version,
    /// Compile a schedule source into a `.9t5c` bytecode package or calendar PNG.
    #[cfg(feature = "sck")]
    Pack(PackArgs),
    /// Format a `.9t5` schedule source in place, or write it to another path.
    Format(FormatArgs),
    /// Convert `.b` / `.bf` Brainfuck or `.ook` Ook! source to one `.9t5` schedule.
    #[cfg(feature = "sck")]
    Convert(ConvertArgs),
    /// Restore schedule `.9t5` sources from a `.9t5c` or PNG package (local or URL).
    Unpack(UnpackArgs),
    /// Print calendar metadata from `.9t5` source, a `.9t5c` package, or PNG.
    Info(InfoArgs),
}

fn main() -> ExitCode {
    if let Err(err) = try_main() {
        eprintln!("Error: {err:#}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn print_version() {
    println!("{VERSION}");
}

fn try_main() -> Result<()> {
    let cli = Cli::parse();
    if cli.version {
        print_version();
        return Ok(());
    }
    match cli.command {
        Some(Command::Version) => {
            print_version();
            Ok(())
        }
        #[cfg(feature = "sck")]
        Some(Command::Pack(args)) => args.run(nineto5_host::compiler::builtin_syscall_mapping()),
        Some(Command::Format(args)) => args.run(),
        #[cfg(feature = "sck")]
        Some(Command::Convert(args)) => args.run(),
        Some(Command::Unpack(args)) => args.run(),
        Some(Command::Info(args)) => {
            args.run_with_compiler_setup(nineto5_host::compiler::builtin_syscall_mapping(), |_| {
                Ok(())
            })
        }
        None => unreachable!("clap requires a subcommand or -v/--version"),
    }
}
