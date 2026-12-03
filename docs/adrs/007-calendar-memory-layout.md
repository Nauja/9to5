# ADR 007: Lay out the calendar as typed memory sections

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

The runtime and compiler need a compact, predictable memory image. Using
growing vectors for type descriptors, type spans, and labels would make the
image's size depend on allocation and add overhead. Const-generic capacities
make the section sizes explicit for each calendar image. The `Calendar16k`
layout uses 128 types and 1,024 labels. Original profiles divide their storage
budget equally between the complete ROM image (tables, arena, and metadata)
and dedicated RAM. ROM-heavy and RAM-heavy variants allocate three quarters
to the named side. These bounded layouts are useful for bare-metal targets,
where dynamic allocation and wasted space are costly.

## Decision

Lay out the calendar in sections whose sizes follow its const parameters.
Store type descriptors and their spans first, then parallel label-address and
label-type tables, then the ROM arena, and finally the metadata section. The
metadata stores the entry instruction address (`start_address`). Keeping it
last allows future metadata words to be appended without shifting tables or
code addresses.
The arena contains opcode words and the program map. The program map contains
one calendar address per logical program day and points to that day's first
opcode when it has instructions. A separate const-sized `[U7]` RAM buffer
follows the ROM image in the calendar object, but has an independent address
space.

Code labels contain U14 calendar-word addresses. Value labels contain U14
offsets into the zero-based RAM byte address space. The parallel label-type
table distinguishes these address spaces. RAM capacity is profile-specific:
16,384 bytes for the 16K profile, then 8,192, 4,096, and 2,048 bytes for the
smaller profiles.

Each value in RAM starts with one seven-bit type-index byte followed by payload
bytes. Payload bytes are consecutive across the low and high seven-bit lanes
of calendar words. Type spans count payload bytes and do not include the type
prefix. The stack uses the same prefix-plus-payload byte encoding.

```text
low addresses
┌────────────────────────────────────┐
│ Types       128 words              │  type descriptors
├────────────────────────────────────┤
│ Type spans  128 words              │  value size for each type
├────────────────────────────────────┤
│ Label addresses 1,024 words        │  label index → word or RAM byte offset
├────────────────────────────────────┤
│ Label types 1,024 words            │  address-space/type discriminator
├────────────────────────────────────┤
│ Arena                              │
│   Opcode words                     │  executable instructions
│   Program map                      │  logical day → first opcode address
├────────────────────────────────────┤
│ Metadata  1 word                   │  start_address
└────────────────────────────────────┘
high addresses

separate byte-addressed RAM
┌────────────────────────────────────┐
│ type + payload bytes; stack        │
└────────────────────────────────────┘
```

The selected calendar profile sets the ROM word count, type/label capacities,
and RAM byte capacity. Original profiles split total storage evenly; ROM-heavy
and RAM-heavy variants assign three quarters to the named side. The SCK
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
