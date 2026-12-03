# ADR 005: Preserve value types on the stack

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

9to5 is designed around labels as variables. A label carries a value type, instructions use those types for implicit conversions, and the data pointer points to typed data. The stack must preserve that same information: a sequence of untyped bytes would lose the value's type and make it impossible for `unshelve` to choose a safe conversion for its destination.

## Decision

`shelve` copies a value's bytes to the stack, prefixing them with one seven-bit type-index byte. `unshelve` reads the prefix, determines the payload span, and converts the value to the destination type. Stack entries therefore retain the type of the variable-like value they represent.

`unshelve as <type>` explicitly overrides the stack tag when determining the serialized source type and payload span. It checks that the requested span fits in the remaining stack, but cannot detect whether it cuts through a value. The instruction is therefore dangerous and supports deliberately reinterpreted stack data; conversion to the current data-pointer type still applies. A type value supplied by an immediate expression or address must have type `type`.

When a stack value is consumed, the machine clears its type-index byte before advancing the byte-addressed stack pointer.

Each bracket represents one seven-bit byte. The stack grows toward lower byte
addresses, with the type index followed by the payload:

```text
stack top → [ type index ][ payload byte 0 ][ payload byte 1 ] …
```

Multi-byte values are stored as a continuous byte sequence. The type table
determines how many payload bytes to consume; the type prefix is one byte in
addition to that span.

## Consequences

- Values keep their type as they move between labels and the stack.
- `unshelve` can determine the payload width and convert it to the destination type.
- Stack values have an explicit one-byte type prefix.
- The stack follows the same typed-value model as labels and the data pointer.
