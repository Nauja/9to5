# ADR 002: Use labels for addressing and value types

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

Address operands must remain meaningful when calendar layout changes and must
identify code and data in dependency schedules. Labels also provide the type
and span information needed to interpret stored values.

## Decision

### Labels as addresses

Use labels as the primary way to name addresses. Address operands do not
support absolute calendar-date literals. Use a label when an instruction
needs to refer to code or data, including for control flow, memory access,
indexing, and passing data between schedules. Code labels resolve to U14
calendar-word addresses; value labels resolve to U14 byte offsets in RAM.
Resolve each label to its defining schedule so cross-schedule references
remain direct and unambiguous.

### Label names

Capitalize label names to distinguish them from instructions and keywords.

### Label-derived value types

Use each label's declared type to infer value width, signedness, and storage
span. A bare `on Label` also selects that type for subsequent operations at
the data pointer. For indexed addressing, the base label's element span
determines the stride, while the offset label's type determines the offset's
width and signedness. When no declared type is available, data-pointer
operations default to unsigned seven-bit values.

### Day references and typed pointers

In value positions, write `&address` to obtain the U14 address resolved by the
entire path: a calendar-word address for code or a RAM byte offset for data.

Pointer labels declare the type of the value they point to, such as
`u7* Cursor` or `Point* Node`. The `->` operator follows that pointer to access
the pointed-to value or record field.

## Consequences

- References follow their labels when schedule dates or layout change, which
  reduces stale addresses and accidental jumps to unrelated days.
- A label reference identifies its defining schedule, allowing instructions
  to address dependency schedules without manually specifying a schedule/date
  pair.
- Label declarations provide the type and width information needed by memory
  operations, without requiring authors to repeat it at each use.
- Label-based offsets support indexed access while using the base value's
  element span as their stride.
- Removing absolute-date address forms avoids separate addressing forms and
  preserves room for the instruction set to grow.
