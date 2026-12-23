# Data widths and the stack

After `on Count`, `inc Count` uses the type of `Count`: a `u7 Count` wraps
from 127 to 0, while a `u14 Count` increments 127 to 128. Integer operations
take their width and signedness from the label addressed by the data pointer.

## Integer widths

Source labels can declare `u7`, `i7`, `u14`, and `i14` integers, or `f14`
floating-point values. Floating-point syscalls use their declared stack types
(`f14`, `u14`, or `i14`), regardless of the active integer width. After
`on Label`, integer operations use that label's width and signedness. When the
data pointer has no declared type, its operations default to seven-bit
unsigned values. Multi-byte values use consecutive seven-bit payload bytes in
little-endian order, with the least-significant byte first.

Typed initializers are converted to the declared type when the calendar is
compiled. Label-based indices derive their stride from the base label's
element span; see [addresses](addresses.md).

## Compare register

`compare <value or address>` stores the resolved value and its type. A later
relational conditional can reuse it; an inline comparison such as
`handoff Won if == 7` also saves its comparison. The `true` and `false`
conditions directly test whether the current data pointer value is nonzero or
zero.

Here, `Main` saves a comparison with 5, then calls a helper that replaces it
with a comparison against 0. On return, the original comparison is restored:
since `Value` is 3, the program prints `L`. Without saving the compare register
in the return frame, it would compare against 0 and print `H` instead.

::source-example{src="docs/data-and-stack/compare-register.9t5"}

## Normal stack

The normal stack is calendar-backed. The machine initializes `SP` to the highest empty boundary supported by the memory backend. `shelve` reserves space by moving `SP` downward and writes the selected typed value there; `unshelve` reads at `SP` and moves it upward. The program is responsible for avoiding overlap with other data.

Each shelved value occupies consecutive byte addresses. The first byte is the
type-table index, followed by the value's payload bytes. `unshelve` reads the
type index, uses the type table to determine the payload span, and converts the
value to the destination type.

That prefix exists only on the normal stack. Values stored at RAM labels begin
at their payload byte; the label-type table supplies their type.

`shelve` pushes a value together with its type index. Numeric values can
therefore be shelved with one integer type and unshelved into another without
manually packing or unpacking their cells. Operations that depend on width or
signedness use the destination label's type; untyped addresses use the default
`u7` integer behavior.

After a value is consumed, the machine advances `SP` past its type-index byte
and payload.

Integer operation width and signedness come from the data pointer's
`CalendarTypeDescriptor`, defaulting to `u7`. `peek` reads one input character and
pushes it as a `char` while returning it to the input stream for the next read.
A reference value (`&address`) resolves the complete label/record path and
produces its RAM byte address as `u14` for a value label. Code labels remain
calendar-word addresses. Typed pointer labels such as
`u7* Pointer` store that two-cell address; `Pointer->field` follows it and
recovers the pointer's target type before continuing through the record path.

`consult` and `return` use the machine's return stack. Its default storage is a
fixed 128-frame array. Each saved frame stores the caller's return instruction
position, call site, data pointer and type, and compare value.
The return stack reports `ReturnStackOverflow` when it fills; `StackOverflow`
is reserved for the normal value stack used by `shelve` and `unshelve`.

## Syscall stack convention

Syscall arguments are shelved from right to left. For example, to pass
`(x, y, radius)`, the runtime shelves `radius`, then `y`, then `x`, leaving
`x` on top so the syscall can consume arguments from left to right. The first
byte of each value carries its type index, so the syscall can read its type
and width before consuming the value. Return values are pushed in the same
format.

Named syscalls also accept inline arguments, such as `draw_pixel(x, y)` or
`println('H')`. SCK emits explicit inline argument shelves from right to left,
skips `unshelve` arguments, shelves the total argument count, then writes a
zero-word terminator. The runtime executes those shelves up to the terminator.
A host handler pops the count first with
`machine.pop_syscall_argument_count()`; it includes both explicit and
`unshelve` arguments. The count uses a character shelf, so a call can have up
to 127 arguments. The leftmost source argument is on top for the handler to
consume first.

The [syscall and text I/O guide](syscalls.md) describes the built-in operations
and host services.
