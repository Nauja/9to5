# nineto5-lang

The portable 9to5 runtime: compiled calendar memory, the bytecode machine,
typed values, and host-service interfaces. Source parsing and compilation live
in [`nineto5-sck`](../sck/README.md).

## Calendar memory

The machine reads a U14-word ROM image and a separate byte-addressed RAM
through the `Memory` trait. The ROM image contains four-byte type descriptors
(tag, payload, and U14 span), label addresses, an opcode program, and metadata
after the program. Code labels point directly to opcode addresses. The
logical-day program map is stored in package source metadata for tooling. Typed values and the stack live
in dedicated RAM; their addresses are independent of ROM word addresses.

Choose a fixed calendar profile to match the available memory:

Profile names give total ROM-plus-RAM capacity. Base profiles allocate 80% to ROM and 20% to RAM, `Ram` profiles split memory evenly. Every fixed profile supports at least one custom type and two labels. See the [memory model guide](../../docs/guide/memory-model.md) for per-profile capacities.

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
work before dispatching. The crate includes standard and null time services,
default I/O, an embedded-io reader, and an RP2040 HAL GPIO adapter behind the
`embedded` feature. A `Package` carries the selected calendar image
together with source-map metadata for tools that need source locations.

The runtime is `no_std` capable. Enable `alloc` for the machine and calendar
types; enable `std` for standard-library host services. The `source-map`
feature enables source locations. The `embedded` feature enables the
embedded-hal GPIO and SPI adapters, SD-card support, and the embedded-io reader.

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
