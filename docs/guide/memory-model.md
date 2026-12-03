# Memory model

A calendar has a fixed U14-word ROM image and separate byte-addressed RAM.
ROM words carry two seven-bit cells. RAM is a const-sized `[U7]` buffer with
addresses independent of ROM word addresses. Profile names give total memory:
base profiles allocate 80% to ROM and 20% to RAM, and `ram` profiles split
capacity evenly.

```text
lower addresses
┌────────────────────────────────────┐
│ Type descriptors         N words   │  one per type index
├────────────────────────────────────┤
│ Type spans               N words   │  one per type index
├────────────────────────────────────┤
│ Label addresses          L words   │  word addresses or RAM byte offsets
├────────────────────────────────────┤
│ Label types              L words   │  address-space/type for each label
├────────────────────────────────────┤
│ Arena                              │
│   Opcode words                     │  compiled instructions
│   Program map                      │  one word per logical program day
├────────────────────────────────────┤
│ Metadata                 1 word    │  program start
└────────────────────────────────────┘
higher addresses

separate RAM, zero-based byte addresses
┌────────────────────────────────────┐
│ Type-index byte, payload bytes ... │  packed U7 values and stack
└────────────────────────────────────┘
```

Code addresses and calendar capacities are measured in U14 words. RAM data
addresses are zero-based U14 byte offsets into the dedicated RAM buffer. RAM
capacity is a separate const parameter from the ROM profile.

The examples below show the shape of the `info` output. Exact ROM addresses
depend on the selected profile because table capacities change between
profiles; RAM offsets are independent of those addresses.

## Metadata

The metadata section follows the ROM arena and stores the program start
address. Keeping it at the end lets future metadata fields be added without
shifting the type tables or code addresses. The compiler produces valid
instruction addresses within the ROM arena, so the calendar does not need a
runtime ROM boundary. Writable typed values live in the separate RAM buffer.

The metadata section currently contains one word and does not grow with the
program. Future metadata fields can be added after the existing section.

```text
└── Metadata: start_address (after the arena)
```

## Type descriptors

The descriptor table assigns a type index to each built-in or composite type.
The first nine slots are reserved for built-in types; arrays, pointers, and
records use the remaining slots. One slot represents one distinct type, so
reusing a type does not need another entry. The fixed table makes type lookup
bounded and predictable at runtime.

The profile sets a hard maximum on distinct types. Compilation can exceed this
limit even if the label table and arena still have free space. Keeping this
table fixed avoids growing type metadata at runtime and makes the maximum
lookup cost known in advance.

The `info --types` output includes the built-ins and the types declared by the
program beneath the ROM subsection:

```text
├── ROM: used ROM address range
│   └── Types: built-in and declared type descriptors
```

## Type spans

Each type index has a corresponding span word. It records how many payload
bytes a value of that type occupies, allowing the runtime to advance across
arrays, records, and other multi-byte values without recalculating their layouts. A
separate table keeps this lookup direct: the type index selects both its
descriptor and its span.

The span table has exactly as many entries as the descriptor table. It cannot
grow independently, and every available type slot consumes one word in each
table even when that type is not used by a value. This spends a small, fixed
amount of space so the runtime can find a value's size directly from its type
index.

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

## Shared arena

The arena holds the variable-sized parts of the image in order: opcode words
and the program map. Opcode words encode instructions and
their operands. As in bytecode-based runtimes such as Lua, execution uses
compiled instructions instead of interpreting the source text or a syntax
tree. This keeps the executable representation compact and practical to embed
in a host program. The program map uses one word per logical program day and
points each day to its first opcode. Together these form the program image.

Data labels reserve one type-index byte followed by their payload bytes.
Payload bytes occupy consecutive U7 RAM elements. RAM addresses are zero-based
and profile-specific. The stack grows down from the exclusive end of the RAM
buffer and uses the same type-prefix encoding.

Instructions and logical program days share the ROM arena capacity. Typed data
and the stack use the separate RAM capacity.

The detailed `--full` output reports these ranges separately:

```text
├── ROM: program, program map, types, labels, and metadata
└── RAM: typed values and stack
```

## Calendar profile limits

Every profile uses the same one-word metadata section after the arena. Each profile name gives the total ROM-plus-RAM capacity. Base profiles allocate 80% to ROM and 20% to RAM, and `ram` profiles split capacity evenly. ROM byte allocations are rounded down to an even number so they contain whole U14 words. ROM word counts include metadata, type and label tables, and the shared arena:

| Calendar type | ROM U14 words | Type slots | Custom type slots | Label slots | Shared arena words | RAM bytes | Total storage |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `128` | 51 | 10 | 1 | 8 | 14 | 26 | 128 B |
| `ram128` | 32 | 10 | 1 | 2 | 7 | 64 | 128 B |
| `256` | 102 | 10 | 1 | 8 | 65 | 52 | 256 B |
| `ram256` | 64 | 10 | 1 | 2 | 39 | 128 | 256 B |
| `512` | 204 | 16 | 7 | 16 | 139 | 104 | 512 B |
| `ram512` | 128 | 10 | 1 | 8 | 91 | 256 | 512 B |
| `1k` | 409 | 16 | 7 | 32 | 312 | 206 | 1 KiB |
| `ram1k` | 256 | 16 | 7 | 16 | 191 | 512 | 1 KiB |
| `2k` | 819 | 32 | 23 | 64 | 626 | 410 | 2 KiB |
| `ram2k` | 512 | 16 | 7 | 32 | 415 | 1,024 | 2 KiB |
| `4k` | 1,638 | 64 | 55 | 256 | 997 | 820 | 4 KiB |
| `ram4k` | 1,024 | 64 | 55 | 128 | 639 | 2,048 | 4 KiB |
| `8k` | 3,276 | 128 | 119 | 512 | 1,995 | 1,640 | 8 KiB |
| `ram8k` | 2,048 | 128 | 119 | 256 | 1,279 | 4,096 | 8 KiB |
| `16k` | 6,553 | 128 | 119 | 1,024 | 4,248 | 3,278 | 16 KiB |
| `ram16k` | 4,096 | 128 | 119 | 512 | 2,815 | 8,192 | 16 KiB |
| `32k` | 13,107 | 128 | 119 | 1,024 | 10,802 | 6,554 | 32 KiB |
| `vec` | Dynamic | 128 max | 119 max | U14-bounded | U14-bounded | 16,384 max | Dynamic |

The smallest profiles are omitted when their ROM allocation cannot hold the
required metadata and tables. Even the minimum profile needs 50 bytes of ROM
for the metadata, nine built-in types, one custom type, and two labels; a fixed
executable profile also needs at least one arena word. This is why `16`, `32`,
and `64` are unavailable: the 64-byte profile leaves room for only one
instruction. The half-ROM `ram16`, `ram32`, and `ram64` profiles are also
unavailable because their ROM allocations cannot hold the minimum tables.

Every fixed profile supports at least one custom type and two labels. The custom type slots are the type slots left after the nine built-in types. Each ROM word uses two bytes, including table and arena words. Type, label, and arena limits are independent constraints: a calendar may exhaust one table while space remains in the others. `ram32k` is unavailable because a 50/50 split would require 16 KiB RAM, the full U14 RAM address range.

The `info` summary reports total memory use, ROM and RAM use, and type and
label usage. It does not print the selected profile name.

The table includes `vec`, which allocates type, label, and arena sections dynamically for a
compiled package. It supports 128 type entries maximum (119
custom types after the nine built-ins), and U14 bounds on label indexes and
ROM/RAM addresses. Its ROM and total storage depend on the compiled program;
it does not reserve a fixed-capacity profile split.

Each profile divides its fixed budget among the tables and shared arena. A
smaller profile uses less fixed memory and can suit a small embedded target,
but allows fewer types, labels, instructions, program days, and data values. A
larger profile reserves more memory and raises those limits. Because the
chosen calendar has a fixed footprint, an embedding host can select the size
that fits its available memory instead of paying for a dynamically growing
image.
