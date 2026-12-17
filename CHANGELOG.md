# Changelog

## Unreleased

- Reworked the type system around `CalendarTypeDescriptor`, typed primitive values, `Numeric` and `Primitive` conversions, and simpler stack/memory read and write APIs. RAM values no longer store a type prefix; stack serialization adds it when shelving.
- Added host-defined record registration and configurable compiler builtin types. Host field layouts and syscall stack contracts can describe nested records, arrays, and pointers. Updated type-table serialization, canonical indices, ROM/RAM memory models, and package documentation.
- Removed SCK's built-in syscall enum. The new `nineto5-host` crate owns the shared syscall IDs, handlers, services, value formatting, compiler setup, builtin type and record registrations, and embedded SPI/SD memory backends. SCK accepts host-provided syscall mappings; the CLI, Pico, and WASM use the shared host implementation. The `9to5-sck` command remains in the CLI crate.
- Simplified compiler type handling and instruction encoding, improved stack-effect verification, record paths, program word accounting, and implicit end-of-ROM halting. Fixed conditional instructions operating on aggregate values and made source days unsigned offsets from the Unix epoch.
- Updated the AST and parser for comments in records, record-field default initializers, and unresolved host syscall names. Refreshed the generated grammar and instruction-set HTML.
- Improved the LSP with dependency-aware type and label information, record-field and syscall stack-effect help, contextual completions, and current-buffer type catalogs that discard stale declarations after invalid edits.
- Added runtime workloads to the benchmark suite and example integration tests. CI now runs Cargo tests and programs with companion YAML specifications; the Brainfuck interpreter example runs the Hello World input.
- Improved runtime error reporting with `thiserror` and address-specific memory range errors. Removed unused calendar containers and simplified embedded I/O and other crate APIs.
- Synced the JavaScript packages with the new type and RAM layouts, corrected TUI and web-player calendar day alignment, and made the slim CLI accept only compiled `.9t5c` programs without requiring Clap.
- Updated embedding, host, syscall, type, memory, address, packaging, Pico, and language guides and ADRs to match the type layout, host-crate ownership, and package changes. Bumped the changed crates to version `0.3.0`.
