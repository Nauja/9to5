# Schedule source format

A text schedule has a YAML header, a line containing `---`, then day headers and time-stamped event lines. See the [authoritative grammar file](https://github.com/Nauja/9to5/blob/main/crates/ast/doc/railroad/grammar.ebnf) for the complete parser grammar.

## Header

The toolchain recognizes these header fields:

| Field | Purpose |
| --- | --- |
| `name` | Schedule identity used when resolving dependencies and qualified labels. |
| `author` | Optional author shown by host interfaces. |
| `blurb` | Optional short description. |
| `version` | Optional version string for this schedule. |
| `schedules` | Dependency names to load recursively from the schedule home. |
| `memory` | Optional memory layout: `128`, `256`, `512`, `1k`, `2k`, `ram128`, `ram256`, `ram512`, `ram1k`, `ram2k`, `4k`, `8k`, `16k`, `32k`, `ram4k`, `ram8k`, `ram16k`, `ram32k`, or `vec`. Without this field, the compiler selects the smallest fixed profile that fits. |

Each profile name is the total ROM-plus-RAM capacity. Base profiles assign 80% to ROM and 20% to RAM; `ram` profiles split memory evenly. ROM byte allocations are rounded down to whole U14 words. For example, `16k` uses 13,106 bytes ROM and 3,278 bytes RAM, while `ram16k` uses 8 KiB of each. `ram32k` uses the full 16 KiB U14 RAM address space; the stack pointer is capped at the maximum U14 value.

The compact sizes follow the same splits. Every fixed profile reserves at least one custom type and two labels; smaller ROM layouts limit the remaining table and program capacities.

`memory: vec` uses dynamically sized ROM and RAM sections. It allocates the
type and label tables to the compiled program's needs, with at most 128 types
because type indexes are U7. Label indexes and ROM/RAM addresses remain bounded
by U14; the vector profile does not use a fixed calendar-size preset.

When a fixed profile is selected explicitly but cannot hold the compiled
calendar, `sck pack` reports ROM, program, type, label, and RAM usage against
that profile's limits and highlights the sections that exceed them.

The legacy `calendar` header remains accepted as an alias for `memory`.
Other header entries are retained as metadata for embedding hosts. The base
language and CLI do not assign them additional meaning.

This header belongs to a minimal runnable schedule that demonstrates metadata:

<!-- example: docs/source-format/metadata.9t5 -->

This program loads `Helpers` and calls its `Done` code label:

<!-- source: docs/source-format/dependency-use.9t5 -->

The `schedules` header lists source dependencies. Bare labels resolve in the
current schedule first, then among explicitly exported global labels; use
`Schedule.Label` to name a dependency directly.

Dependencies are linked with the entry schedule into one compiled calendar.
Their labels share its address space, supporting reusable code across
schedules.

For a file entry schedule, the compiler first looks beside that file for
`{name}.9t5`, then falls back to
`$NINETO5_HOME/schedules/{name}.9t5`. It loads dependencies recursively. If
`NINETO5_HOME` is unset, the configured home directory is used; in a repo
checkout, set it to `public` to load from `public/schedules`.

## Day headers and events

Start with a dated header, such as `Mon 2 Nov 2026:` or `Nov 2026:` (the first
Monday of that month). Later label-only headers use the next available workday.
Typed value labels, such as `u14 Count = 0`, declare writable values; omit the
initializer for a zero value. Code labels, such as `Main:`, mark instruction
entry points. Execution starts at `Main` when present, otherwise at the first
instruction. Value labels cannot contain instructions.

Events may include a time (`10:00 inc Count`) or leave it out for the next
slot. Slots run from 09:00–11:00 and 13:00–16:00. A later time stays on the
same day; a repeated or earlier time moves to the next workday. Overflow also
continues on later workdays, skipping Saturday and Sunday.

This eight-instruction program continues onto the next workday without another
header:

<!-- example: docs/source-format/multi-day.9t5 -->

Labels and initial data values can be placed on a day header. A header with a
value-bearing header cannot have instructions beneath it:

<!-- source: docs/source-format/dated-value.9t5 -->

Labels are capitalized. Prefix a label with `_` to make it private to that
schedule. A pointer label declares its target type before the name, for
example `u7* Cursor` or `Point* Node`; each additional `*` adds another
pointer level, as in `char***`. Every pointer occupies two calendar cells and
stores a U14 address.
