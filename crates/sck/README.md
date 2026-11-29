# nineto5-sck

Schedule Compiler Kit for the [9to5](https://github.com/Nauja/9to5) calendar language.

The `packer` feature enables package serialization/output APIs and the CLI
`pack` subcommand. It is enabled by default. Build the CLI without it using
`--no-default-features --features cli`; that binary omits `pack`.

## Usage

Compile a text schedule and its dependencies into a `.9t5c` calendar package:

```bash
9to5-sck pack path/to/schedule.9t5
```

The entry schedule can select its calendar address-space limit in the header:
`calendar: 2k`, `4k`, `8k`, or `16k`. The default is
`16k`. The package stores a versioned calendar header followed by
only the initialized type, label, and arena words. The runtime decoder expands
those sections into its memory representation and enforces the selected limit.

The `.9t5c` container starts with `9T5C`, a version byte, and a calendar type
ID. It then stores the complete fixed-size U14 calendar image in
little-endian order, followed by an optional length-prefixed tooling source
map. The image begins with two metadata words (`start_address`, `rom_end`), then
the type descriptors, type spans, label addresses, and the shared arena.
Unused arena words are zero-filled; the SCK only populates the arena range
needed by the program map, opcodes, and declared data labels.

Register custom syscall names with numeric IDs using repeated options:

```bash
9to5-sck pack path/to/schedule.9t5 --syscall log=4 --syscall trace=5
```

Or pass the same mapping as a comma-separated list:

```bash
9to5-sck pack path/to/schedule.9t5 --syscall "log=4,trace=5"
```

Format a schedule source in place:

```bash
9to5-sck format path/to/schedule.9t5
```

To keep the input unchanged, write the formatted source to another path:

```bash
9to5-sck format path/to/schedule.9t5 --output /tmp/formatted.9t5
```

Inspect source or package metadata. With the default `bf` feature, source input
can be `.9t5`, `.b`, `.bf`, or `.ook`. Use `--rom` or `--ram` to list labels in
either memory area; `--event` adds event times for code labels:

```bash
9to5-sck info path/to/calendar.9t5c --rom --ram --event
```

Use `--full` as shorthand for both memory areas and event details:

```bash
9to5-sck info path/to/calendar.9t5c --full
```

IDs may be decimal or hexadecimal (`0x04`) and must fit in 14 bits. When using
the Rust API, provide the mapping to `PackArgs::run` instead.

Use `--no-source-map` to omit authored instruction text from individual
bytecode slots. Use `--no-source` to omit the full schedule text stored for
`unpack`; the two options are independent.

Render the entry schedule as a calendar image and embed the compiled `.9t5c`
calendar:

```bash
9to5-sck pack path/to/schedule.9t5 --png
```

Use `--png-single-month` to render only the first month in the image. The
embedded bytecode calendar still contains the complete schedule.

Restore schedule text files from a `.9t5c` package:

```bash
9to5-sck unpack path/to/calendar.9t5c
```

Fetch a `.9t5c` package from a URL and restore its schedule sources:

```bash
9to5-sck unpack https://example.com/demo.9t5c
```

When embedding SCK, pass the syscall name-to-ID mapping directly to the pack
command. This lets a host compile its own syscall vocabulary without modifying
or rebuilding SCK:

```rust
use std::collections::HashMap;
use nineto5_core::U14;
use nineto5_sck::{cli::PackArgs, SyscallMapping};

fn pack_custom(pack_args: PackArgs) -> anyhow::Result<()> {
    let syscalls: SyscallMapping = HashMap::from([(
        "log".to_owned(),
        12,
    )]);
    pack_args.run(syscalls)
}
```

### Use the Rust API

Compile a schedule, load an existing package, or work directly with a compiler
and schedule loader through the library API:

```rust
use nineto5_sck::{
    compile_path, compile_path_with_home, load_path, pack_path, unpack_path, Compiler,
    HomeScheduleLoader, SourcePacker,
};
use nineto5_lang::{with_host_services, Machine, MachineOptions};

// Compile sources from a path (`$NINETO5_HOME/schedules` supplies dependencies)
let calendar = compile_path("path/to/schedule.9t5")?;
let options = with_host_services(MachineOptions::default());
let machine = Machine::from_bytecode_calendar(calendar, options);

// Pass a home directory in code (no env mutation)
let calendar =
    compile_path_with_home("path/to/schedule.9t5", Some(std::path::Path::new("/path/to/nineto5/public")))?;

// Or drive the session with an explicit schedule fallback
let calendar = Compiler::with_packer(
    SourcePacker::from_schedule_path("path/to/schedule.9t5")?
        .with_schedule_loader(HomeScheduleLoader::from_home("/path/to/nineto5/public")),
)
.compile()?;

// Or compile a source schedule with host-provided global schedules.
let mut compiler = Compiler::with_packer(
    SourcePacker::from_schedule_path("path/to/schedule.9t5")?,
);
compiler.add_global_schedule_source(
    "name: Globals\n---\nu7 LF = 10\n",
)?;
let calendar = compiler.compile()?;

// Or compile schedules supplied directly by the embedding host. Add each
// dependency first, then the entry schedule; the latest addition is the entry.
let mut compiler = Compiler::new();
compiler.add_schedule_source("name: Main\n---\nMon 01 Jan 2024 Start:\n  halt\n")?;
let calendar = compiler.into_calendar();

// Call set_entry_schedule(name) to explicitly select a different entry.

// Pack → fixed U14 calendar image plus source-map metadata
let package = pack_path("path/to/schedule.9t5")?;

// Extract a packaged [`Calendar16k`] (`.9t5c` / PNG / URL)
let calendar = unpack_path("path/to/calendar.9t5c")?;

// Or load sources-or-package (compiles `.9t5`; unpacks packages)
let calendar = load_path("path/to/calendar.9t5c")?;
```

## Brainfuck to 9to5

With the `bf` feature, pack a Brainfuck source file directly. SCK generates a
single schedule with a wrapping 256-byte tape:

```bash
9to5-sck pack path/to/hello.bf
```

To write that generated 9to5 schedule as a standalone text file instead:

```bash
9to5-sck convert path/to/hello.bf --output hello.9t5
```

Without `--output`, `convert` writes a `.9t5` file next to the source file.

Ook! files use the same Brainfuck execution model. The `bf` feature also
enables `.ook` input; SCK translates Ook! command pairs to Brainfuck, then
uses the Brainfuck converter to generate the schedule:

```bash
9to5-sck pack path/to/hello.ook
9to5-sck convert path/to/hello.ook --output hello.9t5
```

The SCK always resolves standard-library dependencies from
`{NINETO5_HOME}/schedules/` (or `{home}/schedules/` when a home is supplied).
For repository development, set the home to the `public/` directory. Released
CLI builds do not ship schedules; point `--home-dir` / `$NINETO5_HOME` at a
checkout (or pack programs so dependencies are embedded).

## License

MIT. See the repository [license text](../../LICENSE).
