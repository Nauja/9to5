# Addresses and labels

Code instructions use U14 calendar-word addresses. Data instructions use U14
byte offsets into the zero-based RAM view; `on <address>` changes the data
pointer to a typed value's payload.

## Address forms

| Form | Example | Meaning |
| --- | --- | --- |
| Label | `Message`, `Math.Result` | A compiler-registered data or code address. Its type determines whether it is a RAM byte offset or a calendar-word address. |
| Indexed label | `Message[2]`, `Message[Index]` | A numeric or label value scaled by the array element's span. |
| Record path | `World.cells[Offset].color` | Follow record fields and array indices. |
| Type override | `World.value as u14`, `(World.value as Point).x` | Interpret the reached address using another type, optionally continuing through that type. |
| Pointer path | `Pointer->field`, `Pointer->` | Read the typed 14-bit RAM byte address stored at the pointer, then continue at that target. |
| Address reference | `&Label`, `&World.point.x` | Produce a U14 address for the resolved path: RAM byte offset for values, calendar-word address for code labels. |

Here, the `Index` label selects an element of `Values`; `on` moves the data
pointer to that element, and `book` writes through the resulting address:

<!-- example: docs/addresses/indexed-value.9t5 -->

Numeric indices are unsigned seven-bit values (`0..127`), written in brackets,
such as `Friday[2]`; a label inside brackets supplies a dynamic index, as in
`Message[Index]`. Array indices are scaled by the element type's span.
`handoff` and `consult` target code labels, whose addresses point directly to
compiled instructions.

A record path may end in `as` followed by a record-field type, such as
`Data.value as u14`. This changes how the reached calendar cells are
interpreted; it does not convert or move the stored data. Parenthesize an
override to continue the path with its new type, as in
`(Data.value as Point).x as u14`. Types can also be arrays and pointers; the
compiler uses their spans and layouts when resolving the remaining steps. The
program must ensure the selected storage is suitable for the chosen type.
`U14` is also accepted as an override spelling for `u14` when no record type
named `U14` is declared.

The following example writes `300` through a `u14` view of two seven-bit
fields. It then reads the same cells as a `u14` and as the high field of a
second record view, printing `300` and `2`.

<!-- example: docs/addresses/type-override.9t5 -->

`&` is a value form that returns the U14 address reached by an address path.
For value labels and their fields, this is a RAM byte offset; for code labels,
it is a calendar-word address. Record fields, dynamic indices, and pointer
dereferences are resolved before returning the address. The marker is allowed
only at the start of a path.

A label declared with a pointer type, such as `u7* Cursor`, occupies two
payload bytes and stores a 14-bit RAM byte address. Pointer types retain their target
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
