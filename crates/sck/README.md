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

The entry schedule can select a memory profile in its `memory` header: `128`, `256`, `512`,
`1k`, `2k`, `ram128`, `ram256`, `ram512`, `ram1k`, `ram2k`, `4k`, `8k`, `16k`, `32k`,
`ram4k`, `ram8k`, `ram16k`, `ram32k`, or `vec`. Without an explicit profile, SCK selects
the smallest fixed profile that fits. Base profiles allocate 80% of total storage to ROM and 20% to RAM;
`ram` profiles split memory evenly.
`ram32k` uses 16 KiB RAM, the full U14 RAM address space. Every fixed profile supports at least one custom type and two
labels. Type, label, and program sections are initialized as needed; unused
words are zero-filled. `vec` grows
its type, label, and program sections to fit the compiled program, up to 128
type entries and U14-bounded label, ROM, and RAM addresses.
If an explicit fixed profile is too small, `pack` prints its section usage
against that profile's limits and highlights the overflowing sections.

The `.9t5c` container starts with `9T5C`, a length-prefixed version string
from `nineto5-lang`, and a calendar type ID. It then stores the complete
fixed-size U14 ROM image in little-endian order, followed by the profile-sized
RAM byte array and an optional length-prefixed source map. The ROM image
contains type descriptors, type spans, label addresses, the shared opcode
program, and metadata at the end. The logical-day-to-opcode program map lives in
the optional source map. The selected profile determines the ROM and RAM
capacities.

The compiler places only used primitive and composite types in the type table.
Builtin syscall stack contracts are defined in SCK and contribute the
primitive types their handlers consume or shelve; they are compiler metadata
and do not add source-language dependencies to the runtime crate. When
embedding SCK, custom syscall mappings can declare the same contract with
`insert_typed` so those types are included too. Its input list follows
stack-pop order (top first); its output list follows shelf order.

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
can be `.9t5`, `.b`, `.bf`, or `.ook`. Use `--rom` to display the ROM
subsection, or `--ram` to list labels in RAM:

```bash
9to5-sck info path/to/calendar.9t5c --rom --ram
```

Use `--full` to show the ROM and RAM details, event information, and
schedule-grouped listings:

```bash
9to5-sck info path/to/calendar.9t5c --full
```

IDs may be decimal or hexadecimal (`0x04`) and must fit in 14 bits. When using
the Rust API, provide the mapping to `PackArgs::run` instead.

Use `--no-source-map` to omit per-instruction source locations and authored text
from the package source map. Use `--no-source` to omit the full schedule text
stored for `unpack`; the two options are independent.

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
use nineto5_sck::{cli::PackArgs, SyscallMapping, TypeExpr};

fn pack_custom(pack_args: PackArgs) -> anyhow::Result<()> {
    let mut syscalls = SyscallMapping::new();
    syscalls.insert_typed(
        "log".to_owned(),
        12,
        vec![TypeExpr::U14],
        vec![TypeExpr::Bool],
    );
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
use nineto5_lang::{Machine, MachineOptions};

// Compile sources from a path (`$NINETO5_HOME/schedules` supplies dependencies)
let compiled_package = compile_path("path/to/schedule.9t5")?;
let mut machine = Machine::from_bytecode_calendar(compiled_package, MachineOptions);
machine.run();

// Pass a home directory in code (no env mutation)
let package_with_home =
    compile_path_with_home("path/to/schedule.9t5", Some(std::path::Path::new("/path/to/nineto5/public")))?;

// Or drive the session with an explicit schedule fallback
let package_with_fallback = Compiler::with_packer(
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
let package_with_globals = compiler.compile()?;

// Or compile schedules supplied directly by the embedding host. Add each
// dependency first, then the entry schedule; the latest addition is the entry.
let mut compiler = Compiler::new();
compiler.add_schedule_source("name: Main\n---\nMon 01 Jan 2024 Start:\n  halt\n")?;
let package_from_source = compiler.compile()?;

// Call set_entry_schedule(name) to explicitly select a different entry.

// Pack → serialized `.9t5c` bytes
let bytes = pack_path("path/to/schedule.9t5")?;

// Extract a packaged calendar image (`.9t5c` / PNG / URL)
let extracted_package = unpack_path("path/to/calendar.9t5c")?;

// Or load sources-or-package (compiles `.9t5`; unpacks packages)
let loaded_package = load_path("path/to/calendar.9t5c")?;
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

Local source loaders first look for dependencies next to the entry schedule,
then fall back to `{NINETO5_HOME}/schedules/` (or `{home}/schedules/` when a
home is supplied). For repository development, set the home to the `public/`
directory. Released CLI builds do not ship schedules; point `--home-dir` /
`$NINETO5_HOME` at a checkout, or pack programs so dependencies are embedded.

## License

MIT. See the repository [license text](../../LICENSE).
