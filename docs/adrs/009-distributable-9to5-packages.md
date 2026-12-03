# ADR 009: Package schedules as distributable `.9t5c` files

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

Schedule dependencies may not be installed on the recipient's machine. A distributable artifact needs to include those sources and be identifiable as a 9to5 schedule.

## Decision

Provide a pack utility that **compiles** the program and its recursively
referenced schedules into an in-memory [`Calendar`] image, then
serializes it as a `.9t5c` package. The package starts with the `9T5C` magic,
then the producing language version string and calendar type, followed by
every U14 word in the selected ROM image in little-endian order, the
profile-sized RAM byte array, and optionally source-map data. The source-map
fields are omitted when that feature is disabled. All ROM words are written,
including zero-valued words.

The serialized `Package` has a `version` string containing the producing
`nineto5-lang` crate version (`CARGO_PKG_VERSION`, currently `0.1.0`). The
header stores its UTF-8 byte length in one byte, so the string is limited to
255 bytes.

```text
offset  size      field
0       4 bytes   magic: "9T5C"
4       1 byte    `nineto5-lang` version string length (bytes)
5       variable  `nineto5-lang` version string (UTF-8)
...     1 byte    calendar type: 0 = Calendar16k, 1 = Calendar8k, 2 = Calendar4k, 3 = Calendar2k, 4 = CalendarRom16k, 5 = CalendarRom8k, 6 = CalendarRom4k, 7 = CalendarRom2k, 8 = CalendarRam8k, 9 = CalendarRam4k, 10 = CalendarRam2k, 11 = CalendarVec, 12 = Calendar128, 13 = Calendar256, 14 = Calendar512, 15 = Calendar1k, 16 = CalendarRom128, 17 = CalendarRam128, 18 = CalendarRom256, 19 = CalendarRam256, 20 = CalendarRom512, 21 = CalendarRam512, 22 = CalendarRom1k, 23 = CalendarRam1k
...     variable  ROM image: memory_words U14 words, little-endian
...     2 bytes    RAM byte length, unsigned little-endian
...     variable  dedicated RAM bytes (profile-sized)
...     4 bytes   source-map payload size, unsigned little-endian (when enabled)
...     variable  source-map payload (postcard; when enabled)
```

The original profile names are the capacity in bytes of both ROM and RAM.
Thus `16k` contains 8,192 U14 ROM words (16 KiB) and 16 KiB RAM, for 32 KiB
total. `rom` and `ram` variants preserve the total and assign three quarters
to the named side. The ROM image contains:

```text
lower addresses
┌───────────────────────────────────┐
│ Type descriptors                  │  profile-defined fixed capacity
├───────────────────────────────────┤
│ Type spans                        │  one U14 per type-table entry
├───────────────────────────────────┤
│ Label-to-calendar-day table       │  profile-defined fixed capacity
├───────────────────────────────────┤
│ Label type table                  │  address-space/type for each label
├───────────────────────────────────┤
│ Shared arena                      │  opcodes and program map
├───────────────────────────────────┤
│ Calendar metadata  1 word         │  start_address
└───────────────────────────────────┘
higher addresses
```

After the ROM image, the package stores a two-byte RAM length and the dedicated
RAM bytes. ROM word addresses and RAM byte addresses are independent. The ROM
section is exactly `memory_words × 2` bytes for its calendar type. A
source-map-enabled package then appends a four-byte payload length and the
postcard-encoded source map; without source-map support the package ends after
RAM.
The decoder accepts legacy numeric package versions 1 and 5 and reports their
producer version as `unknown`. New packages carry the language crate version
string in place of that numeric version field. The decoder requires the
`9T5C` magic and rejects unmarked calendar images, since the calendar profile
cannot be inferred safely without the header.

The CLI loads a `.9t5c` by deserializing the package and constructing a
`Machine` via `Machine::from_bytecode_calendar` (no compile-on-run).

## Consequences

- A program and its schedule dependencies can be distributed as one file.
- Recipients can run a `.9t5c` package through the CLI without separately
  installing its packaged schedules and without compiling at run time.
- The `.9t5c` extension identifies a versioned calendar image with a fixed
  header and optional source-map metadata.
