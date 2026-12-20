# nineto5-sck

Schedule Compiler Kit for the [9to5](https://github.com/Nauja/9to5) calendar language.

The `packer` feature enables package serialization and output APIs. It is
enabled by default. The `9to5-sck` executable lives in `nineto5-cli`; its
`sck` feature enables the shared SCK commands, including `pack`.

## Usage

Compile a text schedule and its dependencies into a `.9t5c` calendar package:

```bash
9to5-sck pack path/to/schedule.9t5
```

The entry schedule can select a memory profile in its `memory` header: `128`, `256`, `512`,
`1k`, `2k`, `ram256`, `ram512`, `ram1k`, `ram2k`, `4k`, `8k`, `16k`, `32k`,
`ram4k`, `ram8k`, `ram16k`, `ram32k`, or `vec`. Without an explicit profile, SCK selects
the smallest fixed profile that fits. Base profiles allocate 80% of total
storage to ROM and 20% to RAM; larger `ram` profiles split memory evenly. The
`128` profile is rebalanced for its type table.
`ram32k` uses 16 KiB RAM, the full U14 RAM address space. The `128`
profile has 10 type slots, two label slots, 14 program words, and 10 RAM bytes.
Other fixed profiles support at least one additional type and three labels. Type, label, and program sections are
initialized as needed; unused words are zero-filled, while unused type slots
are marked empty. `vec` grows
its type, label, and program sections to fit the compiled program, up to 128
type entries and U14-bounded label, ROM, and RAM addresses.
If an explicit fixed profile is too small, `pack` prints its section usage
against that profile's limits and highlights the overflowing sections.

The `.9t5c` container starts with `9T5C`, a length-prefixed version string
from `nineto5-lang`, and a calendar type ID. It then stores the complete
fixed-size U14 ROM image in little-endian order, followed by the profile-sized
RAM byte array and an optional length-prefixed source map. The ROM image
contains four-word type descriptors (including each type's payload span), label
addresses, the shared opcode program, and metadata at the end. The
logical-day-to-opcode program map lives in
the optional source map. The selected profile determines the ROM and RAM
capacities.

The host supplies all nine primitive descriptors and assigns their type-table
indices, alongside any other configured built-ins. SCK recognizes primitive
tags without reserving particular indices; generated composite and
source-defined types are added after the configured entries. SCK has no builtin
syscall enum, name table, or stack contracts. The host supplies
syscall names, numeric IDs, and stack contracts through `SyscallMapping`; the
runtime host must dispatch those same IDs with matching behavior. Use
`insert_typed` for consumed inputs and outputs, or `insert_effect` for peeked
inputs and other complete stack effects. Input lists follow stack-pop order
(top first); output lists follow shelf order.

Hosts can reserve stable runtime label indexes with
`Compiler::builder().label_indexes(mapping)` or
`compiler.set_label_indexes(mapping)?` in the `compile_packer_with_setup`
callback. Configure the mapping before registering schedules or allocating
labels. Keys use the exact fully qualified source name:

```rust
use std::collections::HashMap;

compiler.set_label_indexes(HashMap::from([
    ("Main.Input".to_owned(), 0),
    ("Main.Output".to_owned(), 2),
]))?;
```

SCK assigns unmapped labels the lowest free indexes, skipping the host's
reservations. In this example another label, such as `Main.Start`, fills index
1. Every mapped label must exist, indexes must be unique and fit the selected
calendar, and the final runtime label table must contain no gaps. Invalid
mappings fail compilation. Const labels have no runtime storage and cannot be
assigned an index. Host assignments apply across the entire schedule graph;
`Main.Input` and `Helpers.Input` are distinct labels.

The host can resolve its known index through the runtime memory API's
`get_label(index)` to obtain the value's RAM address, then modify the value
using its declared type. The index is stable even when source maps are omitted.

Hosts can also declare labels before compiling their owning schedules:

```rust
use nineto5_sck::{HeaderValue, LabelModifier};

compiler.register_label("Input", HeaderValue::U14(1234), &[])?;
compiler.register_label(
    "Message",
    HeaderValue::String("hello".to_owned()),
    &[LabelModifier::Const],
)?;
compiler.add_schedule_source(
    "name: MySchedule\n---\nMon 30 Nov 2026 Main:\n  shelve Input\n  shelve Message[1]\n  halt\n",
)?;
```

`register_label` takes a bare global name or a qualified `ScheduleName.LabelName`,
a `HeaderValue` initializer, and a slice of modifiers. A bare name is exported
globally; a qualified name belongs to its named schedule. The initializer determines the type: `U14` is `u14`,
`Char` is `char`, strings are NUL-terminated character arrays, and record
initializers carry their record type name. Arrays must contain elements of the
same type; empty arrays cannot infer a type. Use `Const` to evaluate references at compile time. An empty modifier slice
declares an ordinary runtime value. Types and
initializers follow the source declaration rules, including arrays and record
initializers. Records may be registered by the host or declared in the owning
schedule's future source.

Register a label before loading its owning schedule through either
`add_schedule_source` or `compile`. SCK attaches the declaration when that
schedule is loaded. Runtime labels receive an automatic index or the index
reserved with `set_label_indexes`; const labels receive no index. The host and
source cannot declare the same qualified label, global names must be unique,
and finalization rejects labels whose owning schedules were never compiled.

The `9to5-sck` executable is provided by `nineto5-cli` and starts with the
CLI's standard syscall mapping. Add a custom name and ID with repeated options:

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

IDs may be decimal or hexadecimal (`0x04`) and must fit in 14 bits. An added
name has an unknown stack effect to static verification. When embedding SCK,
provide the host's mapping to `PackArgs::run` or to the relevant
`*_with_source_options_and_syscalls` compile function. The plain compile
helpers use an empty mapping, so source-level syscall names must be supplied
explicitly when using those APIs. `Compiler::new` and `Compiler::builder()`
also start with an empty mapping; configure one through the builder before
compiling source that uses named syscalls.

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

The clap command types are provided by `nineto5-cli`, while compiler and
package APIs remain in `nineto5-sck`. Pass the syscall name-to-ID mapping
directly to the pack command to compile a host's syscall vocabulary without
modifying or rebuilding SCK:

```rust
use nineto5_cli::cli::PackArgs;
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::{HostFieldType, SyscallMapping};

fn pack_custom(pack_args: PackArgs) -> anyhow::Result<()> {
    let mut syscalls = SyscallMapping::new();
    syscalls.insert_typed(
        "log".to_owned(),
        12,
        vec![T::U14.into()],
        vec![T::Bool.into()],
    );
    pack_args.run(syscalls)
}
```

### Use the Rust API

Compile a schedule, load an existing package, or work directly with a compiler
and schedule loader through the library API:

```rust
use nineto5_sck::{
    compile_path_with_options, load_path, pack_path, unpack_path, CompileOptions, Compiler,
    HomeScheduleLoader, SourcePacker, SyscallMapping,
};
use nineto5_lang::{Machine, MachineOptions};

// Compile sources from a path (`$NINETO5_HOME/schedules` supplies dependencies).
// Provide the host mapping if the schedule uses named syscalls.
let options = CompileOptions::builder()
    .syscalls(SyscallMapping::new()) // Replace with the host's configured mapping.
    .build()?;
let compiled_package = compile_path_with_options("path/to/schedule.9t5", &options)?;
let mut machine = Machine::from_bytecode_calendar(compiled_package, MachineOptions);
machine.run();

// Or drive the session with an explicit schedule fallback
let package_with_fallback = Compiler::builder()
    .packer(Box::new(
        SourcePacker::from_schedule_path("path/to/schedule.9t5")?
            .with_schedule_loader(HomeScheduleLoader::from_home("/path/to/nineto5/public")),
    ))
    .build()?
    .compile()?;

// Or compile a source schedule with host-provided global schedules.
let mut compiler = Compiler::builder()
    .packer(Box::new(SourcePacker::from_schedule_path("path/to/schedule.9t5")?))
    .build()?;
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

// Pack source without named syscall instructions → serialized `.9t5c` bytes.
// For custom compiler options, configure one options value instead of choosing
// among a growing set of pack function variants.
let bytes = pack_path("path/to/schedule.9t5")?;

let options = PackOptions::builder()
    .include_source_map(false)
    .syscalls(SyscallMapping::new())
    .build()?;
let bytes = pack_path_with_options("path/to/schedule.9t5", &options)?;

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
