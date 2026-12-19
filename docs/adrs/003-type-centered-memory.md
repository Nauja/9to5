# ADR 003: Treat memory values as typed values

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

9to5 stores data in calendar days, but a day does not explain by itself how its
value should be read or written. The same stored cells can represent a number,
a character, a pointer, or part of a larger value. Treating every address as an
untyped number leaves each instruction to guess how many cells to access and
how to interpret them.

Labels already give names to meaningful calendar locations. Giving a label a
type makes that meaning explicit while keeping the calendar as the language's
memory model.

## Decision

Treat values in memory as typed values. A label declares the type stored at its
address, and the type determines the value's representation, width, and
interpretation. Instructions that access a label use its declared type to
read, write, and convert values. Arrays and records describe values composed
of other typed values, and pointers describe typed references to values.

Keep executable code in U14 calendar words and store writable values in a
zero-based RAM byte address space. A value label points directly to its
payload; the label's type entry marks the address as RAM and supplies the
value's type. Label-backed RAM stores only payload bytes; it has no type-index
prefix. Payload spans count only value bytes. Shelving adds a type-index prefix
so stack values retain their types when detached from labels.
Calendar words provide two consecutive seven-bit byte lanes, so payload bytes
pack continuously across words. The data pointer selects a typed payload, so
ordinary operations do not need to repeat its type or width.

The language uses these value types:

| Type | Representation |
| --- | --- |
| `bool` | One cell containing `false` or `true`. |
| `char` | One cell containing a character. |
| `u7`, `i7` | One cell containing a seven-bit unsigned or signed integer. |
| `u14`, `i14` | Two cells containing a fourteen-bit unsigned or signed integer. |
| `f14` | Two cells containing a fourteen-bit floating-point value. |
| `T*` | A two-cell pointer to a value of type `T`. |
| `T[N]` | An array of `N` consecutive values of type `T`. |
| `record` | Consecutive fields, each stored according to its declared type. |

A record declaration composes these types into a named value. For example,
`Point` contains two signed coordinates, and `Origin` is a typed `Point` value:

```9to5
record Point:
  i14 x
  i14 y

Point Origin = Point(
  x = 0,
  y = 0
)
```

## Consequences

- Labels act as typed variables over calendar memory.
- Memory operations can infer a value's width and interpretation from its
  label instead of requiring raw byte counts at each use.
- Arrays, records, and pointers compose into larger data structures while
  retaining the calendar as the underlying storage.
- Instructions and stack operations can preserve and convert values according
  to their types rather than treating every value as an unstructured sequence
  of cells.
- The runtime and compiler must retain type information alongside addresses.
