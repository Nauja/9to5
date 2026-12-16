# Changelog

## Unreleased

- Reworked the type system around `CalendarTypeDescriptor`, typed primitive values, `Numeric` and `Primitive` conversions, and simpler stack/memory read and write APIs. RAM values no longer store a type prefix; stack serialization adds it when shelving.
- Added host-defined record registration and configurable compiler builtin types. Host field layouts and syscall stack contracts can describe nested records, arrays, and pointers. Updated type-table serialization, canonical indices, ROM/RAM memory models, and package documentation.
- Removed SCK's built-in syscall enum and moved syscall IDs, handlers, services, value formatting, and the `9to5-sck` command into the CLI crate. SCK now accepts host-provided syscall mappings; CLI, Pico, and WASM use the CLI syscall definitions. Added the CLI-provided BCD record and time syscall.
- Simplified compiler type handling and instruction encoding, improved stack-effect verification, record paths, program word accounting, and implicit end-of-ROM halting. Fixed conditional instructions operating on aggregate values and tightened source-day handling to the Unix epoch and later.
- Updated the AST and parser for comments in records, record-field default initializers, and unresolved host syscall names. Refreshed the generated grammar and instruction-set HTML.
- Updated embedding, host, syscall, type, memory, address, packaging, Pico, and language guides and ADRs to match the type layout, syscall ownership, and package changes.
- Expanded CI to run Cargo tests and added companion YAML test specifications for public examples; added CLI coverage for builtin syscalls and retained the Brainfuck interpreter's Hello World example.
