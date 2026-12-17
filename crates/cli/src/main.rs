use anyhow::{bail, Context, Result};
#[cfg(feature = "clap")]
use clap::{Parser, Subcommand};
#[cfg(feature = "sck")]
use nineto5_cli::cli::{ConvertArgs, FormatArgs, InfoArgs, PackArgs, UnpackArgs};
#[cfg(feature = "sck")]
use nineto5_cli::compiler::builtin_syscall_mapping;
use nineto5_cli::syscall::{
    BuiltinSyscallHandlerBuilder, CliCustomTypeRegistry, NullGpioService, StdReadService,
    StdTimeService, StdoutWriter, WritePrintServiceBuilder,
};
use nineto5_cli::{format_source_slot, source_day_for_slot, stack_trace};
use nineto5_lang::{
    Calendar, CalendarType, Machine, MachineError, MachineOptions, MachineStatus, Memory, Package,
};
#[cfg(feature = "sck")]
use nineto5_sck::unpack_path;
#[cfg(feature = "sck")]
use nineto5_sck::{compile_packer_with_setup, packer_from_path_with_home};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
#[cfg(feature = "clap")]
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(feature = "clap")]
#[derive(Parser)]
#[command(
    name = "9to5",
    about = "Run 9to5 schedules",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct RuntimeFailure(String);

#[cfg(feature = "clap")]
#[derive(Subcommand)]
enum Command {
    /// Serve the VS Code Debug Adapter Protocol over standard input and output.
    #[cfg(feature = "sck")]
    DebugAdapter,
    /// Run a schedule headlessly with stdin and stdout.
    Run {
        schedule: PathBuf,
        #[arg(long)]
        home_dir: Option<PathBuf>,
        /// Stop after this many instructions (0 means no limit).
        #[arg(long, default_value_t = 0)]
        max_steps: u64,
    },
    /// Open the terminal calendar editor and schedule runner.
    #[cfg(feature = "tui")]
    Open {
        schedule: PathBuf,
        #[arg(long)]
        home_dir: Option<PathBuf>,
        #[arg(long, default_value_t = nineto5_cli::tui::STEP_DELAY_DEFAULT_MS)]
        delay: u64,
    },
    /// Compile a source schedule into a `.9t5c` package or PNG calendar.
    #[cfg(feature = "sck")]
    Pack(PackArgs),
    /// Extract schedule sources from a `.9t5c` package or PNG calendar.
    #[cfg(feature = "sck")]
    Unpack(UnpackArgs),
    /// Display metadata for a schedule source, `.9t5c` package, or PNG calendar.
    #[cfg(feature = "sck")]
    Info(InfoArgs),
    /// Format a `.9t5` source schedule.
    #[cfg(feature = "sck")]
    Format(FormatArgs),
    /// Convert Brainfuck or Ook! source into a `.9t5` schedule.
    #[cfg(feature = "sck")]
    Convert(ConvertArgs),
}

fn load_calendar(schedule: &Path, home: Option<&Path>) -> Result<Package> {
    let extension = schedule
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("9t5c") {
        let bytes = std::fs::read(schedule)
            .with_context(|| format!("reading {}", schedule.display()))?;
        return Package::from_bytes(&bytes)
            .with_context(|| format!("loading {}", schedule.display()));
    }
    if extension.eq_ignore_ascii_case("png") {
        #[cfg(feature = "sck")]
        return unpack_path(
            schedule
                .to_str()
                .with_context(|| format!("path is not valid UTF-8: {}", schedule.display()))?,
        )
        .with_context(|| format!("loading {}", schedule.display()));
        #[cfg(not(feature = "sck"))]
        bail!("PNG calendars require the `sck` feature");
    }

    #[cfg(feature = "sck")]
    {
        let packer = packer_from_path_with_home(schedule, home)
            .with_context(|| format!("opening {}", schedule.display()))?;
        compile_packer_with_setup(
            packer,
            true,
            true,
            builtin_syscall_mapping(),
            nineto5_cli::compiler::configure_compiler,
        )
        .with_context(|| format!("compiling {}", schedule.display()))
    }
    #[cfg(not(feature = "sck"))]
    {
        let _ = home;
        bail!(
            "unsupported input {}: without the `sck` feature, nineto5-cli accepts only .9t5c or .png calendars",
            schedule.display()
        )
    }
}

fn run(schedule: &Path, home: Option<&Path>, max_steps: u64) -> Result<()> {
    let package = load_calendar(schedule, home)?;
    let mut machine = Machine::from_bytecode_calendar(package.clone(), MachineOptions);
    let print_service = WritePrintServiceBuilder::default()
        .writer(StdoutWriter)
        .custom_type_registry(CliCustomTypeRegistry)
        .source_map(Some(package.source_map.clone()))
        .build()
        .expect("CLI print service has a writer and source map");
    let handler = BuiltinSyscallHandlerBuilder::default()
        .print_service(print_service)
        .read_service(StdReadService::default())
        .gpio_service(NullGpioService)
        .time_service(StdTimeService)
        .build()
        .expect("CLI syscall handler has all required services");

    let mut steps_left = (max_steps != 0).then_some(max_steps);
    loop {
        if matches!(machine.status, MachineStatus::DispatchRequired(_)) {
            let MachineStatus::DispatchRequired(id) = machine.status else {
                unreachable!()
            };
            let result = handler.dispatch(id, &mut machine);
            let _ = machine.complete_pending_syscall(id, result);
            continue;
        }
        if machine.status == MachineStatus::TaskRootReturnRequired {
            let _ = machine.complete_task_root_return(false);
            continue;
        }
        match steps_left {
            Some(0) => bail!("exceeded --max-steps={max_steps}"),
            Some(remaining) => {
                let before = machine.steps;
                machine.run_bounded(remaining);
                steps_left = Some(remaining.saturating_sub(machine.steps.saturating_sub(before)));
            }
            None => machine.run(),
        }
        match machine.status {
            MachineStatus::DispatchRequired(_) => {
                let MachineStatus::DispatchRequired(id) = machine.status else {
                    unreachable!()
                };
                let result = handler.dispatch(id, &mut machine);
                let _ = machine.complete_pending_syscall(id, result);
            }
            MachineStatus::TaskRootReturnRequired => {
                let _ = machine.complete_task_root_return(false);
            }
            MachineStatus::Halted | MachineStatus::Paused | MachineStatus::WaitingForInput => {
                return Ok(());
            }
            MachineStatus::Error(error) => {
                let message = runtime_error_message(error, &package);
                let mut report = String::from("Traceback (most recent call last):");
                for (slot, instruction) in stack_trace(&machine, &package.source_map) {
                    let location =
                        format_source_slot(source_day_for_slot(&package.source_map, slot), slot.1);
                    report.push_str(&format!("\n  at {location}"));
                    if let Some(instruction) = instruction {
                        report.push_str(": ");
                        report.push_str(&instruction);
                    }
                }
                return Err(RuntimeFailure(format!("{report}\n\nError: {message}")).into());
            }
            MachineStatus::Running if machine.blocked => machine.blocked = false,
            MachineStatus::Running => {}
        }
    }
}

fn runtime_error_message(error: MachineError, package: &Package) -> String {
    if let MachineError::UnshelveAsTypeTooLargeForStack { type_index } = error {
        let name = nineto5_lang::CalendarTypeIndex::try_from(type_index)
            .map(|index| calendar_type_name(package, index, 0))
            .unwrap_or_else(|_| format!("type#{type_index}"));
        return format!(
            "{} is too large for the available stack in unshelve as",
            name
        );
    }
    let mut message = String::new();
    let _ = nineto5_lang::write_machine_error_with(&mut message, error, |output, descriptor| {
        let index = package
            .types()
            .iter()
            .position(|kind| *kind == descriptor)
            .and_then(|index| nineto5_lang::CalendarTypeIndex::try_from(index).ok());
        match index {
            Some(index) => output.write_str(&calendar_type_name(package, index, 0)),
            None => write!(output, "{descriptor:?}"),
        }
    });
    message
}

fn calendar_type_name(
    package: &Package,
    index: nineto5_lang::CalendarTypeIndex,
    depth: u8,
) -> String {
    if depth >= 8 {
        return format!("type#{index}");
    }
    let types = package.types();
    let Some(kind) = types.get(usize::from(index)).copied() else {
        return format!("type#{index}");
    };
    match kind.tag() {
        nineto5_lang::types::CalendarTypeTag::Label => "label".into(),
        nineto5_lang::types::CalendarTypeTag::Bool => "bool".into(),
        nineto5_lang::types::CalendarTypeTag::Char => "char".into(),
        nineto5_lang::types::CalendarTypeTag::U7 => "U7".into(),
        nineto5_lang::types::CalendarTypeTag::I7 => "I7".into(),
        nineto5_lang::types::CalendarTypeTag::U14 => "U14".into(),
        nineto5_lang::types::CalendarTypeTag::I14 => "I14".into(),
        nineto5_lang::types::CalendarTypeTag::F14 => "f14".into(),
        nineto5_lang::types::CalendarTypeTag::Type => "type".into(),
        nineto5_lang::types::CalendarTypeTag::Pointer => format!(
            "{}*",
            calendar_type_name(
                package,
                kind.pointer_target().unwrap_or_default(),
                depth + 1
            )
        ),
        nineto5_lang::types::CalendarTypeTag::Array => {
            let element = kind.array_element().unwrap_or_default();
            let span = package
                .get_type(index)
                .map(|kind| kind.value_span())
                .unwrap_or(0);
            let stride = package
                .get_type(element)
                .map(|kind| kind.value_span())
                .unwrap_or(0)
                .max(1);
            format!(
                "{}[{}]",
                calendar_type_name(package, element, depth + 1),
                span / stride
            )
        }
        _ if kind.is_record() => package
            .source_map
            .record_types
            .iter()
            .find(|record| record.type_index == Some(index))
            .map(|record| record.name.clone())
            .unwrap_or_else(|| format!("record#{index}")),
        _ => format!("type#{index}"),
    }
}

#[cfg(feature = "clap")]
fn try_main() -> Result<()> {
    match Cli::parse().command {
        #[cfg(feature = "sck")]
        Command::DebugAdapter => nineto5_cli::debug_adapter::run(),
        Command::Run {
            schedule,
            home_dir,
            max_steps,
        } => run(&schedule, home_dir.as_deref(), max_steps),
        #[cfg(feature = "tui")]
        Command::Open {
            schedule,
            home_dir,
            delay,
        } => {
            if let Some(home) = home_dir {
                std::env::set_var("NINETO5_HOME", home);
            }
            nineto5_cli::tui::open(&schedule, delay)
        }
        #[cfg(feature = "sck")]
        Command::Pack(args) => args.run(builtin_syscall_mapping()),
        #[cfg(feature = "sck")]
        Command::Unpack(args) => args.run(),
        #[cfg(feature = "sck")]
        Command::Info(args) => args.run_with_compiler_setup(builtin_syscall_mapping(), |_| Ok(())),
        #[cfg(feature = "sck")]
        Command::Format(args) => args.run(),
        #[cfg(feature = "sck")]
        Command::Convert(args) => args.run(),
    }
}

#[cfg(not(feature = "clap"))]
fn try_main() -> Result<()> {
    let mut args = std::env::args_os();
    let _binary = args.next();
    let Some(schedule) = args.next() else {
        bail!("usage: 9to5 <program.9t5c>");
    };
    if args.next().is_some() {
        bail!("usage: 9to5 <program.9t5c>");
    }
    let schedule_path = Path::new(&schedule);
    if !schedule_path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("9t5c"))
    {
        bail!("the slim runner accepts only a .9t5c program path");
    }
    run(schedule_path, None, 0)
}

fn main() -> ExitCode {
    if let Err(error) = try_main() {
        if let Some(failure) = error.downcast_ref::<RuntimeFailure>() {
            let _ = writeln!(io::stdout());
            let _ = io::stdout().flush();
            eprintln!("{failure}");
        } else {
            eprintln!("Error: {error:#}");
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_errors_include_readable_type_names() {
        let package = Package::default();
        let mut package = package;
        let descriptor = nineto5_lang::CalendarTypeDescriptor::Record(
            nineto5_lang::CalendarRecordType::Generic,
            0,
        );
        package.set_type(9, descriptor).unwrap();
        package
            .source_map
            .record_types
            .push(nineto5_lang::RecordType {
                name: "Point".into(),
                type_index: Some(9),
                schedule: "main".into(),
                host_tag: None,
                fields: Vec::new(),
                span: 2,
            });
        assert_eq!(
            runtime_error_message(
                MachineError::UnshelveAsTypeTooLargeForStack { type_index: 9 },
                &package
            ),
            "Point is too large for the available stack in unshelve as"
        );
    }
}
