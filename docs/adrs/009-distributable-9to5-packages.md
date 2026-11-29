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
every U14 word in the selected calendar image in little-endian order. If
source-map support is enabled, a four-byte payload length and the
postcard-encoded source map follow the image. The source-map fields are
omitted when that feature is disabled. All calendar words are written,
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
...     1 byte    calendar type: 0 = Calendar16k, 1 = Calendar8k, 2 = Calendar4k, 3 = Calendar2k
...     variable  complete calendar image: memory_words U14 words, little-endian
...     4 bytes   source-map payload size, unsigned little-endian (when enabled)
...     variable  source-map payload (postcard; when enabled)
```

The calendar image itself is the selected profile's complete fixed-size U14
word image. Its sections are laid out as follows:

```text
lower addresses
┌───────────────────────────────────┐
│ Calendar metadata  2 words        │  start_address, rom_end
├───────────────────────────────────┤
│ Type descriptors                  │  profile-defined fixed capacity
├───────────────────────────────────┤
│ Type spans                        │  one U14 per type-table entry
├───────────────────────────────────┤
│ Label-to-calendar-day table       │  profile-defined fixed capacity
├───────────────────────────────────┤
│ Arena                             │  opcodes, ROM, then RAM
└───────────────────────────────────┘
higher addresses
```

Within the arena, opcode words are followed by the ROM program map and then
RAM. `rom_end` is the absolute word address where RAM begins. The image
section is exactly `memory_words × 2` bytes for its calendar type. A
source-map-enabled package appends a four-byte payload length and the
postcard-encoded source map; without source-map support the image ends there.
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
