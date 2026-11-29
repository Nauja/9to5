# Memory model

A calendar is a fixed-size address space of U14 words. Each word carries two
seven-bit cells. Metadata, type information, label addresses, instructions,
and writable data all live in this address space. The sections at the top have
fixed capacities; the remaining words are shared by the program and its data.
These limits make each profile's memory footprint predictable, which helps
9to5 fit bare-metal devices and embed cleanly inside a host program.

```text
lower addresses
┌────────────────────────────────────┐
│ Metadata                 2 words   │  program start, rom_end
├────────────────────────────────────┤
│ Type descriptors         N words   │  one per type index
├────────────────────────────────────┤
│ Type spans               N words   │  one per type index
├────────────────────────────────────┤
│ Label table              L words   │  label index → calendar address
├────────────────────────────────────┤
│ Arena                              │
│   Opcode words                     │  compiled instructions
│   Program map                      │  one word per logical program day
│   Writable data                    │  typed values
└────────────────────────────────────┘
higher addresses
```

All addresses and capacities below are measured in U14 words. The selected
calendar profile fixes the capacities of the metadata and tables.

<!-- example: docs/data-types/records.9t5 -->

The full output below was captured by running
`9to5-sck info --full public/examples/docs/data-types/records.9t5`. It shows
the sections populated by that real program; shorter excerpts appear under
their corresponding sections below.

```text
name: Records
calendar: 16k
size: 96 / 32768 B (0.29%)
types: 11 / 128 (8.59%)
labels: 2 / 1024 (0.20%)
schedules:
  - Records
    start: 0x0502
    size: 52 / 96 B (54.17%)


Memory: 1304 / 16384 U14 words used (7.96%; arena 22/15102)
|-- 0x0000-0x0001 Metadata (0.01%):
|   |-- start_address 0x0502
|   `-- rom_end 0x0516
|-- 11/128 Types (8.59%):
|   |-- 0 label 2B
|   |-- 1 bool 1B
|   |-- 2 char 1B
|   |-- 3 u7 1B
|   |-- 4 i7 1B
|   |-- 5 u14 2B
|   |-- 6 i14 2B
|   |-- 7 f14 2B
|   |-- 8 type 2B
|   |-- 9 Point 2B
|   `-- 10 Point* 2B
|-- 2/1024 Labels (0.20%):
|   |-- 0 label Start -> 0x0502
|   `-- 1 Point Position -> 0x0516
|-- 0x0502-0x0513 Program (0.12%):
|   |-- 0x0502 on Position.x [OnExtended(RecordField), LabelBase(0x0001), Stop; Type(3)]
|   |-- 0x0507 book 12 [BookImmediate(U14), U14(12)]
|   |-- 0x050A shelve &Position [ShelveExtended(RecordField), LabelBase(0x0001), Reference, Stop; Type(10)]
|   `-- 0x0510 println [DispatchSyscall(10)]
|-- 0x0514-0x0515 ROM (0.01%):
|   |-- 0x0000 on Position.x [CalendarDay(0x0502)]
|   |-- 0x0001  [CalendarDay(0x0512)]
|   `-- 0x0502 label Records.Start
|-- 0x0516-0x0517 RAM (0.01%):
|   `-- 0x0516 Point Records.Position
```

## Metadata

The first two words store the program start address and `rom_end`. `rom_end` is
the absolute address at which writable data begins, after the opcode words and
program map. Keeping these boundaries in fixed metadata lets the runtime find
the entry point and distinguish program memory from writable values without
searching the arena.

The metadata size is always two words. These fields do not grow with the
program, so they cannot be used to store extra per-program information.

```text
|-- 0x0000-0x0001 Metadata (0.01%):
|   |-- start_address 0x0502
|   `-- rom_end 0x0516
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
program:

```text
|-- 11/128 Types (8.59%):
|   |-- 0 label 2B
|   |-- 1 bool 1B
|   |-- ...
|   |-- 9 Point 2B
|   `-- 10 Point* 2B
```

## Type spans

Each type index has a corresponding span word. It records how many U14 words a
value of that type occupies, allowing the runtime to advance across arrays,
records, and other multiword values without recalculating their layouts. A
separate table keeps this lookup direct: the type index selects both its
descriptor and its span.

The span table has exactly as many entries as the descriptor table. It cannot
grow independently, and every available type slot consumes one word in each
table even when that type is not used by a value. This spends a small, fixed
amount of space so the runtime can find a value's size directly from its type
index.

The type listing shows each type's span, as in `Point 2B`:

```text
|   |-- 9 Point 2B
|   `-- 10 Point* 2B
```

## Label table

Each label index maps to one absolute calendar address. Code labels point into
the program image; value labels point to writable data. Fixed indices make a
label reference a compact, direct lookup.

The label capacity is a hard limit on the number of labels in the linked
program. Each slot costs one U14 word regardless of how much data the label
names, and unused slots remain reserved in the fixed layout. The direct table
lookup keeps label references compact and predictable; adding labels beyond
the profile requires choosing a profile with more slots.

For the `Records` program, `info --labels` shows the code and value labels:

```text
|-- 2/1024 Labels (0.20%):
|   |-- 0 label Start -> 0x0502
|   `-- 1 Point Position -> 0x0516
```

## Shared arena

The arena holds the variable-sized parts of the image in order: opcode words,
the program map, then writable data. Opcode words encode instructions and
their operands. As in bytecode-based runtimes such as Lua, execution uses
compiled instructions instead of interpreting the source text or a syntax
tree. This keeps the executable representation compact and practical to embed
in a host program. The program map uses one word per logical program day and
points each day to its first opcode. Together these form the program image;
`rom_end` marks where its writable data begins.

Data labels reserve words according to their type spans. A typed value stores
its type index in the high seven bits of its first word and its first value
cell in the low seven bits; later words store additional cells. This packs
type information with the first value cell while retaining the declared type.

All three arena regions share one capacity. More instructions or logical
program days leave fewer words for data, and larger typed values consume more
of the remaining space. There are no separate arena quotas for code and data;
the complete image must fit within the selected profile.

The `--arena` output reports these ranges separately:

```text
|-- 0x0502-0x0513 Program (0.12%):
|-- 0x0514-0x0515 ROM (0.01%):
|-- 0x0516-0x0517 RAM (0.01%):
```

## Calendar profile limits

Every profile uses the same two-word metadata prefix. The `2k`, `4k`, `8k`, and
`16k` names refer to total U14-word capacities. The table shows the remaining
fixed limits and the arena budget after those tables are reserved:

| Calendar type | Total U14 words | Type slots | Custom type slots | Label slots | Shared arena |
| --- | ---: | ---: | ---: | ---: | ---: |
| `2k` | 2,048 | 64 | 55 | 256 | 1,600 |
| `4k` | 4,096 | 128 | 119 | 512 | 3,326 |
| `8k` | 8,192 | 128 | 119 | 1,024 | 6,910 |
| `16k` | 16,384 | 128 | 119 | 1,024 | 15,102 |

The custom type slots are the type slots left after the nine built-in types.
Although the profile names resemble byte sizes, these capacities count U14
words. The complete calendar image is serialized using two bytes per word.
Type, label, and arena limits are independent constraints: a calendar may
exhaust one table while space remains in the others.

The summary at the top of `info` shows usage against the selected profile. For
the example above:

```text
size: 96 / 32768 B (0.29%)
types: 11 / 128 (8.59%)
labels: 2 / 1024 (0.20%)
```

Each profile divides its fixed budget among the tables and shared arena. A
smaller profile uses less fixed memory and can suit a small embedded target,
but allows fewer types, labels, instructions, program days, and data values. A
larger profile reserves more memory and raises those limits. Because the
chosen calendar has a fixed footprint, an embedding host can select the size
that fits its available memory instead of paying for a dynamically growing
image.
