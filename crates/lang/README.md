# nineto5-lang

The portable 9to5 runtime: compiled calendar memory, the bytecode machine,
typed values, and host-service interfaces. Source parsing and compilation live
in [`nineto5-sck`](../sck/README.md).

## Calendar memory

The machine reads a U14-word memory image through the `Memory` trait. A
calendar starts with entry and ROM-boundary metadata, followed by type
descriptors, type spans, label addresses, and the arena. The arena contains
bytecode, the program map, and writable data. `rom_end` marks the boundary
between read-only program data and writable memory. Data bytes use the low
seven bits of their U14 words; typed data also uses the upper seven bits to
store a type index, resolved through the type table.

Choose a fixed calendar profile to match the available memory:

| Profile | Total U14 words | Type slots | Label slots |
| --- | ---: | ---: | ---: |
| `Calendar2k` | 2,048 | 64 | 256 |
| `Calendar4k` | 4,096 | 128 | 512 |
| `Calendar8k` | 8,192 | 128 | 1,024 |
| `Calendar16k` | 16,384 | 128 | 1,024 |

```rust
use nineto5_lang::{Calendar, Calendar4k};

let calendar = Calendar4k::new();
assert_eq!(calendar.as_u14_words().len(), Calendar4k::MEMORY_WORDS);
```

## Runtime and host integration

`Machine` executes a compiled memory image and delegates I/O, GPIO, and
unrecognized syscall IDs to host services. The crate includes default/null
services, optional standard I/O and UART adapters, and an RP2040 HAL GPIO
adapter behind the corresponding features. A `Package` carries the selected
calendar image together with source-map metadata for tools that need source
locations.

The runtime is `no_std` capable. Enable `alloc` for the machine and calendar
types; enable `std` for standard-library host services. The `source-map`,
`uart`, `gpio`, and `spi` features enable their respective integrations.

## License

MIT. See the repository [license text](../../LICENSE).
