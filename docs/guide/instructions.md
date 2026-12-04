# Instructions

An instruction is written as the title of a scheduled event. Instructions move the data pointer, change calendar data, perform arithmetic, compare values, or redirect execution.

## Data and calendar

| Instruction | Purpose |
| --- | --- |
| `on <address>` | Move the data pointer to an address. |
| `book [value or address]` | Write a typed value or copy a typed value to the data pointer. Bare `book` sets bit 0 at the data pointer. |
| `book not [value or address]` | Store 1 if the active-width operand is zero, otherwise 0. Bare form tests the value at the data pointer. |
| `book flip [value or address]` | Bitwise-complement the active-width operand and store it at the data pointer. Bare form flips the value already there. |
| `free [value or address]` | Clear the selected bits in the value at the data pointer. |
| `merge [only-or or only-and] value-or-address` | Combine a value or source bit mask with the value at the data pointer using OR by default, XOR with `only-or`, or AND with `only-and`. |
| `swap <address>` | Exchange the typed value at the address with the value at the data pointer. |

`book` and related operations change writable calendar data only. They cannot
change compiled instructions. An address source for `book` copies the addressed
value; instructions that accept an integer address read its typed value.
`book not` is logical NOT: it stores 1 for zero and 0 for nonzero. `book flip` complements each bit within the active 7/14-bit width. Both can use the value at the data pointer, a typed immediate value, or an address whose integer is read before writing the result at the cursor.

## Arithmetic and comparison

| Instruction | Purpose |
| --- | --- |
| `overbook [value or address]` | Add to the data pointer at the active width. |
| `underbook [value or address]` | Subtract from the data pointer at the active width. |
| `recur <value or address>` | Multiply the data pointer at the active width, wrapping the result. |
| `settle [address]` | Bare form replaces the data pointer value with its absolute value; address form reads the address value and stores its absolute value at the data pointer. |
| `allot <value or address>` | Divide the value at the data pointer by the operand; store the quotient at DP and push the remainder. An address operand supplies the divisor and remains unchanged. |
| `inc <address>` | Increment the addressed active-width value in place; the data pointer does not move. |
| `dec <address>` | Decrement the addressed active-width value in place; the data pointer does not move. |
| `shift [roll] [by value or address]` | Shift the active-width value; signed direction/count chooses left or right. `roll` wraps bits within the selected width. |
| `compare <value or address>` | Save a typed value for later conditional transfers without changing calendar data. |

Conditional `handoff`, `consult`, `return`, and `halt` can compare the current data pointer value with the value saved by `compare`, using `==`, `!=`, `<`, `>`, `<=`, or `>=`. All four also accept an inline value or address, such as `if == 0` or `if != Limit`; the resolved operand becomes the saved comparison for a following relational condition. The expression is encoded in instruction stream extension words. The `true` and `false` conditions directly test for a nonzero or zero data pointer value. See [control flow](control-flow.md) and the generated [instruction set catalog](/9to5_instruction_set.html).

## Input, output, and control

| Instruction | Purpose |
| --- | --- |
| `shelve [value or address]` / `unshelve [address or discard]` | Push or pop typed values on the normal stack. `unshelve as` uses the type tag at the data pointer to interpret the stack payload; `unshelve as <type>` uses the supplied type instead. A value or address operand must yield a `type` value. |

> [!WARNING]
> `unshelve as` is dangerous: its requested span may consume only part of a
> stack value and corrupt the remaining stack data. Use it only when you know
> the stack layout.
| `handoff <address> [if condition]` | Branch to a whole-day label address when its condition passes. |
| `consult <address> [if condition]` | Call a whole-day label address, saving return context and the compare value. |
| `return [if condition]` | Return from a consult when its condition passes. |
| `halt [if condition]` | Stop execution when its condition passes. |
| `dispatch <syscall>` / `dispatch <address>` | Invoke a host syscall by name or read its ID from a typed label or record-field address. |

Conditions can be relational (`if <relation> [value or address]`), `if true`,
or `if false`.
