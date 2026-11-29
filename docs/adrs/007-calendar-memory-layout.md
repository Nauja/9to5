# ADR 007: Lay out the calendar as typed memory sections

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

The runtime and compiler need a compact, predictable memory image. Using
growing vectors for type descriptors, type spans, and labels would make the
image's size depend on allocation and add overhead. Const-generic capacities
make the section sizes explicit for each calendar image. The `Calendar16k`
layout uses 128 types and 1,024 labels, with the arena using the remaining
words. The compiler also supports 2K, 4K, and 8K profiles with smaller or
matching type and label capacities. These bounded layouts are useful for
bare-metal targets, where dynamic allocation and wasted space are costly.

## Decision

Lay out the calendar in sections whose sizes follow its const parameters.
Two metadata words come first: the entry instruction address (`start_address`)
and the exclusive end of ROM / start of RAM (`rom_end`). The type descriptors and
their spans follow, then the label-index table, then the shared arena. The
arena contains opcode words, the ROM program map, and writable RAM values, in
that order. The program map contains one calendar address per logical program
day and points to that day's first opcode when it has instructions.

Each calendar address stores one 14-bit word. For a typed data value, the first
word stores its type-table index in the high seven bits and its first value
cell in the low seven bits. Later words of a multi-cell value store subsequent
cells in their low seven bits. Type spans describe how many words the value
uses.

```text
low addresses
┌────────────────────────────────────┐
│ Metadata  2 words                  │  start_address, rom_end
├────────────────────────────────────┤
│ Types       128 words              │  type descriptors
├────────────────────────────────────┤
│ Type spans  128 words              │  value size for each type
├────────────────────────────────────┤
│ Labels    1,024 words              │  label index → calendar address
├────────────────────────────────────┤
│ Arena                              │
│   Opcode words                     │  executable instructions
│   Program map                      │  logical day → first opcode address
│   RAM / typed values               │  first word: type + first cell
│                                    │  later words: value cells
└────────────────────────────────────┘
high addresses
```

The selected calendar profile sets the total word count and type/label
capacities. ROM and RAM are contiguous arena regions; the SCK lays them out
and resolves labels to their final addresses before emitting the calendar.

## Consequences

- Type lookup, label resolution, program execution, and data access have
  predictable boundaries in the calendar image.
- The runtime can treat calendar storage as 14-bit words while interpreting
  each section according to its role.
- The SCK must keep section sizes and addresses consistent when it links
  schedules into the final calendar.
- Type and label counts are bounded by the capacities selected for the
  calendar instead of growing dynamically.
- Fixed tables and contiguous regions reduce allocation overhead and wasted
  space, supporting the goal of running on bare-metal hardware.
