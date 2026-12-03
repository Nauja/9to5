# ADR 005: Preserve value types on the stack

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

9to5 is designed around labels as variables. A label carries a value type, instructions use those types for implicit conversions, and the data pointer points to typed data. The stack must preserve that same information: a sequence of untyped bytes would lose the value's type and make it impossible for `unshelve` to choose a safe conversion for its destination.

## Decision

`shelve` copies the value's U14 day words to the stack and stores the resolved type-table index in the high seven bits of the first stack word. No separate type prefix is needed. `unshelve` reads that index from the first word, determines the value span, and converts the value to the destination type. Stack entries therefore retain the type of the variable-like value they represent.

`unshelve as <type>` explicitly overrides that stack tag when determining the serialized source type and payload span. This supports externally produced or deliberately reinterpreted stack data; conversion to the current data-pointer type still applies. A type value supplied by an immediate expression or address must have type `type`.

When a stack value is consumed, the machine clears the complete first U14 word before advancing the stack pointer. This discards the type index together with the first payload cell.

Each bracket represents one complete U14 word. The stack grows toward lower
addresses, and the first word's high seven bits identify the type while its
low seven bits hold the first value cell:

```text
stack top → [ type index | value cell 0 ][ value cell 1 ] …
```

Multi-cell values are copied as U14 words. The first word carries the type
metadata and first seven-bit payload cell; later words carry subsequent cells
in their low seven bits. The type table determines the number of words to
consume.

## Consequences

- Values keep their type as they move between labels and the stack.
- `unshelve` can determine the payload width and convert it to the destination type.
- Stack values need no extra type-prefix cells because the first word already carries the type index.
- The stack follows the same typed-value model as labels and the data pointer.
