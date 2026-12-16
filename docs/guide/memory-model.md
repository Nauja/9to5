# Memory model

A calendar has a fixed U14-word ROM image and separate byte-addressed RAM.
ROM words carry two seven-bit cells. RAM is a const-sized `[U7]` buffer with
addresses independent of ROM word addresses. Profile names give total memory:
base profiles allocate 80% to ROM and 20% to RAM, and larger `ram` profiles
split capacity evenly. The `128` profile is rebalanced to fit its required type
table.

```text
lower addresses
┌────────────────────────────────────┐
│ Type descriptors         4N words  │  eight-byte descriptor per type index
├────────────────────────────────────┤
│ Label addresses          L words   │  word addresses or RAM byte offsets
├────────────────────────────────────┤
│ Label types              L words   │  address-space/type for each label
├────────────────────────────────────┤
│ Program                            │
│   Opcode words                     │  compiled instructions
├────────────────────────────────────┤
│ Metadata                 1 word    │  program start
└────────────────────────────────────┘
higher addresses

Source map metadata
┌────────────────────────────────────┐
│ Program map                        │  logical day → first opcode address
└────────────────────────────────────┘

separate RAM, zero-based byte addresses
┌────────────────────────────────────┐
│ Label-backed value payloads        │  payload only; label table supplies type
├────────────────────────────────────┤
│ Stack entries                      │  one type-index byte + payload
└────────────────────────────────────┘
```

Code addresses and calendar capacities are measured in U14 words. RAM data
addresses are zero-based U14 byte offsets into the dedicated RAM buffer. RAM
capacity is a separate const parameter from the ROM profile.

The examples below show the shape of the `info` output. Exact ROM addresses
depend on the selected profile because table capacities change between
profiles; RAM offsets are independent of those addresses.

## Metadata

The metadata section follows the ROM program and stores the program start
address. Keeping it at the end lets future metadata fields be added without
shifting the type tables or code addresses. The compiler produces valid
instruction addresses within the ROM program, so the calendar does not need a
runtime ROM boundary. Writable typed values live in the separate RAM buffer.

The metadata section currently contains one word and does not grow with the
program. Future metadata fields can be added after the existing section.

```text
└── Metadata: start_address (after the program)
```

## Type descriptors

The first nine descriptors are always emitted at fixed indices in this order:
`Label`, `Bool`, `Char`, `U7`, `I7`, `U14`, `I14`, `F14`, and `Type`. Their
assigned and canonical indices are each their table index. This keeps the
language API's built-in type indices stable, including for built-ins unused by
the program. The SCK appends configured host built-ins, then interns used
composite and source-defined types. Each
four-word entry stores its U14 tag and payload, payload span, and a word
containing separate U7 assigned and canonical type indices. For arrays, the
canonical index points to the first array with the same element type,
regardless of span. The host's syscall mapping can reference types consumed or
returned by its handlers; the primitive descriptors are already in the fixed
prefix. SCK does not include a builtin syscall list. Unused capacity slots are
marked empty.

The profile sets a hard maximum on distinct types. Compilation can exceed this
limit even if the label table and program still have free space. Keeping this
table fixed avoids growing type metadata at runtime and makes the maximum
lookup cost known in advance.

The `info --types` output includes the nine primitives, configured host
built-ins, and types used by the program beneath the ROM subsection:

```text
├── ROM: used ROM address range
│   └── Types: built-in and declared type descriptors
```

## Type spans

Each descriptor is four U14 words (eight bytes): a U14 tag, a U7 payload and
padding byte, a U14 payload span, and a word containing two separate U7
type-index bytes. The last word stores two independent indices, not one U14
numeric value. Primitive spans are defined by their type; array and record
descriptors carry their payload span. The runtime
reads the descriptor by type index and gets its span from that same entry, so
there is no separate span table.

The type listing shows each type's span, as in `Point 2B`:

```text
│   ├── 9 Point 2B
│   └── 10 Point* 2B
```

## Label table

Each label index maps to an address and has a matching type entry. Code labels
point to U14 words in the program image; value labels point to U14 byte offsets
in RAM. The type entry distinguishes the two address spaces.

The label capacity is a hard limit on the number of labels in the linked
program. Each slot uses one U14 word for its address and one for its type,
regardless of how much data the label names. Unused slots remain reserved in
the fixed layout.

For the `Records` program, `info --labels` shows the code and value labels
beneath the ROM subsection:

```text
├── ROM: used ROM address range
│   └── Labels: code labels point into ROM; value labels point into RAM
```

## Program

The program holds the executable opcode words. Opcode words encode instructions and
their operands. As in bytecode-based runtimes such as Lua, execution uses
compiled instructions instead of interpreting the source text or a syntax
tree. This keeps the executable representation compact and practical to embed
in a host program. Code labels point directly to their first opcode, so runtime
execution does not need a program map. The SCK keeps the logical-day-to-opcode
map in source metadata for display and tooling.

Data labels point directly to payload bytes; their type comes from the
label-type table, so label-backed RAM values have no type-index prefix. Payload
bytes occupy consecutive U7 RAM elements. RAM addresses are zero-based and
profile-specific. The stack grows down from the exclusive end of the RAM buffer
and stores a type-index byte before each stack value.

Instructions use the ROM program capacity. Logical program days and their
opcode mapping use source metadata; typed data and the stack use the separate
RAM capacity.

The detailed `--full` output reports the ROM and RAM ranges separately:

```text
├── ROM: program, types, labels, and metadata
└── RAM: value payloads and typed stack
```

## Calendar profile limits

Every profile uses the same one-word metadata section after the program. Each
profile name gives the total ROM-plus-RAM capacity. Base profiles allocate 80%
to ROM and 20% to RAM; larger `ram` profiles split capacity evenly. The `128`
layout is rebalanced as shown below. ROM byte allocations are rounded
down to an even number so they contain whole U14 words. ROM word counts include
metadata, type and label tables, and the program:

| Calendar type | ROM U14 words | ROM bytes | Type slots | Label slots | Program words | RAM bytes | Total storage |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `128` | 59 | 118 | 10 | 2 | 14 | 10 | 128 B |
| `256` | 102 | 204 | 10 | 8 | 45 | 52 | 256 B |
| `ram256` | 64 | 128 | 10 | 3 | 17 | 128 | 256 B |
| `512` | 204 | 408 | 16 | 16 | 107 | 104 | 512 B |
| `ram512` | 128 | 256 | 10 | 8 | 71 | 256 | 512 B |
| `1k` | 409 | 818 | 16 | 32 | 280 | 206 | 1 KiB |
| `ram1k` | 256 | 512 | 16 | 16 | 159 | 512 | 1 KiB |
| `2k` | 819 | 1,638 | 32 | 64 | 562 | 410 | 2 KiB |
| `ram2k` | 512 | 1,024 | 16 | 32 | 383 | 1,024 | 2 KiB |
| `4k` | 1,638 | 3,276 | 64 | 256 | 869 | 820 | 4 KiB |
| `ram4k` | 1,024 | 2,048 | 64 | 128 | 511 | 2,048 | 4 KiB |
| `8k` | 3,276 | 6,552 | 128 | 512 | 1,739 | 1,640 | 8 KiB |
| `ram8k` | 2,048 | 4,096 | 128 | 256 | 1,023 | 4,096 | 8 KiB |
| `16k` | 6,553 | 13,106 | 128 | 1,024 | 3,992 | 3,278 | 16 KiB |
| `ram16k` | 4,096 | 8,192 | 128 | 512 | 2,559 | 8,192 | 16 KiB |
| `32k` | 13,107 | 26,214 | 128 | 1,024 | 10,546 | 6,554 | 32 KiB |
| `ram32k` | 8,192 | 16,384 | 128 | 1,024 | 5,631 | 16,384 | 32 KiB |
| `vec` | Dynamic | Dynamic | 128 max | U14-bounded | U14-bounded | 16,384 max | Dynamic |

The `128` profile has 10 type slots, two label slots, 14 program words, and
10 RAM bytes. This allocation is an exception to the even split used by the
larger `ram` profiles.

Every other fixed profile has at least three label slots. Profiles with at
least ten type slots support at least one additional type. The host supplies
the nine primitive descriptors and assigns their table indices, along with any
configured host built-ins. Used composite and source-defined types follow the
configured entries. Each ROM
word uses two bytes, including table and program words. Type, label, and program
limits are independent constraints: a calendar may exhaust one table while
space remains in the others. `ram32k` uses the full 16 KiB U14 RAM address
range; the stack pointer is capped at the maximum U14 value.

The `info` summary reports total memory use, ROM and RAM use, and type and
label usage. It does not print the selected profile name.

The table includes `vec`, which allocates type, label, and program sections dynamically for a
compiled package. It supports 128 type entries maximum, and U14 bounds on label indexes and
ROM/RAM addresses. Its ROM and total storage depend on the compiled program;
it does not reserve a fixed-capacity profile split.

Each profile divides its fixed budget among the tables and program. A
smaller profile uses less fixed memory and can suit a small embedded target,
but allows fewer types, labels, instructions, program days, and data values. A
larger profile reserves more memory and raises those limits. Because the
chosen calendar has a fixed footprint, an embedding host can select the size
that fits its available memory instead of paying for a dynamically growing
image.
