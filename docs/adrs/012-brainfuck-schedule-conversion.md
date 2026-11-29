# ADR 012: Convert Brainfuck programs into schedules

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

Brainfuck's minimal instruction set and separate execution and data pointers
can be translated into 9to5 instructions and labels. The converter uses the
existing schedule toolchain, with documented limits where 9to5's 7-bit values
and fixed tape differ from Brainfuck's usual 8-bit, unbounded-tape model.
## Decision

Provide a Brainfuck converter that translates each Brainfuck command into
9to5 instructions and emits one runnable schedule. The tape is represented by
one `char[256]` value. `_Pointer` starts at index 128, and `Tape[_Pointer]`
selects the current cell. Cell values are seven-bit characters, so they do not
provide Brainfuck's usual modulo-256 cell behavior. The pointer is a U14 value
and does not wrap at either end; an access outside the 256-element array fails
its bounds check.

Brainfuck loops become conditional handoffs to the loop body or its exit.
Input and output use the 9to5 `brief` and `print` syscalls. The converter
generates schedule text, leaving normal schedule parsing and bytecode
compilation to the existing toolchain.

The command translations are:

| Brainfuck | 9to5 |
| --- | --- |
| `+` | `inc` the current tape cell address |
| `-` | `dec` the current tape cell |
| `>` | `inc _Pointer` |
| `<` | `dec _Pointer` |
| `.` / `,` | `print` / `brief` the current tape cell |
| `[` | Compare the current cell with zero; hand off past the loop if zero |
| `]` | Compare the current cell with zero; hand off to the loop start if nonzero |

## Consequences

- Brainfuck input can use the existing 9to5 execution pipeline.
- The tape needs no dependency schedule and occupies 256 data cells.
- The generated schedule is ordinary 9to5 source and can be inspected or
  converted with the existing SCK tools.
- The converter preserves the 256-cell tape size, but its 7-bit cell values
  and bounded pointer do not implement standard 8-bit wrapping tape semantics.
  Generated instructions are packed into up to seven source slots per day;
  runtime executes the resulting compiled bytecode stream.
