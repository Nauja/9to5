# Addresses and labels

Instructions read and write calendar addresses. Most data instructions use the
data pointer as their destination and accept an optional value or source address.
`on <address>` changes the data pointer itself.

## Address forms

| Form | Example | Meaning |
| --- | --- | --- |
| Label | `Message`, `Math.Result` | A compiler-registered data or code address in the current or named schedule. |
| Indexed label | `Message[2]`, `Message[Index]` | A numeric or label value scaled by the array element's span. |
| Record path | `World.cells[Offset].color` | Follow record fields and array indices. |
| Pointer path | `Pointer->field`, `Pointer->` | Read the typed 14-bit day address stored at the pointer, then continue at that target. |
| Day reference | `&Label`, `&World.point.x` | Produce the 14-bit day number reached by the complete address path. |

Here, the `Index` label selects an element of `Values`; `on` moves the data
pointer to that element, and `book` writes through the resulting address:

<!-- example: docs/addresses/indexed-value.9t5 -->

Numeric indices are unsigned seven-bit values (`0..127`), written in brackets,
such as `Friday[2]`; a label inside brackets supplies a dynamic index, as in
`Message[Index]`. Array indices are scaled by the element type's span.
`handoff` and `consult` target code labels, whose addresses point directly to
compiled instructions.

`&` is a value form that returns the `u14` day number reached by an address
path. The path can include record fields, dynamic index labels, and pointer
dereferences; it is resolved before the day number is returned.
Thus `book &Label.x` stores the day of field `x`, and `book &Pointer->x` stores
the day reached after following `Pointer`. The marker is allowed only at the
start of a path.

A label declared with a pointer type, such as `u7* Cursor`, occupies two
calendar cells and stores a 14-bit address. Pointer types retain their target
kind (`char*`, `Point*`, and so on), so a dereference recovers the correct width
and record layout. `->` follows that pointer; ordinary `.` continues through a
record value. For example, `Root.node->position.x` follows a pointer in the
`node` field before selecting `position.x`. The old `*Label` address syntax is
not supported.

This program stores `&Position` in a pointer, then updates the `x` field
through that pointer:

<!-- example: docs/addresses/pointer-path.9t5 -->

Instruction addresses start from labels; there are no host-date or cursor-
relative address forms.

## Label scope

A bare label resolves in the current schedule first, then among labels
explicitly exported by linked schedules. An explicit `Schedule.Label` names a
dependency directly.

Names beginning with `_` are private to their defining schedule. Other
schedules cannot reference them. Public labels should be capitalized and named
for the values or routines they expose.

## Label indices in paths

An index label in a bracket path, such as `Message[Index]`, uses the shared
label index range, just like a label used as an address.

The width and signedness of a label-based index come from the label's kind.
Each index advances by the span of one array element, regardless of the data
pointer's integer width.

For the full encoded addressing forms, see the generated [instruction set
catalog](/9to5_instruction_set.html).
