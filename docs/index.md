# 9to5 documentation

9to5 is an esoteric, assembly-like language for a general-purpose 7-bit CPU,
in which a schedule is the program. Calendar data uses seven-bit cells in a fixed U14-word address space;
working-hour slots organize instructions in the source, and programs can change
their writable data while running.

This site is the practical guide and reference for writing, compiling, and running 9to5 schedules. Start with the language model, then use the reference pages when you need exact syntax or runtime behavior. The architecture decision records explain why the system is designed this way.

## Start here

- [Downloads](guide/downloads.md) compares the available CLI and compiler builds.
- [CLI Usage](guide/usage.md) gives quick examples for the CLI and SCK.
- [Cookbook](guide/cookbook.md) shows how to write small programs for common tasks.
- [Understanding errors](guide/errors.md) explains parser, compiler, verifier, and runtime failures.
- [VS Code extension](guide/vscode.md) explains editor setup, commands, formatting, and CLI downloads.

## Read the guides

- [The calendar model](guide/calendar-model.md) explains source dates and working-hour slots.
- [Schedule source format](guide/source-format.md) covers headers, day declarations, labels, and typed data.
- [Write your first schedule](guide/first-schedule.md) walks through a small printing loop.
- [Run and package schedules](guide/running-and-packaging.md) covers the CLI and dependency lookup.
- [Embed on the web](guide/embed-on-the-web.md) shows how to load schedules in an iframe player.
- [Run on the Pico](guide/run-on-the-pico.md) covers building and running schedules on RP2040 and RP2350 boards.
- [Add a 9to5 host](guide/adding-a-host.md) explains how to connect a new platform to the runtime.
- [Add custom types](guide/embedding-custom-types.md) explains how a host registers record types and declares typed syscall contracts.
- [Add custom labels](guide/embedding-custom-labels.md) explains host-provided values, const and global modifiers, and stable runtime label indexes.
- [Add custom syscalls](guide/adding-syscalls.md) shows how to register compiler metadata and implement host-specific calls.

Continue with [addresses and labels](guide/addresses.md), [data types](guide/data-types.md), [instructions](guide/instructions.md), [data widths and the stack](guide/data-and-stack.md), [the memory model](guide/memory-model.md), and [control flow](guide/control-flow.md). For host integration, see [host APIs](guide/display.md), [text I/O and syscalls](guide/syscalls.md), and [adding a host](guide/adding-a-host.md).

## Reference

The [instruction set catalog](/9to5_instruction_set.html) presents the opcode
map, encodings, and examples. The [authoritative grammar file](https://github.com/Nauja/9to5/blob/main/crates/ast/doc/railroad/grammar.ebnf)
is maintained with the parser.

## Architecture decisions

Language and console architecture decisions are listed in the [ADRs](adrs/README.md).
