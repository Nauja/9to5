# Data types

Every value label has a declared type. Its type determines how many calendar
words it occupies, how instructions interpret its contents, and how values are
converted when they move through the stack. Labels therefore act like typed
variables: instructions can read and update their values by name.

## Built-in types

The built-in scalar types are:

| Type | Meaning |
| --- | --- |
| `bool` | `false` or `true`. |
| `char` | One seven-bit character. |
| `u7`, `u14` | Unsigned 7-bit or 14-bit integer. |
| `i7`, `i14` | Signed 7-bit or 14-bit integer. |
| `f14` | 14-bit floating-point value. |
| `type` | A type index, used by type-inspection operations such as `typeof` and `spanof`. |

A `type` label can name a type value for later use. For example, declare
`type MyLabel = u14`, then `unshelve as MyLabel` interprets the next stack
payload as a U14 value. `unshelve as u14` names the type directly. Both forms
choose the serialized payload span from that type instead of the stack tag;
the popped value is still converted to the current data-pointer type. A value
or address operand after `as` must evaluate to a value of type `type`. Before
consuming an overridden span, the runtime checks that it fits on the stack and
that it ends at the stack boundary or before a nonzero high-byte type tag. A
span past the available stack raises stack underflow; a span that ends inside a
value raises an invalid-size error.

Multi-cell values use consecutive U14 words. Arrays repeat an element type;
for example, `char[32] Text` reserves 32 characters. A string initializer
includes a zero terminator, so its array must have room for that terminator.

## Initializers and spans

Instruction immediates use the full operand width and no type suffix: unsigned
integers are U14, a leading `+` or `-` selects I14, and a decimal point selects
F14. In declarations, put the type before the label, as in `u7 Count = 0`; the
initializer omits the repeated suffix. Booleans are `true` and `false`, and
quoted strings and character literals can initialize labels.

Header values use the declared type. `u7` and `i7` occupy one cell; `u14`,
`i14`, and `f14` occupy two. Arrays can repeat a value with
`[initial-value; length]` or list homogeneous integer values with
`[value, value, ...]`.

Record fields use the same type-first form, such as `i7 x` or `Point[8]
nodes`. Their spans are inferred from their types: each field's width sets its
offset in the packed record, and arrays repeat the complete record layout.

<!-- example: docs/data-types/records.9t5 -->

Declare a pointer by adding `*` to a type, such as `u7* Cursor` or
`Point** Node`. Each pointer occupies two cells for its U14 calendar address;
`->` follows the address and continues with the target type. Arrays use `[]`
for an inferred length or `[count]` for a fixed length.

## Undated value labels

A typed label can have an initial value without an explicit date:

<!-- source: docs/data-types/data-labels.9t5 -->

All typed value labels are writable. Labels without a value type identify code
entry points; there is no `const` keyword. Labels can be referenced before
their declarations, including labels from dependencies.

For integer operations and stack conversions, see [data widths and the
stack](data-and-stack.md). For declaration syntax and initializer forms, see
[schedule source format](source-format.md).
