# ADR 007: Lay out the calendar as typed memory sections

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

The runtime and compiler need a compact, predictable memory image. Using
growing vectors for type descriptors and labels would make the
image's size depend on allocation and add overhead. Const-generic capacities
make the section sizes explicit for each calendar image. The `Calendar16k`
layout uses 128 types and 1,024 labels. Base profiles allocate 80% of storage
to the complete ROM image (tables, program, and metadata) and 20% to dedicated
RAM; larger RAM profiles split storage evenly. The `128` profile is rebalanced
to fit its required type table. These bounded layouts are useful
for bare-metal targets, where dynamic allocation and wasted space are costly.

## Decision

Lay out the calendar in sections whose sizes follow its const parameters.
Store eight-byte type descriptors first, then parallel label-address and
label-type tables, then the ROM program, and finally the metadata section. Each
descriptor occupies eight bytes: U14 tag, U7 payload with a padding byte,
U14 value span, and two separate seven-bit type-index bytes. The index bytes
share a 16-bit storage slot and are not interpreted as one U14 value. The SCK
assigns both indices. For arrays, the canonical index
points to the first array with the same element type, regardless of span.
The first nine descriptors are always the built-ins `Label`, `Bool`, `Char`,
`U7`, `I7`, `U14`, `I14`, `F14`, and `Type`, at fixed indices 0 through 8;
composite and custom types follow them.
Metadata stores the entry
instruction address (`start_address`). Keeping it last allows future metadata
words to be appended without shifting tables or code addresses.
The program contains opcode words. The source map contains one calendar address
per logical program day and points to that day's first opcode when it has
instructions. A separate const-sized `[U7]` RAM buffer follows the ROM image in
the calendar object, but has an independent address space.

Code labels contain U14 calendar-word addresses. Value labels contain U14
offsets into the zero-based RAM byte address space. The parallel label-type
table distinguishes these address spaces. RAM capacity is profile-specific:
16,384 bytes for the 16K profile, then 8,192, 4,096, and 2,048 bytes for the
smaller profiles.

Value labels point directly to payload bytes; the parallel label-type table
provides their types. Label-backed RAM stores no type-index prefix. Payload
bytes are consecutive across the low and high seven-bit lanes of calendar
words. Type spans count payload bytes. Stack values add a seven-bit type-index
prefix before their payload.

```text
low addresses
┌────────────────────────────────────┐
│ Types       512 words              │  128 eight-byte descriptors
├────────────────────────────────────┤
│ Label addresses 1,024 words        │  label index → word or RAM byte offset
├────────────────────────────────────┤
│ Label types 1,024 words            │  address-space/type discriminator
├────────────────────────────────────┤
│ Program                            │  executable opcode words
├────────────────────────────────────┤
│ Metadata  1 word                   │  start_address
└────────────────────────────────────┘
high addresses

separate byte-addressed RAM
┌────────────────────────────────────┐
│ value payloads; typed stack        │
└────────────────────────────────────┘
```

The selected calendar profile sets the ROM word count, type/label capacities,
and RAM byte capacity. Base profiles allocate 80% to ROM and 20% to RAM, while
larger RAM profiles split storage evenly. The SCK
resolves code and value labels in their respective address spaces.

## Consequences

- Type lookup, label resolution, program execution, and data access have
  predictable boundaries in the calendar image.
- The runtime uses calendar-word addresses for code and byte offsets for data,
  with each label's type identifying its address space.
- The SCK must keep section sizes and addresses consistent when it links
  schedules into the final calendar.
- Type and label counts are bounded by the capacities selected for the
  calendar instead of growing dynamically.
- Fixed tables and contiguous regions reduce allocation overhead and wasted
  space, supporting the goal of running on bare-metal hardware.
