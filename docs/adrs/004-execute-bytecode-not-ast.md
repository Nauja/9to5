# ADR 004: Execute bytecode instead of the AST

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

The runtime needs a compact executable image that can run without parsing
source text. The source calendar is useful for authoring and diagnostics, but
its dates and working-hour slots are not a practical instruction format for a
small host.

## Decision

Compile parsed instructions into a finite bytecode instruction set. Store the
bytecode and its operands as consecutive U14 words in the calendar program. Each
instruction starts with one U14 word containing the seven-bit opcode ID and its
seven-bit argument (when present); operands and record-path extension words follow it. A
terminal halt is included at the end of the ROM instruction stream.

The source map stores a program map from logical program days to instruction
addresses. This lets tools relate authored calendar days to compiled code. The
machine executes the linear instruction stream from its entry address; branch
and call instructions jump directly to code-label addresses. Source dates and
hour slots do not control run-time stepping.

The SCK lays out the type descriptors, label table, and program in the
calendar image. The program contains the instruction stream, while writable
data and the stack occupy separate RAM. Labels resolve to either instruction
addresses or writable data addresses. Source maps retain optional source
positions for tools and diagnostics; they are not required to decode or execute
bytecode.

Record paths are lowered at compile time. Field selections and literal array
indices become offsets; dynamic label indices retain their label address,
element stride, and array bound. Pointer dereferences remain explicit runtime
steps. A path ends with its final type-table index, except a length operation,
whose result is always U14.

Each program word stores one U14 value. The opcode tag and its small argument
share that word; path-step IDs and operands each occupy their own words.

## Consequences

- The runtime executes a compact instruction set without parsing source text.
- Source calendar dates and working-hour slots remain useful for authoring and
  source mapping while runtime control flow uses compiled addresses.
- The SCK must resolve labels, type information, and instruction operands
  before producing the calendar image.
- The machine can read the instruction stream without modifying it; program
  changes require compiling a new image.
- The source parser and bytecode executor remain separate stages, so syntax
  changes must be lowered into the executable format.
