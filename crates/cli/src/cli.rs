//! Shared clap commands for the `9to5-sck` binary (and the desktop `9to5` CLI).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Args;
use nineto5_core::{u14, working_hour_at, U14_MAX};
use nineto5_lang::bytecode::{
    decode_branch_expression, decode_record_path_step, decode_record_path_type, BranchExpression,
    Bytecode, ImmediateArgKind, RecordPathStep,
};
use nineto5_lang::types::CalendarTypeTag;
use nineto5_lang::{
    Calendar, CalendarType, CalendarTypeDescriptor, Memory, MemoryType, Numeric, Package,
    BITS_PER_DAY,
};

#[cfg(feature = "sck")]
use nineto5_sck::BfPacker;
use nineto5_sck::{unpack_path, unpacker_from_path};
#[cfg(feature = "sck")]
use nineto5_sck::{write_pack_with_setup, PackOptions};
#[cfg(feature = "sck")]
use nineto5_sck::{Compiler, SyscallMapping};

/// Section limits for displaying a dynamically compiled calendar against a
/// selected fixed profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarLimits {
    pub rom_words: usize,
    pub type_slots: usize,
    pub label_slots: usize,
    pub program_words: usize,
    pub program_start_words: usize,
    pub ram_bytes: usize,
}

impl CalendarLimits {
    pub fn for_type(calendar_type: MemoryType) -> Self {
        Self {
            rom_words: calendar_type.memory_words(),
            type_slots: calendar_type.type_capacity(),
            label_slots: calendar_type.label_capacity(),
            program_words: calendar_type.program_capacity(),
            program_start_words: calendar_type.program_start(),
            ram_bytes: calendar_type.ram_capacity(),
        }
    }
}

/// `pack` — compile a schedule into a `.9t5c` package or calendar PNG.
#[cfg(feature = "sck")]
#[derive(Debug, Args)]
pub struct PackArgs {
    /// Path to source to pack, or a `.9t5c` package when `--png` is used.
    pub schedule: PathBuf,

    /// Home directory for schedule lookup (`{home}/schedules`).
    ///
    /// Passed to the compiler; does not mutate `$NINETO5_HOME`.
    #[arg(long)]
    pub home_dir: Option<PathBuf>,

    /// Output path. Defaults to `<stem>.9t5c` or `<stem>.png`.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Omit per-slot source metadata from the packaged calendar.
    #[arg(long)]
    pub no_source_map: bool,

    /// Omit full schedule source text from the packaged calendar.
    #[arg(long)]
    pub no_source: bool,

    /// Add source-level syscall names and numeric IDs. Repeat this option or
    /// pass a comma-separated list, for example `--syscall log=4` or
    /// `--syscall "log=4,trace=5"`.
    #[arg(long = "syscall", value_name = "NAME=ID", value_delimiter = ',')]
    pub syscalls: Vec<String>,

    /// Write a calendar PNG of the entry schedule with the package embedded.
    #[cfg(feature = "sck")]
    #[arg(long)]
    pub png: bool,

    /// Render only the first month in the calendar PNG (keeps the embedded calendar complete).
    #[cfg(feature = "sck")]
    #[arg(long, requires = "png")]
    pub png_single_month: bool,
}

#[cfg(feature = "sck")]
impl PackArgs {
    /// Resolve the output path, pack using `syscalls`, and print `wrote …` on success.
    pub fn run(self, syscalls: SyscallMapping) -> Result<()> {
        self.run_with_compiler_setup(syscalls, |_| Ok(()))
    }

    /// Pack after allowing the embedding host to register global schedules
    /// and configure the compiler.
    pub fn run_with_compiler_setup(
        self,
        mut syscalls: SyscallMapping,
        setup: impl FnOnce(&mut Compiler) -> Result<()>,
    ) -> Result<()> {
        add_cli_syscalls(&mut syscalls, &self.syscalls)?;

        #[cfg(feature = "sck")]
        let want_png = self.png;
        #[cfg(not(feature = "sck"))]
        let want_png = false;

        let output = resolve_pack_output(&self.schedule, self.output, want_png);
        #[cfg(feature = "sck")]
        let png_single_month = self.png_single_month;
        #[cfg(not(feature = "sck"))]
        let png_single_month = false;
        let mut pack_options = PackOptions::builder()
            .include_source_map(!self.no_source_map)
            .include_source(!self.no_source)
            .as_png(want_png)
            .png_single_month(png_single_month)
            .syscalls(syscalls);
        if let Some(home_dir) = self.home_dir {
            pack_options = pack_options.home_dir(home_dir);
        }
        write_pack_with_setup(
            &self.schedule,
            &output,
            &pack_options.build()?,
            |compiler| {
                nineto5_host::compiler::configure_compiler(compiler)?;
                setup(compiler)
            },
        )?;
        eprintln!("wrote {}", output.display());
        let output_str = output
            .to_str()
            .with_context(|| format!("output path is not valid UTF-8: {}", output.display()))?;
        print_calendar_metadata_from_path(
            Path::new(output_str),
            false,
            LabelDumpOptions::default(),
            false,
            false,
            false,
            false,
            false,
        )?;
        Ok(())
    }
}

/// `format` — format a `.9t5` schedule source in place, or write it elsewhere.
#[derive(Debug, Args)]
pub struct FormatArgs {
    /// Path to a `.9t5` schedule source.
    pub schedule: PathBuf,

    /// Write the formatted source to this path instead of replacing the input.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

impl FormatArgs {
    /// Format a schedule source in place unless an output path is supplied.
    pub fn run(self) -> Result<()> {
        let source = fs::read_to_string(&self.schedule)
            .with_context(|| format!("reading {}", self.schedule.display()))?;
        let formatted = nineto5_ast::dump::format_schedule(&source).map_err(|error| {
            let location = match &error {
                nineto5_ast::dump::FormatError::Parse(
                    nineto5_ast::parser::ParseError::Chumsky(rich),
                ) => {
                    let start = rich.span().start.min(source.len());
                    let bytes = source.as_bytes();
                    let line = bytes[..start].iter().filter(|&&byte| byte == b'\n').count() + 1;
                    let line_start = bytes[..start]
                        .iter()
                        .rposition(|&byte| byte == b'\n')
                        .map_or(0, |index| index + 1);
                    let column = start - line_start + 1;
                    let text = source.lines().nth(line - 1).unwrap_or("").trim_end();
                    format!(" at line {line}, column {column}:\n  {text}")
                }
                _ => String::new(),
            };
            anyhow::anyhow!(
                "formatting {}{}: {error}",
                self.schedule.display(),
                location
            )
        })?;
        let output = self.output.as_deref().unwrap_or(&self.schedule);
        fs::write(output, formatted).with_context(|| format!("writing {}", output.display()))?;
        eprintln!("formatted {}", output.display());
        Ok(())
    }
}

#[cfg(feature = "sck")]
fn add_cli_syscalls(syscalls: &mut SyscallMapping, arguments: &[String]) -> Result<()> {
    let mut cli_syscalls = SyscallMapping::new();
    for argument in arguments {
        let (name, value) = argument
            .split_once('=')
            .with_context(|| format!("invalid --syscall value `{argument}`; expected NAME=ID"))?;
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            bail!("invalid --syscall value `{argument}`; syscall name cannot be empty");
        }
        let id = if let Some(hex) = value
            .strip_prefix("0x")
            .or_else(|| value.strip_prefix("0X"))
        {
            u16::from_str_radix(hex, 16).with_context(|| {
                format!("invalid syscall ID `{value}` in --syscall `{argument}`")
            })?
        } else {
            value.parse::<u16>().with_context(|| {
                format!("invalid syscall ID `{value}` in --syscall `{argument}`")
            })?
        };
        let id = u16::try_from(id)
            .ok()
            .filter(|id| *id <= U14_MAX)
            .ok_or_else(|| {
                anyhow::anyhow!("syscall ID {id} in --syscall `{argument}` exceeds {U14_MAX}")
            })?;
        if cli_syscalls.insert(name.to_owned(), id).is_some() {
            bail!("syscall `{name}` is specified more than once with --syscall");
        }
    }
    for (name, definition) in cli_syscalls.drain() {
        if syscalls.contains_key(&name) {
            bail!("syscall `{name}` is already present in the supplied syscall mapping");
        }
        syscalls.insert(name, definition.id);
    }
    Ok(())
}

/// `convert` — translate Brainfuck or Ook! source to a single `.9t5` schedule.
#[cfg(feature = "sck")]
#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Path to a `.b` / `.bf` Brainfuck source or `.ook` Ook! source.
    pub input: PathBuf,

    /// Output 9to5 source path. Defaults to `<input-stem>.9t5`.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[cfg(feature = "sck")]
impl ConvertArgs {
    /// Convert the source to one 9to5 schedule and write it to disk.
    pub fn run(self) -> Result<()> {
        let output = self.output.unwrap_or_else(|| {
            let mut path = self.input.clone();
            path.set_extension("9t5");
            path
        });
        let source = match self
            .input
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "b" | "bf" | "ook" => BfPacker::from_path(&self.input, None)
                .with_context(|| format!("converting {}", self.input.display()))?
                .source()
                .to_string(),
            _ => bail!("unsupported source extension for {}", self.input.display()),
        };
        fs::write(&output, source).with_context(|| format!("writing {}", output.display()))?;
        eprintln!("wrote {}", output.display());
        Ok(())
    }
}

#[cfg(feature = "sck")]
fn resolve_pack_output(schedule_path: &Path, output: Option<PathBuf>, png: bool) -> PathBuf {
    output.unwrap_or_else(|| {
        let stem = schedule_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "schedule".into());
        let ext = if png { "png" } else { "9t5c" };
        let file_name = if ext.is_empty() {
            stem
        } else {
            format!("{stem}.{ext}")
        };
        schedule_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(file_name)
    })
}

/// `unpack` — write schedule `.9t5` sources from a `.9t5c` / PNG package.
///
/// Packages retain authored sources so they can be extracted here.
#[derive(Debug, Args)]
pub struct UnpackArgs {
    /// Local `.9t5c` / `.png`, or an `http(s)` URL to a package.
    pub input: String,

    /// Output directory. Defaults to `<stem>` next to a local file, or `./<stem>` for a URL.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

impl UnpackArgs {
    /// Extract the calendar via [`nineto5_sck::unpack_path`], write sources, print the output dir.
    pub fn run(self) -> Result<()> {
        let package =
            unpack_path(&self.input).with_context(|| format!("unpacking {}", self.input.trim()))?;
        let output = resolve_unpack_output(&self.input, self.output);
        write_calendar_sources(&package, &output)?;
        eprintln!("unpacked into {}", output.display());
        Ok(())
    }
}

pub fn resolve_unpack_output(input: &str, output: Option<PathBuf>) -> PathBuf {
    if let Some(output) = output {
        return output;
    }

    let stem = input_stem(input);
    let output = if is_url(input) {
        PathBuf::from(&stem)
    } else {
        Path::new(input)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(&stem)
    };

    if output.is_file() {
        output.with_file_name(format!("{stem}-unpacked"))
    } else {
        output
    }
}

fn input_stem(input: &str) -> String {
    let path_part = input.split(['?', '#']).next().unwrap_or(input);
    Path::new(path_part)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "package".into())
}

fn is_url(input: &str) -> bool {
    let t = input.trim();
    t.starts_with("http://") || t.starts_with("https://")
}

pub fn write_calendar_sources(package: &Package, out_dir: &Path) -> Result<()> {
    fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;

    let entry = usize::try_from(package.source_map.entry).unwrap_or(usize::MAX);
    for (index, schedule) in package.source_map.schedules.iter().enumerate() {
        let Some(source) = schedule.source.as_deref() else {
            continue;
        };
        if index == entry {
            let path = out_dir.join("schedule.9t5");
            fs::write(&path, source).with_context(|| format!("writing {}", path.display()))?;
        } else {
            let key = schedule.header.name.as_deref().unwrap_or("schedule");
            validate_schedule_rel_path(key)?;
            let path = out_dir.join("schedules").join(format!("{key}.9t5"));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            fs::write(&path, source).with_context(|| format!("writing {}", path.display()))?;
        }
    }

    Ok(())
}

/// `info` — print metadata for source schedules, a `.9t5c` package, or calendar PNG.
#[derive(Debug, Args)]
pub struct InfoArgs {
    /// Local `.9t5`, `.b` / `.bf`, `.ook`, `.9t5c` / `.png`, or a package URL.
    pub input: String,

    /// Include details for each schedule.
    #[arg(long)]
    pub schedules: bool,

    /// Display the ROM subsection, including types, labels, program, and metadata.
    #[arg(long)]
    pub rom: bool,

    /// List labels in the RAM address range.
    #[arg(long)]
    pub ram: bool,

    /// Include the program, types, labels, ROM, RAM, metadata, and events.
    #[arg(long)]
    pub full: bool,

    /// List compiled opcodes.
    #[arg(long)]
    pub program: bool,

    /// List the calendar type table.
    #[arg(long)]
    pub types: bool,

    /// List the label-to-day table.
    #[arg(long)]
    pub labels: bool,

    /// List the fixed calendar metadata fields.
    #[arg(long)]
    pub metadata: bool,

    /// Group the types and labels lists by schedule.
    #[arg(long)]
    pub group: bool,
}

impl InfoArgs {
    /// Compile source inputs when needed, then print entry and schedule metadata.
    pub fn run(self) -> Result<()> {
        self.run_with_compiler_setup(
            nineto5_host::compiler::builtin_syscall_mapping(),
            |_| Ok(()),
        )
    }

    /// Like [`Self::run`], while allowing an embedding host to register global
    /// schedules and configure source compilation.
    pub fn run_with_compiler_setup(
        self,
        syscalls: SyscallMapping,
        setup: impl FnOnce(&mut Compiler) -> Result<()>,
    ) -> Result<()> {
        let full = self.full;
        let program = full || self.program || self.rom;
        let types = full || self.types || self.rom;
        let labels_table = full || self.labels || self.rom;
        let metadata = full || self.metadata || self.rom;
        let group = full || self.group;
        let labels = LabelDumpOptions {
            rom: full || self.rom || self.program,
            ram: full || self.ram,
            events: full,
        };
        let input = self.input.trim();
        let path = Path::new(input);
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(extension.as_str(), "9t5" | "b" | "bf" | "ook") {
            let packer = nineto5_sck::packer_from_path(path)
                .with_context(|| format!("opening {}", path.display()))?;
            let compile_options = nineto5_sck::CompileOptions {
                syscalls,
                ..nineto5_sck::CompileOptions::default()
            };
            let package =
                nineto5_sck::compile_packer_with_setup(packer, &compile_options, |compiler| {
                    nineto5_host::compiler::configure_compiler(compiler)?;
                    setup(compiler)
                })
                .with_context(|| format!("compiling {}", path.display()))?;
            print_calendar_metadata_with_labels(
                &package,
                self.schedules,
                labels,
                program,
                types,
                labels_table,
                group,
                metadata,
                match package
                    .source_map
                    .schedules
                    .get(usize::try_from(package.source_map.entry).unwrap_or(usize::MAX))
                    .and_then(|schedule| schedule.header.calendar_type)
                {
                    Some(nineto5_lang::MemoryType::Vec) => None,
                    Some(calendar_type)
                        if package.calendar_type == nineto5_lang::MemoryType::Vec =>
                    {
                        Some(CalendarLimits::for_type(calendar_type))
                    }
                    Some(_) => None,
                    None if package.calendar_type == nineto5_lang::MemoryType::Vec => Some(
                        CalendarLimits::for_type(nineto5_lang::MemoryType::Calendar32k),
                    ),
                    None => None,
                },
            );
            if package.calendar_type == nineto5_lang::MemoryType::Vec {
                if let Some(calendar_type) = package
                    .source_map
                    .schedules
                    .get(usize::try_from(package.source_map.entry).unwrap_or(usize::MAX))
                    .and_then(|schedule| schedule.header.calendar_type)
                    .filter(|calendar_type| *calendar_type != nineto5_lang::MemoryType::Vec)
                {
                    println!();
                    bail!(
                        "selected calendar type {} cannot fit this image; memory usage is shown above",
                        calendar_type.name()
                    );
                }
            }
            Ok(())
        } else {
            print_calendar_metadata_from_path(
                path,
                self.schedules,
                labels,
                program,
                types,
                labels_table,
                group,
                metadata,
            )
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LabelDumpOptions {
    rom: bool,
    ram: bool,
    events: bool,
}

impl LabelDumpOptions {
    fn any_group(self) -> bool {
        self.rom || self.ram
    }

    fn includes(self, group: LabelGroup) -> bool {
        match group {
            LabelGroup::Rom => self.rom,
            LabelGroup::Ram => self.ram,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelGroup {
    Rom,
    Ram,
}

fn print_calendar_metadata_from_path(
    path: &Path,
    include_schedules: bool,
    labels: LabelDumpOptions,
    include_program: bool,
    include_types: bool,
    include_label_table: bool,
    group_by_schedule: bool,
    include_metadata: bool,
) -> Result<()> {
    let input = path
        .to_str()
        .with_context(|| format!("path is not valid UTF-8: {}", path.display()))?;
    let mut unpacker = unpacker_from_path(input).with_context(|| format!("opening {input}"))?;
    let calendar = unpacker
        .unpack()
        .with_context(|| format!("unpacking {input}"))?;
    print_calendar_metadata_with_labels(
        &calendar,
        include_schedules,
        labels,
        include_program,
        include_types,
        include_label_table,
        group_by_schedule,
        include_metadata,
        None,
    );
    Ok(())
}

pub fn print_calendar_metadata(package: &Package, include_schedules: bool) {
    print_calendar_metadata_with_labels(
        package,
        include_schedules,
        LabelDumpOptions::default(),
        false,
        false,
        false,
        false,
        false,
        None,
    );
}

fn print_calendar_metadata_with_labels(
    package: &Package,
    include_schedules: bool,
    labels: LabelDumpOptions,
    include_program: bool,
    include_types: bool,
    include_label_table: bool,
    group_by_schedule: bool,
    include_metadata: bool,
    limits: Option<CalendarLimits>,
) {
    let color = std::io::stdout().is_terminal();
    let schedule = &package.source_map.schedules
        [usize::try_from(package.source_map.entry).unwrap_or(usize::MAX)];
    let name = schedule.header.name.as_deref().unwrap_or("schedule");
    print_info_field("Name:", name, color);
    if let Some(mode) = schedule
        .header
        .extra
        .get("mode")
        .and_then(nineto5_lang::ScheduleHeaderValue::as_str)
    {
        print_info_field("Mode:", mode, color);
    }
    let schedule_sizes = schedule_memory_sizes_bytes(package);
    let program_words = usize::from(package.source_map.program_size);
    let rom_capacity_words = limits.map_or(package.memory_words(), |limit| limit.rom_words);
    let program_capacity_words =
        limits.map_or(package.program_capacity(), |limit| limit.program_words);
    let rom_used_words = limits.map_or_else(
        || calendar_used_words(package),
        |limit| {
            limit
                .program_start_words
                .saturating_add(program_words)
                .saturating_add(nineto5_lang::calendar::CalendarMetadata::WORD_COUNT)
        },
    );
    let calendar_used_rom_bytes = rom_used_words.saturating_mul(2);
    let calendar_used_ram_bytes =
        calendar_used_ram_bytes(package).saturating_add(if limits.is_some() { 3 } else { 0 });
    let ram_capacity_bytes = limits.map_or(package.ram.len(), |limit| limit.ram_bytes);
    let calendar_used_bytes = calendar_used_rom_bytes.saturating_add(calendar_used_ram_bytes);
    let calendar_capacity_bytes = rom_capacity_words
        .saturating_mul(2)
        .saturating_add(ram_capacity_bytes);
    let calendar_used_percent = if calendar_capacity_bytes == 0 {
        0.0
    } else {
        calendar_used_bytes as f64 / calendar_capacity_bytes as f64 * 100.0
    };
    let total_labels = package.source_map.label_count();
    let label_capacity = limits.map_or(package.label_capacity(), |limit| limit.label_slots);
    let total_label_percent = total_labels as f64 / label_capacity as f64 * 100.0;
    print_limited_info_field(
        "Memory:",
        &format!(
            "{calendar_used_bytes} / {calendar_capacity_bytes} B ({calendar_used_percent:.2}%)"
        ),
        color,
        limits.is_some() && calendar_used_bytes > calendar_capacity_bytes,
    );
    let rom_percent = if rom_capacity_words == 0 {
        0.0
    } else {
        rom_used_words as f64 / rom_capacity_words as f64 * 100.0
    };
    print_limited_info_field(
        "ROM:",
        &format!("{rom_used_words} / {rom_capacity_words} W ({rom_percent:.2}%)"),
        color,
        limits.is_some()
            && (rom_used_words > rom_capacity_words || program_words > program_capacity_words),
    );
    let total_types = usize::try_from(package.source_map.type_count).unwrap_or(usize::MAX);
    let type_capacity = limits.map_or(package.type_capacity(), |limit| limit.type_slots);
    let total_type_percent = total_types as f64 / type_capacity as f64 * 100.0;
    print_limited_info_field(
        "Types:",
        &format!("{total_types} / {type_capacity} ({total_type_percent:.2}%)"),
        color,
        limits.is_some() && total_types > type_capacity,
    );
    print_limited_info_field(
        "Labels:",
        &format!(
            "{total_labels} / {} ({total_label_percent:.2}%)",
            label_capacity
        ),
        color,
        limits.is_some() && total_labels > label_capacity,
    );
    let program_percent = if program_capacity_words == 0 {
        0.0
    } else {
        program_words as f64 / program_capacity_words as f64 * 100.0
    };
    print_limited_info_field(
        "Program:",
        &format!("{program_words} / {program_capacity_words} W ({program_percent:.2}%)"),
        color,
        limits.is_some() && program_words > program_capacity_words,
    );
    let ram_percent = if ram_capacity_bytes == 0 {
        0.0
    } else {
        calendar_used_ram_bytes as f64 / ram_capacity_bytes as f64 * 100.0
    };
    print_limited_info_field(
        "RAM:",
        &format!("{calendar_used_ram_bytes} / {ram_capacity_bytes} B ({ram_percent:.2}%)"),
        color,
        limits.is_some() && calendar_used_ram_bytes > ram_capacity_bytes,
    );
    println!("{}", info_paint("Schedules:", "1;36", color));
    for (index, schedule) in package.source_map.schedules.iter().enumerate() {
        let key = schedule.header.name.as_deref().unwrap_or("?");
        let branch = if index + 1 == package.source_map.schedules.len() {
            "└──"
        } else {
            "├──"
        };
        let child_prefix = if index + 1 == package.source_map.schedules.len() {
            "    "
        } else {
            "│   "
        };
        println!(
            "{} {}",
            info_paint(branch, "90", color),
            info_paint(key, "1;32", color)
        );
        let version = schedule.header.version.as_deref().or_else(|| {
            match schedule.header.extra.get("version") {
                Some(nineto5_lang::ScheduleHeaderValue::String(value)) => Some(value.as_str()),
                _ => None,
            }
        });
        if let Some(version) = version {
            print_info_tree_field(child_prefix, "├──", "Version:", version, color);
        }
        print_info_tree_field(
            child_prefix,
            "├──",
            "Start:",
            &schedule_first_instruction(package, index)
                .map(|address| format!("0x{address:04X}"))
                .unwrap_or_else(|| "—".to_owned()),
            color,
        );
        let schedule_size_bytes = schedule_sizes.get(index).copied().unwrap_or(0);
        let schedule_size_percent = if calendar_used_rom_bytes > 0 {
            schedule_size_bytes as f64 / calendar_used_rom_bytes as f64 * 100.0
        } else {
            0.0
        };
        print_info_tree_field(
            child_prefix,
            if include_schedules {
                "├──"
            } else {
                "└──"
            },
            "Memory:",
            &format!(
                "{schedule_size_bytes} / {calendar_used_rom_bytes} B ({schedule_size_percent:.2}%)"
            ),
            color,
        );
        if !include_schedules {
            continue;
        }
        let label_count = package
            .source_map
            .label_indices()
            .filter(|label_index| {
                package
                    .source_map
                    .labels
                    .get(label_index)
                    .is_some_and(|label| {
                        usize::try_from(label.schedule).unwrap_or(usize::MAX) == index
                            && !label.global
                    })
            })
            .count();
        let label_percent = if total_labels > 0 {
            label_count as f64 / total_labels as f64 * 100.0
        } else {
            0.0
        };
        print_info_tree_field(
            child_prefix,
            if schedule
                .header
                .author
                .as_deref()
                .is_some_and(|s| !s.is_empty())
                || schedule
                    .header
                    .blurb
                    .as_deref()
                    .is_some_and(|s| !s.is_empty())
            {
                "├──"
            } else {
                "└──"
            },
            "Labels:",
            &format!("{label_count} ({label_percent:.2}%)"),
            color,
        );
        if let Some(author) = schedule.header.author.as_deref().filter(|s| !s.is_empty()) {
            print_info_tree_field(
                child_prefix,
                if schedule
                    .header
                    .blurb
                    .as_deref()
                    .is_some_and(|s| !s.is_empty())
                {
                    "├──"
                } else {
                    "└──"
                },
                "Author:",
                author,
                color,
            );
        }
        if let Some(blurb) = schedule.header.blurb.as_deref().filter(|s| !s.is_empty()) {
            print_info_tree_field(child_prefix, "└──", "Blurb:", blurb, color);
        }
    }

    if include_program
        || include_types
        || include_label_table
        || labels.any_group()
        || labels.events
        || include_metadata
    {
        print_program(
            package,
            color,
            include_program,
            labels,
            include_types,
            include_label_table,
            group_by_schedule,
            include_metadata,
            limits,
        );
    }
}

fn print_program(
    package: &Package,
    color: bool,
    include_program: bool,
    label_dump: LabelDumpOptions,
    include_types: bool,
    include_labels: bool,
    group_by_schedule: bool,
    include_metadata: bool,
    limits: Option<CalendarLimits>,
) {
    let program_start = package.program_start();
    let opcode_start = program_start;
    let opcode_limit = usize::from(package.source_map.opcode_end);
    let opcode_end = program_start + opcode_limit;
    let data_end = usize::from(package.source_map.program_size);
    println!();

    let opcode_starts: BTreeSet<_> = package
        .source_map
        .days
        .values()
        .flat_map(|day| day.slots.iter().map(|slot| slot.instruction))
        .filter(|address| (opcode_start..opcode_end).contains(&usize::from(*address)))
        .collect();
    let opcode_sources: BTreeMap<_, _> = package
        .source_map
        .days
        .values()
        .flat_map(|day| day.slots.iter())
        .filter(|slot| !slot.source.raw.is_empty())
        .map(|slot| (slot.instruction, slot.source.raw.as_str()))
        .collect();
    let opcode_range = address_range(opcode_start as i32, opcode_end as i32);
    let calendar_words = limits.map_or(package.memory_words(), |limit| limit.rom_words);
    let max_program_words = limits.map_or(package.program_capacity(), |limit| limit.program_words);
    let program_words = data_end;
    let memory_words = limits.map_or_else(
        || program_start + program_words + nineto5_lang::calendar::CalendarMetadata::WORD_COUNT,
        |limit| {
            limit
                .program_start_words
                .saturating_add(program_words)
                .saturating_add(nineto5_lang::calendar::CalendarMetadata::WORD_COUNT)
        },
    );
    let memory_percent = memory_words as f64 / calendar_words as f64 * 100.0;
    let type_capacity = limits.map_or(package.type_capacity(), |limit| limit.type_slots);
    let label_capacity = limits.map_or(package.label_capacity(), |limit| limit.label_slots);
    let type_count = usize::try_from(package.source_map.type_count).unwrap_or(usize::MAX);
    let type_percent = type_count as f64 / type_capacity as f64 * 100.0;
    let label_count = package.source_map.label_count();
    let label_percent = label_count as f64 / label_capacity as f64 * 100.0;
    let opcode_words = usize::from(package.source_map.opcode_end);
    let opcode_percent = opcode_words as f64 / max_program_words as f64 * 100.0;

    println!();
    println!(
        "{} {}",
        info_paint("Memory:", "1;36", color),
        info_paint(
            format!(
                "{memory_words} / {calendar_words} u14 words used ({memory_percent:.2}%; program {}/{max_program_words})",
                package.source_map.program_size,
            ),
            if limits.is_some()
                && (memory_words > calendar_words || program_words > max_program_words)
            {
                "1;31"
            } else {
                "39"
            },
            color
        ),
    );
    let rom_used_words = limits.map_or_else(
        || calendar_used_words(package),
        |limit| {
            limit
                .program_start_words
                .saturating_add(program_words)
                .saturating_add(nineto5_lang::calendar::CalendarMetadata::WORD_COUNT)
        },
    );
    let rom_percent = rom_used_words as f64 / calendar_words as f64 * 100.0;
    let has_rom_section =
        include_types || include_labels || include_program || label_dump.rom || include_metadata;
    if has_rom_section {
        println!(
            "{}{} {} {}:",
            info_paint("├── ", "90", color),
            info_paint(
                address_range(0, rom_used_words as i32),
                if limits.is_some() && rom_used_words > calendar_words {
                    "1;31"
                } else {
                    "1;34"
                },
                color,
            ),
            info_paint("ROM", "33", color),
            info_paint(
                format!("({rom_percent:.2}%)"),
                if limits.is_some() && rom_used_words > calendar_words {
                    "1;31"
                } else {
                    "39"
                },
                color,
            ),
        );
    }
    if include_types {
        println!(
            "{}{} {} {}:",
            info_paint("│   ├── ", "90", color),
            info_paint(
                format!("{type_count}/{type_capacity}"),
                if limits.is_some() && type_count > type_capacity {
                    "1;31"
                } else {
                    "1;34"
                },
                color,
            ),
            info_paint("Types", "33", color),
            info_paint(format!("({type_percent:.2}%)"), "39", color),
        );

        let builtin_indices: Vec<_> = package
            .types()
            .iter()
            .take(type_count)
            .enumerate()
            .filter_map(|(index, kind)| kind.is_primitive().then_some(index))
            .collect();
        let builtin_count = builtin_indices.len();
        if group_by_schedule {
            let mut types_by_schedule = BTreeMap::<usize, Vec<usize>>::new();
            for (index, schedule) in type_schedule_owners(package, type_count)
                .into_iter()
                .enumerate()
            {
                if package
                    .types()
                    .get(index)
                    .is_some_and(|kind| kind.is_primitive())
                {
                    continue;
                }
                types_by_schedule
                    .entry(schedule.unwrap_or(usize::MAX))
                    .or_default()
                    .push(index);
            }
            let root_child_count = builtin_count + types_by_schedule.len();
            for (builtin_ordinal, index) in builtin_indices.iter().copied().enumerate() {
                print_type_row(
                    package,
                    index,
                    if builtin_ordinal + 1 == root_child_count {
                        "└──"
                    } else {
                        "├──"
                    },
                    "│   │   ",
                    color,
                );
            }
            for (group_ordinal, (schedule_index, indices)) in types_by_schedule.iter().enumerate() {
                let root_ordinal = builtin_count + group_ordinal;
                let last_group = root_ordinal + 1 == root_child_count;
                let schedule_name = package
                    .source_map
                    .schedules
                    .get(*schedule_index as usize)
                    .and_then(|schedule| schedule.header.name.as_deref())
                    .unwrap_or("?")
                    .trim_matches('"');
                let percent = indices.len() as f64 / type_capacity as f64 * 100.0;
                println!(
                    "{}{} {} {} ({}):",
                    info_paint("│   │   ", "90", color),
                    info_paint(
                        if last_group {
                            "└── "
                        } else {
                            "├── "
                        },
                        "90",
                        color
                    ),
                    info_paint(
                        format!("{}/{}", indices.len(), type_capacity),
                        "1;34",
                        color,
                    ),
                    info_paint(schedule_name, "1;32", color),
                    info_paint(format!("{percent:.2}%"), "39", color),
                );
                let child_indent = if last_group {
                    "│   │       "
                } else {
                    "│   │   │   "
                };
                for (ordinal, index) in indices.iter().copied().enumerate() {
                    print_type_row(
                        package,
                        index,
                        if ordinal + 1 == indices.len() {
                            "└──"
                        } else {
                            "├──"
                        },
                        child_indent,
                        color,
                    );
                }
            }
        } else {
            for index in 0..type_count {
                print_type_row(
                    package,
                    index,
                    if index + 1 == type_count {
                        "└──"
                    } else {
                        "├──"
                    },
                    "│   │   ",
                    color,
                );
            }
        }
    }

    if include_labels {
        println!(
            "{}{} {} {}:",
            info_paint("│   ├── ", "90", color),
            info_paint(
                format!("{label_count}/{label_capacity}"),
                if limits.is_some() && label_count > label_capacity {
                    "1;31"
                } else {
                    "1;34"
                },
                color,
            ),
            info_paint("Labels", "33", color),
            info_paint(format!("({label_percent:.2}%)"), "39", color),
        );
        if group_by_schedule {
            let global_indices: Vec<_> = package
                .source_map
                .label_indices()
                .filter(|index| {
                    package
                        .source_map
                        .labels
                        .get(index)
                        .is_some_and(|label| label.global)
                })
                .collect();
            let mut labels_by_schedule = BTreeMap::<usize, Vec<u14>>::new();
            for index in package.source_map.label_indices() {
                let Some(label) = package.source_map.labels.get(&index) else {
                    continue;
                };
                if label.global {
                    continue;
                }
                let schedule = usize::try_from(label.schedule).unwrap_or(usize::MAX);
                labels_by_schedule.entry(schedule).or_default().push(index);
            }
            let root_child_count = global_indices.len() + labels_by_schedule.len();
            for (ordinal, index) in global_indices.iter().enumerate() {
                print_label_table_row(
                    package,
                    *index,
                    "│   │   ",
                    if ordinal + 1 == root_child_count {
                        "└──"
                    } else {
                        "├──"
                    },
                    color,
                );
            }
            for (schedule_ordinal, (schedule_index, indices)) in
                labels_by_schedule.iter().enumerate()
            {
                let last_schedule = global_indices.len() + schedule_ordinal + 1 == root_child_count;
                let schedule_name = package
                    .source_map
                    .schedules
                    .get(*schedule_index as usize)
                    .and_then(|schedule| schedule.header.name.as_deref())
                    .unwrap_or("?")
                    .trim_matches('"');
                let schedule_label_percent = indices.len() as f64 / label_capacity as f64 * 100.0;
                println!(
                    "{}{} {} {} ({}):",
                    info_paint("│   │   ", "90", color),
                    info_paint(
                        if last_schedule {
                            "└── "
                        } else {
                            "├── "
                        },
                        "90",
                        color
                    ),
                    info_paint(
                        format!("{}/{}", indices.len(), label_capacity),
                        "1;34",
                        color,
                    ),
                    info_paint(schedule_name, "1;32", color),
                    info_paint(format!("{schedule_label_percent:.2}%"), "39", color),
                );
                let label_indent = if last_schedule {
                    "│   │       "
                } else {
                    "│   │   │   "
                };
                for (label_ordinal, index) in indices.iter().enumerate() {
                    print_label_table_row(
                        package,
                        *index,
                        label_indent,
                        if label_ordinal + 1 == indices.len() {
                            "└──"
                        } else {
                            "├──"
                        },
                        color,
                    );
                }
            }
        } else {
            for (ordinal, index) in package.source_map.label_indices().enumerate() {
                print_label_table_row(
                    package,
                    index,
                    "│   │   ",
                    if ordinal + 1 == label_count {
                        "└──"
                    } else {
                        "├──"
                    },
                    color,
                );
            }
        }
    }

    if include_program {
        println!(
            "{}{} {} {}:",
            info_paint("│   ├── ", "90", color),
            info_paint(
                opcode_range,
                if limits.is_some() && opcode_words > max_program_words {
                    "1;31"
                } else {
                    "1;34"
                },
                color,
            ),
            info_paint("Program", "33", color),
            info_paint(
                format!("({opcode_percent:.2}%)"),
                if limits.is_some() && opcode_words > max_program_words {
                    "1;31"
                } else {
                    "39"
                },
                color,
            ),
        );
        print_opcode_listing(
            package,
            color,
            &opcode_starts,
            &opcode_sources,
            group_by_schedule,
        );
    }

    if label_dump.rom {
        if label_dump.includes(LabelGroup::Rom) || label_dump.events {
            print_memory_group_labels(
                package,
                LabelGroup::Rom,
                label_dump,
                color,
                "│   │   ",
                group_by_schedule,
            );
        }
    }

    if include_metadata {
        let metadata_start = package.metadata_start();
        let metadata_end = metadata_start + nineto5_lang::calendar::CalendarMetadata::WORD_COUNT;
        let metadata_percent =
            (metadata_end - metadata_start) as f64 / calendar_words as f64 * 100.0;
        println!(
            "{}{} {} ({}):",
            info_paint("│   ├── ", "90", color),
            info_paint(
                address_range(metadata_start as i32, metadata_end as i32),
                "1;34",
                color,
            ),
            info_paint("Metadata", "33", color),
            info_paint(format!("{metadata_percent:.2}%"), "39", color),
        );
        let metadata = package.metadata();
        println!(
            "{}{} {} 0x{:04X}",
            info_paint("│   │   ", "90", color),
            info_paint("├──", "90", color),
            info_paint("start_address", "36", color),
            metadata.start_address,
        );
    }

    if label_dump.ram {
        let value_end = package
            .source_map
            .labels
            .iter()
            .filter_map(|(index, _)| package.get_label(*index).ok())
            .filter(|label| !is_code_label(package, label.kind))
            .filter_map(|label| {
                package
                    .get_type(label.kind)
                    .ok()
                    .map(|kind| usize::from(label.day) + usize::from(kind.value_span()))
            })
            .max()
            .unwrap_or(0);
        let event_end = package
            .source_map
            .event_bytes
            .keys()
            .filter(|day| **day >= package.source_map.program_map_size)
            .map(|day| usize::from(*day - package.source_map.program_map_size) + 1)
            .max()
            .unwrap_or(0);
        let ram_used = value_end
            .max(event_end)
            .saturating_add(if limits.is_some() { 3 } else { 0 });
        let ram_limit = limits.map_or(package.ram.len(), |limit| limit.ram_bytes);
        let ram_percent = ram_used as f64 / ram_limit as f64 * 100.0;
        println!(
            "{}{} {} ({}):",
            info_paint("├── ", "90", color),
            info_paint(
                address_range(0, ram_used as i32),
                if limits.is_some() && ram_used > ram_limit {
                    "1;31"
                } else {
                    "1;34"
                },
                color,
            ),
            info_paint("RAM", "33", color),
            info_paint(
                format!("{ram_percent:.2}%"),
                if limits.is_some() && ram_used > ram_limit {
                    "1;31"
                } else {
                    "39"
                },
                color,
            ),
        );
        if label_dump.includes(LabelGroup::Ram) || label_dump.events {
            print_memory_group_labels(
                package,
                LabelGroup::Ram,
                label_dump,
                color,
                "│   ",
                group_by_schedule,
            );
        }
    }
}

fn print_opcode_listing(
    package: &Package,
    color: bool,
    opcode_starts: &BTreeSet<u14>,
    opcode_sources: &BTreeMap<u14, &str>,
    group_by_schedule: bool,
) {
    if opcode_starts.is_empty() {
        println!(
            "{}{}",
            info_paint("│   │   └── ", "90", color),
            info_paint("(no opcode location metadata available)", "2", color)
        );
        return;
    }

    let mut labels_by_address = BTreeMap::<u14, Vec<String>>::new();
    for index in package.source_map.label_indices() {
        if !is_program_label(package, index) {
            continue;
        }
        let Ok(label) = package.get_label(index) else {
            continue;
        };
        if let Some(source) = package.source_map.labels.get(&index) {
            labels_by_address
                .entry(label.day)
                .or_default()
                .push(source.name.clone());
        }
    }

    if group_by_schedule {
        let mut opcodes_by_schedule = BTreeMap::<u32, Vec<u14>>::new();
        for offset in opcode_starts.iter().copied() {
            let schedule = package
                .source_map
                .compiled_day_for_instruction(offset)
                .and_then(|day| {
                    package
                        .source_map
                        .schedules
                        .iter()
                        .position(|schedule| schedule.contains_day(day))
                })
                .map(|index| index as u32)
                .unwrap_or(u32::MAX);
            opcodes_by_schedule
                .entry(schedule)
                .or_default()
                .push(offset);
        }
        for (schedule_ordinal, (schedule_index, offsets)) in opcodes_by_schedule.iter().enumerate()
        {
            let last_schedule = schedule_ordinal + 1 == opcodes_by_schedule.len();
            let first_offset = offsets.first().copied().unwrap_or_default();
            let last_offset = offsets.last().copied().unwrap_or(first_offset);
            let end_offset = opcode_starts
                .iter()
                .copied()
                .find(|offset| *offset > last_offset)
                .map(usize::from)
                .unwrap_or(package.program_start() + usize::from(package.source_map.opcode_end));
            let memory_range = address_range(usize::from(first_offset) as i32, end_offset as i32);
            let schedule_name = package
                .source_map
                .schedules
                .get(*schedule_index as usize)
                .and_then(|schedule| schedule.header.name.as_deref())
                .unwrap_or("?")
                .trim_matches('"');
            let percent = offsets.len() as f64 / opcode_starts.len() as f64 * 100.0;
            println!(
                "{}{}{} {} ({}):",
                info_paint("│   │   ", "90", color),
                info_paint(
                    if last_schedule {
                        "└── "
                    } else {
                        "├── "
                    },
                    "90",
                    color
                ),
                info_paint(memory_range, "1;34", color),
                info_paint(schedule_name, "1;32", color),
                info_paint(format!("{percent:.2}%"), "39", color),
            );
            let child_indent = if last_schedule {
                "│   │       "
            } else {
                "│   │   │   "
            };
            for (ordinal, offset) in offsets.iter().copied().enumerate() {
                if let Some(labels) = labels_by_address.get(&offset) {
                    for label in labels {
                        print_program_label_row(color, label, child_indent, "├──");
                    }
                }
                print_opcode_row(
                    package,
                    color,
                    offset,
                    opcode_sources,
                    child_indent,
                    if ordinal + 1 == offsets.len() {
                        "└──"
                    } else {
                        "├──"
                    },
                );
            }
        }
    } else {
        for (index, offset) in opcode_starts.iter().copied().enumerate() {
            if let Some(labels) = labels_by_address.get(&offset) {
                for label in labels {
                    print_program_label_row(color, label, "│   │   ", "├──");
                }
            }
            print_opcode_row(
                package,
                color,
                offset,
                opcode_sources,
                "│   │   ",
                if index + 1 == opcode_starts.len() {
                    "└──"
                } else {
                    "├──"
                },
            );
        }
    }
}

fn print_program_label_row(color: bool, label: &str, indent: &str, branch: &str) {
    println!(
        "{}{} {} {}",
        info_paint(indent, "90", color),
        info_paint(branch, "90", color),
        info_paint("label", "35", color),
        info_paint(label, "39", color),
    );
}

fn print_opcode_row(
    package: &Package,
    color: bool,
    offset: u14,
    opcode_sources: &BTreeMap<u14, &str>,
    indent: &str,
    branch: &str,
) {
    let program_start = package.program_start();
    let Some(relative_offset) = usize::from(offset).checked_sub(program_start) else {
        return;
    };
    let Some(&word) = package.program_words().get(relative_offset) else {
        return;
    };
    let decoded = Bytecode::from_opcode_word(word)
        .map(|opcode| {
            let mut words = vec![format!("{opcode:?}")];
            let (instruction_args, mut cursor) = decode_instruction_args(package, offset, opcode);
            words.extend(instruction_args);
            if matches!(
                opcode,
                Bytecode::DispatchSyscall(_)
                    | Bytecode::DispatchImmediate(_)
                    | Bytecode::DispatchLabel(_)
                    | Bytecode::DispatchExtended(_)
            ) {
                let program = package.program_words();
                let mut syscall_args = Vec::new();
                loop {
                    let Some(&argument_word) = program.get(cursor) else {
                        syscall_args.push("<truncated syscall argument>".to_owned());
                        break;
                    };
                    if argument_word == 0 {
                        syscall_args.push("End(0)".to_owned());
                        break;
                    }
                    let Some(argument_opcode) = Bytecode::from_opcode_word(argument_word) else {
                        syscall_args
                            .push(format!("<invalid syscall argument 0x{argument_word:04X}>"));
                        break;
                    };
                    let argument_offset = program_start + cursor;
                    let (argument_operands, next_cursor) =
                        decode_instruction_args(package, argument_offset as u14, argument_opcode);
                    let mut argument = format!("{argument_opcode:?}");
                    if !argument_operands.is_empty() {
                        argument.push_str(&format!("({})", argument_operands.join(", ")));
                    }
                    syscall_args.push(argument);
                    if next_cursor <= cursor {
                        syscall_args.push("<invalid syscall argument length>".to_owned());
                        break;
                    }
                    cursor = next_cursor;
                }
                words.push(format!("SyscallOps[{}]", syscall_args.join("; ")));
            }
            format!("[{}]", words.join(", "))
        })
        .unwrap_or_else(|| "invalid opcode".to_owned());
    let rendered = opcode_sources
        .get(&offset)
        .map(|source| {
            format!(
                "{} {}",
                info_paint(source, "39", color),
                info_paint(&decoded, "2", color),
            )
        })
        .unwrap_or_else(|| info_paint(&decoded, "2", color));
    println!(
        "{}{} {} {}",
        info_paint(indent, "90", color),
        info_paint(branch, "90", color),
        info_paint(format!("0x{:04X}", offset), "34", color),
        rendered,
    );
}

fn print_type_row(package: &Package, index: usize, branch: &str, indent: &str, color: bool) {
    let calendar = package;
    let name = info_type_name(
        index as u14,
        &calendar.types(),
        &package.source_map.record_types,
        color,
    );
    println!(
        "{}{} {} {} {}",
        info_paint(indent, "90", color),
        info_paint(branch, "90", color),
        info_paint(index.to_string(), "34", color),
        name,
        info_paint(
            format!("{}B", calendar.types()[index].type_span()),
            "2",
            color
        ),
    );
}

fn print_label_table_row(package: &Package, index: u14, indent: &str, branch: &str, color: bool) {
    let Ok(target) = package.get_label(index) else {
        return;
    };
    let label_name = package
        .source_map
        .labels
        .get(&index)
        .map(|label| label.bare_name())
        .unwrap_or("?");
    let type_name = label_kind_name(
        u14::from(target.kind),
        &package.types(),
        &package.source_map.record_types,
    );
    let address = if is_code_label(package, target.kind) {
        format!("ROM word 0x{:04X}", target.day)
    } else {
        format!("RAM byte 0x{:04X}", target.day)
    };
    println!(
        "{}{} {} {} {} {}",
        info_paint(indent, "90", color),
        info_paint(branch, "90", color),
        info_paint(index.to_string(), "34", color),
        info_paint(type_name, "35", color),
        info_paint(label_name, "39", color),
        info_paint(format!("-> {address}"), "2", color),
    );
}

fn type_schedule_owners(package: &Package, type_count: usize) -> Vec<Option<usize>> {
    let types = package.types();
    let builtins: Vec<_> = types
        .iter()
        .take(type_count)
        .enumerate()
        .filter_map(|(index, kind)| kind.is_primitive().then_some(index))
        .collect();
    let mut owners = vec![None; type_count];
    let schedule_indices: BTreeMap<String, usize> = package
        .source_map
        .schedules
        .iter()
        .enumerate()
        .filter_map(|(index, schedule)| {
            schedule
                .header
                .name
                .as_deref()
                .map(|name| (name.trim_matches('"').to_owned(), index))
        })
        .collect();
    let mut pending = Vec::<(usize, usize)>::new();

    for record in &package.source_map.record_types {
        let Some(&schedule) = schedule_indices.get(&record.schedule) else {
            continue;
        };
        for (index, descriptor) in types[..type_count].iter().enumerate() {
            if (descriptor.is_generic_record() && record.type_index == u8::try_from(index).ok())
                || (descriptor.is_custom_record()
                    && record.host_tag == Some(descriptor.tag().raw()))
            {
                pending.push((index, schedule));
            }
        }
        pending.extend(
            record
                .fields
                .iter()
                .map(|field| (usize::from(field.kind), schedule)),
        );
    }
    for index in package.source_map.label_indices() {
        if let (Some(target), Some(label)) = (
            package.get_label(index).ok(),
            package.source_map.labels.get(&index),
        ) {
            pending.push((
                usize::from(target.kind),
                usize::try_from(label.schedule).unwrap_or(usize::MAX),
            ));
        }
    }

    while let Some((index, schedule)) = pending.pop() {
        if builtins.contains(&index) || index >= type_count || owners[index].is_some() {
            continue;
        }
        owners[index] = Some(schedule);
        let descriptor = types[index];
        if let Some(element) = descriptor.array_element() {
            pending.push((usize::from(element), schedule));
        }
        if let Some(target) = descriptor.pointer_target() {
            pending.push((usize::from(target), schedule));
        }
    }
    owners
}

fn info_label_name(
    label: Option<&nineto5_lang::SourceMapLabel>,
    fallback: &str,
    color: bool,
) -> String {
    let Some(label) = label else {
        return info_paint(fallback, "39", color);
    };
    let Some((library, name)) = label.name.split_once('.') else {
        return info_paint(&label.name, "39", color);
    };
    format!(
        "{}{}",
        info_paint(format!("{library}."), "2", color),
        info_paint(name, "39", color),
    )
}

fn info_type_name(
    index: u14,
    types: &[CalendarTypeDescriptor],
    records: &[nineto5_lang::RecordType],
    color: bool,
) -> String {
    match types.get(usize::from(index)).copied() {
        Some(kind) if kind.is_pointer() => {
            let target = kind.pointer_target().unwrap_or_default();
            format!(
                "{}*",
                info_type_name(u14::from(target), types, records, color)
            )
        }
        Some(kind) if kind.is_array() => {
            let element = kind.array_element().unwrap_or_default();
            format!(
                "{}[{}]",
                info_type_name(u14::from(element), types, records, color),
                array_length_for_cli(index, u14::from(element), types),
            )
        }
        Some(kind) if kind.is_record() => info_record_name_for_kind(index, kind, records, color),
        Some(_) | None => info_paint(label_kind_name(index, types, records), "39", color),
    }
}

fn info_record_name_for_kind(
    type_index: u14,
    kind: CalendarTypeDescriptor,
    records: &[nineto5_lang::RecordType],
    color: bool,
) -> String {
    let record = if kind.is_generic_record() {
        records
            .iter()
            .find(|record| record.type_index == u8::try_from(type_index).ok())
    } else {
        kind.is_custom_record()
            .then(|| kind.tag().raw())
            .and_then(|tag| records.iter().find(|record| record.host_tag == Some(tag)))
    };
    match record {
        Some(record) => info_paint(&record.name, "39", color),
        None => info_paint("<invalid-record>", "39", color),
    }
}

fn print_memory_group_labels(
    package: &Package,
    group: LabelGroup,
    options: LabelDumpOptions,
    color: bool,
    indent: &str,
    group_by_schedule: bool,
) {
    let calendar = package;
    let schedules: Vec<_> = package
        .source_map
        .schedules
        .iter()
        .enumerate()
        .filter_map(|(schedule_index, schedule)| {
            let targets: Vec<_> = package
                .source_map
                .label_indices()
                .filter_map(|label_index| {
                    let target = calendar.get_label(label_index).ok()?;
                    let source = package.source_map.labels.get(&label_index)?;
                    (usize::try_from(source.schedule).unwrap_or(usize::MAX) == schedule_index
                        && label_group(calendar, &target) == group
                        && !(group == LabelGroup::Rom && is_code_label(calendar, target.kind)))
                    .then_some((usize::from(label_index), target, source))
                })
                .collect();
            (!targets.is_empty()).then_some((schedule, targets))
        })
        .collect();

    if !group_by_schedule {
        let mut targets: Vec<_> = schedules
            .iter()
            .flat_map(|(_, targets)| targets.iter().copied())
            .collect();
        targets.sort_by_key(|(index, _, _)| *index);
        print_memory_label_targets(package, &targets, options, color, indent);
        return;
    }

    for (schedule_index, (schedule, targets)) in schedules.iter().enumerate() {
        let last_schedule = schedule_index + 1 == schedules.len();
        let branch = if last_schedule {
            "└── "
        } else {
            "├── "
        };
        let child_indent = if last_schedule {
            format!("{indent}    ")
        } else {
            format!("{indent}|   ")
        };
        let (range_start, range_end) = schedule_label_bounds(targets, calendar, group);
        let percent = (range_end - range_start) as f64 / (U14_MAX as f64 + 1.0) * 100.0;
        println!(
            "{}{}{} {} ({}):",
            info_paint(indent, "90", color),
            info_paint(branch, "90", color),
            info_paint(address_range(range_start, range_end), "1;34", color),
            info_paint(
                schedule
                    .header
                    .name
                    .as_deref()
                    .unwrap_or("?")
                    .trim_matches('"'),
                "1;32",
                color,
            ),
            info_paint(format!("{percent:.2}%"), "39", color),
        );
        print_memory_label_targets(package, targets, options, color, &child_indent);
    }
}

fn print_memory_label_targets(
    package: &Package,
    targets: &[(usize, nineto5_lang::Label, &nineto5_lang::SourceMapLabel)],
    options: LabelDumpOptions,
    color: bool,
    indent: &str,
) {
    let calendar = package;
    for (target_index, (_, target, source)) in targets.iter().enumerate() {
        let target_kind = calendar.types().get(usize::from(target.kind)).copied();
        let events = if options.events && target_kind.is_some_and(|kind| kind.is_label()) {
            label_event_lines(package, source)
        } else {
            Vec::new()
        };
        let last_target = target_index + 1 == targets.len();
        let target_branch = if last_target && events.is_empty() {
            "└── "
        } else {
            "├── "
        };
        println!(
            "{}{}{} {} {}",
            info_paint(indent, "90", color),
            info_paint(target_branch, "90", color),
            info_paint(format!("0x{:04X}", target.day), "34", color,),
            info_paint(
                label_kind_name(
                    u14::from(target.kind),
                    &calendar.types(),
                    &package.source_map.record_types,
                ),
                "35",
                color,
            ),
            info_label_name(Some(source), "?", color),
        );
        let event_indent = if last_target {
            format!("{indent}    ")
        } else {
            format!("{indent}|   ")
        };
        for (event_index, event) in events.iter().enumerate() {
            println!(
                "{}{}{}",
                info_paint(&event_indent, "90", color),
                info_paint(
                    if event_index + 1 == events.len() {
                        "└── "
                    } else {
                        "├── "
                    },
                    "90",
                    color,
                ),
                info_paint(event, "2", color),
            );
        }
    }
}

fn decode_instruction_args(
    package: &Package,
    offset: u14,
    opcode: Bytecode,
) -> (Vec<String>, usize) {
    let program = package.program_words();
    let Some(relative_offset) = usize::from(offset).checked_sub(package.program_start()) else {
        return (vec!["<invalid instruction address>".to_owned()], 0);
    };
    let mut cursor = relative_offset + 1;
    let mut args = Vec::new();

    if opcode.has_operand() {
        let Some(&operand) = program.get(cursor) else {
            return (vec!["<truncated operand>".to_owned()], cursor);
        };
        cursor += 1;
        if let Some(kind) = opcode.immediate_kind() {
            args.push(format_immediate(kind, operand));
        } else if opcode.extended_kind().is_some() {
            // Record-field instructions carry the resolved RAM byte address
            // directly; this operand is no longer a label-table base.
            args.push(format!("RAM(0x{operand:04X})"));
        } else {
            args.push(format!("LabelBase(0x{operand:04X})"));
        }
    }

    if opcode.extended_kind().is_some() {
        match read_record_path(package, &mut cursor) {
            Some(path) => args.extend(path),
            None => {
                args.push("<truncated record path>".to_owned());
                return (args, cursor);
            }
        }
    }

    if opcode.has_branch_expression() {
        let Some((expression, words_read)) =
            program.get(cursor..).and_then(decode_branch_expression)
        else {
            args.push("<truncated branch expression>".to_owned());
            return (args, cursor);
        };
        cursor += words_read;
        args.push(format_branch_expression(expression));
        if expression.has_record_field() {
            match read_record_path(package, &mut cursor) {
                Some(path) => args.extend(path),
                None => {
                    args.push("<truncated record path>".to_owned());
                    return (args, cursor);
                }
            }
        }
    }

    (args, cursor)
}

fn format_immediate(kind: ImmediateArgKind, value: u14) -> String {
    match kind {
        ImmediateArgKind::Bool => format!("bool({})", value != 0),
        ImmediateArgKind::Char => format!("char({})", value as u8 as char),
        ImmediateArgKind::U7 => format!("u7({value})"),
        ImmediateArgKind::I7 => format!("i7({})", nineto5_core::decode_i7(value as u8)),
        ImmediateArgKind::U14 => format!("u14({value})"),
        ImmediateArgKind::Type => format!("Type({value})"),
        ImmediateArgKind::I14 => format!("i14({})", nineto5_core::decode_i14(value)),
        ImmediateArgKind::F14 => format!("F14(0x{value:04X})"),
        ImmediateArgKind::Label => format!("Label(0x{value:04X})"),
    }
}

fn format_numeric(value: Numeric) -> String {
    match value {
        Numeric::Bool(value) => format!("bool({})", value.value),
        Numeric::U7(value) => format!("u7({})", value.value),
        Numeric::I7(value) => format!("i7({})", value.value),
        Numeric::U14(value) => format!("u14({})", value.value),
        Numeric::I14(value) => format!("i14({})", value.value),
        Numeric::F14(value) => format!("F14(0x{:04X})", value.value.bits()),
        Numeric::Char(value) => format!("Char({:?})", char::from(value.value)),
        Numeric::Label(value) => format!("Label(0x{:04X})", value.value),
    }
}

fn format_branch_expression(expression: BranchExpression) -> String {
    use BranchExpression::*;
    match expression {
        Equal(value) => format!("Equal({})", format_numeric(value)),
        NotEqual(value) => format!("NotEqual({})", format_numeric(value)),
        Less(value) => format!("Less({})", format_numeric(value)),
        Greater(value) => format!("Greater({})", format_numeric(value)),
        LessEqual(value) => format!("LessEqual({})", format_numeric(value)),
        GreaterEqual(value) => format!("GreaterEqual({})", format_numeric(value)),
        EqualLabel(base) => format!("EqualLabel(LabelBase(0x{:04X}))", base.get()),
        NotEqualLabel(base) => format!("NotEqualLabel(LabelBase(0x{:04X}))", base.get()),
        LessLabel(base) => format!("LessLabel(LabelBase(0x{:04X}))", base.get()),
        GreaterLabel(base) => format!("GreaterLabel(LabelBase(0x{:04X}))", base.get()),
        LessEqualLabel(base) => format!("LessEqualLabel(LabelBase(0x{:04X}))", base.get()),
        GreaterEqualLabel(base) => format!("GreaterEqualLabel(LabelBase(0x{:04X}))", base.get()),
        EqualRecordField(base) => format!("EqualRecordField(RAM(0x{:04X}))", base.get()),
        NotEqualRecordField(base) => {
            format!("NotEqualRecordField(RAM(0x{:04X}))", base.get())
        }
        LessRecordField(base) => format!("LessRecordField(RAM(0x{:04X}))", base.get()),
        GreaterRecordField(base) => format!("GreaterRecordField(RAM(0x{:04X}))", base.get()),
        LessEqualRecordField(base) => {
            format!("LessEqualRecordField(RAM(0x{:04X}))", base.get())
        }
        GreaterEqualRecordField(base) => {
            format!("GreaterEqualRecordField(RAM(0x{:04X}))", base.get())
        }
    }
}

fn read_record_path(package: &Package, cursor: &mut usize) -> Option<Vec<String>> {
    let program = package.program_words();
    let mut path = Vec::new();
    loop {
        let &word = program.get(*cursor)?;
        *cursor += 1;
        if let Some(type_index) = decode_record_path_type(word) {
            path.push(format!("Type({type_index}) [end]"));
            return Some(path);
        }
        let step = decode_record_path_step(word)?;
        match step {
            RecordPathStep::Offset => {
                let &offset = program.get(*cursor)?;
                *cursor += 1;
                path.push(format!("Offset({offset})"));
            }
            RecordPathStep::IndexLabel => {
                let &label = program.get(*cursor)?;
                let &stride = program.get(*cursor + 1)?;
                let &length = program.get(*cursor + 2)?;
                *cursor += 3;
                path.push(format!(
                    "IndexLabel(0x{label:04X}, stride={stride}, length={length})"
                ));
            }
            RecordPathStep::Dereference => path.push("Dereference".to_owned()),
            RecordPathStep::Reference => path.push("Reference".to_owned()),
            RecordPathStep::Length => {
                let &length = program.get(*cursor)?;
                *cursor += 1;
                path.push(format!("Length({length}) -> u14"));
                return Some(path);
            }
            RecordPathStep::Stop => {
                let &type_index = program.get(*cursor)?;
                *cursor += 1;
                path.push(format!("Stop; Type({type_index})"));
                return Some(path);
            }
        }
    }
}

fn print_info_field(key: &str, value: &str, color: bool) {
    println!("{} {}", info_paint(key, "36;1", color), value);
}

fn print_limited_info_field(key: &str, value: &str, color: bool, exceeded: bool) {
    println!(
        "{} {}",
        info_paint(key, "36;1", color),
        info_paint(value, if exceeded { "1;31" } else { "39" }, color),
    );
}

fn print_info_tree_field(indent: &str, branch: &str, key: &str, value: &str, color: bool) {
    println!(
        "{}{} {} {}",
        info_paint(indent, "90", color),
        info_paint(branch, "90", color),
        info_paint(key, "36;1", color),
        value,
    );
}

fn info_paint(value: impl std::fmt::Display, ansi_style: &str, enabled: bool) -> String {
    let value = value.to_string();
    if enabled {
        format!("\x1b[{ansi_style}m{value}\x1b[0m")
    } else {
        value
    }
}

fn schedule_label_bounds(
    targets: &[(usize, nineto5_lang::Label, &nineto5_lang::SourceMapLabel)],
    calendar: &Package,
    group: LabelGroup,
) -> (i32, i32) {
    let relevant_targets = targets.iter().filter(|(_, target, _)| match group {
        LabelGroup::Rom => is_code_label(calendar, target.kind),
        LabelGroup::Ram => !is_code_label(calendar, target.kind),
    });
    let start = relevant_targets
        .clone()
        .map(|(_, target, _)| i32::from(target.day))
        .min()
        .unwrap_or(0);
    let end = relevant_targets
        .map(|(_, target, _)| {
            let span = i32::from(
                calendar
                    .get_type(target.kind)
                    .map(|kind| {
                        if group == LabelGroup::Ram {
                            kind.value_span().max(1)
                        } else {
                            kind.type_span().max(1)
                        }
                    })
                    .unwrap_or(1),
            );
            i32::from(target.day) + span
        })
        .max()
        .unwrap_or(start);
    (start, end)
}

fn address_range(start: i32, end: i32) -> String {
    let limit = U14_MAX as i32 + 1;
    let start = start.clamp(0, limit);
    let end = end.clamp(start, limit);
    if start == end {
        "(empty)".to_owned()
    } else {
        format!("0x{start:04X}-0x{:04X}", end - 1)
    }
}

fn label_group(calendar: &Package, target: &nineto5_lang::Label) -> LabelGroup {
    if calendar
        .types()
        .get(usize::from(target.kind))
        .is_some_and(|kind| kind.is_label())
    {
        LabelGroup::Rom
    } else {
        LabelGroup::Ram
    }
}

fn label_kind_name(
    index: u14,
    types: &[CalendarTypeDescriptor],
    records: &[nineto5_lang::RecordType],
) -> String {
    let Some(kind) = types.get(usize::from(index)).copied() else {
        return "<invalid-type>".to_owned();
    };
    match kind.tag() {
        CalendarTypeTag::Pointer => {
            let target = kind.pointer_target().unwrap_or_default();
            format!("{}*", label_kind_name(u14::from(target), types, records))
        }
        CalendarTypeTag::Array => {
            let element = kind.array_element().unwrap_or_default();
            format!(
                "{}[{}]",
                label_kind_name(u14::from(element), types, records),
                array_length_for_cli(index, u14::from(element), types),
            )
        }
        _ if kind.is_primitive() => kind.tag().name().to_owned(),
        _ if kind.is_record() => record_name_for_kind(index, kind, records),
        _ => "<invalid-type>".to_owned(),
    }
}

fn array_length_for_cli(index: u14, element: u14, types: &[CalendarTypeDescriptor]) -> u14 {
    let total = types
        .get(usize::from(index))
        .copied()
        .map(|kind| kind.type_span())
        .unwrap_or(0);
    let stride = types
        .get(usize::from(element))
        .copied()
        .map(|kind| kind.type_span())
        .unwrap_or(0)
        .max(1);
    total / stride
}

fn record_name_for_kind(
    index: u14,
    kind: CalendarTypeDescriptor,
    records: &[nineto5_lang::RecordType],
) -> String {
    (if kind.is_generic_record() {
        records.get(usize::from(index))
    } else {
        kind.is_custom_record()
            .then(|| kind.tag().raw())
            .and_then(|tag| records.iter().find(|record| record.host_tag == Some(tag)))
    })
    .map(|record| record.name.clone())
    .unwrap_or_else(|| "<invalid-record>".to_owned())
}

fn label_event_lines(package: &Package, label: &nineto5_lang::SourceMapLabel) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(schedule) = package
        .source_map
        .schedules
        .get(usize::try_from(label.schedule).unwrap_or(usize::MAX))
    else {
        return lines;
    };
    let source_day = label.source_day;
    for &calendar_day in package.source_map.days.keys() {
        let day = i32::from(calendar_day);
        if !schedule.contains_day(calendar_day)
            || package
                .source_map
                .source_day_for_day(calendar_day)
                .unwrap_or(u32::from(calendar_day))
                != source_day
        {
            continue;
        }
        for hour_index in 0..u32::from(BITS_PER_DAY) {
            let Some(hour) = working_hour_at(hour_index) else {
                continue;
            };
            if package
                .source_map
                .instruction_for_slot(calendar_day, hour_index as u8)
                .is_none()
            {
                continue;
            }
            if let Some(source) = package
                .source_map
                .source_for_slot(day as u16, hour_index as u8)
            {
                lines.push(format!("{hour:02}:00 {}", source.raw));
            } else {
                lines.push(format!("{hour:02}:00"));
            }
        }
    }
    lines
}

/// Count populated words across the calendar's independent memory sections.
fn calendar_used_words(package: &Package) -> usize {
    let metadata_words = nineto5_lang::calendar::CalendarMetadata::WORD_COUNT;
    let type_words = package.source_map.type_count;
    let type_words = usize::try_from(type_words)
        .unwrap_or(usize::MAX)
        .min(package.type_capacity())
        .saturating_mul(nineto5_lang::CalendarTypeDescriptor::WORD_COUNT);
    let label_words = package
        .source_map
        .label_count()
        .min(package.label_capacity());
    let program_words =
        usize::from(package.source_map.program_size).min(package.program_capacity());
    metadata_words
        .saturating_add(type_words)
        .saturating_add(label_words.saturating_mul(2))
        .saturating_add(program_words)
}

/// Count the high-water mark of populated RAM bytes across values and events.
fn calendar_used_ram_bytes(package: &Package) -> usize {
    let value_end = package
        .source_map
        .labels
        .iter()
        .filter_map(|(index, _)| package.get_label(*index).ok())
        .filter(|label| !is_code_label(package, label.kind))
        .filter_map(|label| {
            package
                .get_type(label.kind)
                .ok()
                .map(|kind| usize::from(label.day) + usize::from(kind.value_span()))
        })
        .max()
        .unwrap_or(0);
    let event_end = package
        .source_map
        .event_bytes
        .keys()
        .filter(|day| **day >= package.source_map.program_map_size)
        .map(|day| usize::from(*day - package.source_map.program_map_size) + 1)
        .max()
        .unwrap_or(0);
    value_end.max(event_end).min(package.ram.len())
}

/// First encoded ROM instruction address belonging to a schedule.
fn schedule_first_instruction(package: &Package, schedule_index: usize) -> Option<u14> {
    let schedule = package.source_map.schedules.get(schedule_index)?;
    package
        .source_map
        .days
        .values()
        .flat_map(|day| day.slots.iter())
        .map(|slot| slot.instruction)
        .filter(|address| *address != 0)
        .filter(|address| {
            package
                .source_map
                .compiled_day_for_instruction(*address)
                .is_some_and(|day| schedule.contains_day(day))
        })
        .min()
}

/// Estimate each schedule's owned portion of the compiled memory image.
/// Counts are accumulated as u14 words, then converted to physical bytes.
fn schedule_memory_sizes_bytes(package: &Package) -> Vec<usize> {
    let schedules = &package.source_map.schedules;
    let mut words = vec![0usize; schedules.len()];

    // Each linked label uses one address word and one type word. Data labels
    // also own their payload bytes in RAM.
    for label_index in package.source_map.label_indices() {
        let Some(label_source) = package.source_map.labels.get(&label_index) else {
            continue;
        };
        let Some(size) =
            words.get_mut(usize::try_from(label_source.schedule).unwrap_or(usize::MAX))
        else {
            continue;
        };
        *size = size.saturating_add(2);
        let Ok(target) = package.get_label(label_index) else {
            continue;
        };
        if !is_code_label(package, target.kind) {
            let span = package
                .get_type(target.kind)
                .map_or(0, |kind| usize::from(kind.type_span()));
            *size = size.saturating_add(span.saturating_add(2) / 2);
        }
    }

    // Each unified type descriptor occupies four words. Shared types are
    // attributed once to the first owning schedule in the source map.
    let type_count = usize::try_from(package.source_map.type_count)
        .unwrap_or(usize::MAX)
        .min(package.type_capacity());
    for owner in type_schedule_owners(package, type_count)
        .into_iter()
        .flatten()
    {
        if let Some(size) = words.get_mut(owner as usize) {
            *size = size.saturating_add(nineto5_lang::CalendarTypeDescriptor::WORD_COUNT);
        }
    }

    // Instruction starts are indexed in the source map. The next start (or
    // the opcode section end) determines the complete encoded word length,
    // including any extra operands and record paths.
    let starts: BTreeSet<_> = package
        .source_map
        .days
        .values()
        .flat_map(|day| day.slots.iter().map(|slot| slot.instruction))
        .filter(|address| *address != 0)
        .collect();
    let opcode_end = package
        .program_start()
        .saturating_add(usize::from(package.source_map.opcode_end));
    let starts: Vec<_> = starts.into_iter().collect();
    for (position, start) in starts.iter().copied().enumerate() {
        let end = starts
            .get(position + 1)
            .copied()
            .map_or(opcode_end, usize::from);
        let Some(compiled_day) = package.source_map.compiled_day_for_instruction(start) else {
            continue;
        };
        let Some(owner) = schedules
            .iter()
            .position(|schedule| schedule.contains_day(compiled_day))
        else {
            continue;
        };
        if let Some(size) = words.get_mut(owner) {
            *size = size.saturating_add(end.saturating_sub(usize::from(start)));
        }
    }

    words
        .into_iter()
        .map(|word_count| word_count.saturating_mul(2))
        .collect()
}

fn is_code_label(package: &Package, kind: u8) -> bool {
    package.is_label_type(kind)
}

fn is_program_label(package: &Package, index: u14) -> bool {
    package
        .get_label(index)
        .is_ok_and(|label| is_code_label(package, label.kind))
}

fn validate_schedule_rel_path(key: &str) -> Result<()> {
    if key.is_empty() || key.contains('\\') {
        bail!("unsafe schedule key {key:?}");
    }
    for segment in key.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            bail!("unsafe schedule key {key:?}");
        }
    }
    Ok(())
}
