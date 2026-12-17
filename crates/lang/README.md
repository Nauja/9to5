# nineto5-lang

The portable 9to5 runtime: compiled calendar memory, the bytecode machine,
typed values, and host-service interfaces. Source parsing and compilation live
in [`nineto5-sck`](../sck/README.md).

## Calendar memory

The machine reads a U14-word ROM image and a separate byte-addressed RAM
through the `Memory` trait. The ROM image contains four-word, eight-byte type
descriptors (U14 tag, U7 payload with one padding byte, U14 span, and a word
containing two separate U7 type-index bytes), label addresses, an opcode
program, and metadata after the
program. The SCK assigns
both indices; arrays with equal element types share their first array's
canonical index regardless of span. Code labels point directly to opcode addresses. The
logical-day program map is stored in package source metadata for tooling. Typed values and the stack live
in dedicated RAM; their addresses are independent of ROM word addresses.
Label-backed RAM values contain payload bytes only; only stack entries carry
an inline type-index byte.

Choose a fixed calendar profile to match the available memory:

Profile names give total ROM-plus-RAM capacity. Base profiles allocate 80% to
ROM and 20% to RAM; larger `Ram` profiles split memory evenly. The `128`
profile uses 59 ROM words and 10 RAM bytes. It has 10 type slots, two label
slots, and 14 program words available.
See the
[memory model guide](../../docs/guide/memory-model.md) for per-profile
capacities.

The SCK's `Vec` package profile stores ROM and RAM in dynamically sized
vectors. The type table remains limited to 128 entries by the U7 type index;
label indexes and ROM/RAM addresses are bounded by U14. Fixed-size runtime
calendars use the profile types below.

```rust
use nineto5_lang::{Calendar, Calendar8k};

let calendar = Calendar8k::new();
assert_eq!(calendar.as_u14_words().len(), Calendar8k::MEMORY_WORDS);
```

## Runtime and host integration

`Machine` executes a compiled memory image and reports `DispatchRequired(id)`
when it reaches a syscall. The host owns a `SyscallHandler`, dispatches the ID
with mutable access to the machine, then returns the result to
`complete_pending_syscall`. This leaves the host free to wait for asynchronous
work before dispatching. The language crate does not assign syscall names or
IDs and does not provide syscall service traits; hosts define those and keep
their compiler mapping aligned with runtime dispatch. The shared builtin
syscall IDs, handlers, I/O services, and embedded memory backends are provided
by `nineto5-host`; `nineto5-cli` builds on that host crate. A `Package`
carries the selected calendar image together with source-map metadata for
tools that need source locations.

The runtime is `no_std` capable. Enable `alloc` for the machine and calendar
types; enable `std` for standard-library host integrations. The `source-map`
feature enables source locations. Embedded SPI and SD-card memory adapters
are provided by [`nineto5-host`](../host/README.md).

## Runtime benchmark

Run the dependency-free interpreter baseline from the repository root:

```sh
cargo bench -p nineto5-lang --bench runtime
```

It executes a fixed `BookData` instruction stream on `Calendar32k` and reports
the median time per instruction and throughput across five samples. This is a
repeatable baseline for comparing runtime changes, not a substitute for
measuring representative programs on the target host.

## License

MIT. See the repository [license text](../../LICENSE).
