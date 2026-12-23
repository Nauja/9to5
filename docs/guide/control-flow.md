# Execution and control flow

The machine has a program counter (PC) and a data pointer (DP). They are independent: `on` changes DP, while `handoff`, `consult`, `return`, and normal instruction progression control PC.

## Instruction progression

Execution starts at the entry schedule's `Main` label when present, otherwise
at its first instruction. Instructions run in source order. When the instruction
stream ends, execution halts.

## Branch, call, and return

`handoff` transfers the PC to a code label. `consult` transfers control in the
same way but saves a return frame. `return` restores the saved PC, data pointer,
and compare register. The default machine uses a 128-frame return stack; hosts
can configure a different capacity or provide their own return-stack storage.

This program branches around a call when `Value` is zero. Otherwise, it calls
`Increment`, which updates the value and returns:

::source-example{src="docs/control-flow/branch-call-return.9t5"}

Conditions support `==`, `!=`, `<`, `>`, `<=`, and `>=`; without an inline value, these compare against the value saved by `compare` or by the last inline handoff/consult comparison. To compare with zero using a relation, write an inline value (`if == 0`) or execute `compare 0` first. The `true` and `false` conditions directly test whether the current data pointer value is nonzero or zero. A false condition lets execution continue to the next instruction.

For an inline comparison, add a value or address after the relation, such as `handoff Won if == 7`, `return if != Limit`, or `halt if == 0`. This compares the data pointer value directly with that operand and saves its resolved value and type in the compare register. If the condition is false, a following `handoff`, `consult`, `return`, or `halt` with only a relation reuses that saved comparison. The expression is stored in the instruction program after the opcode and evaluated before the control-flow action.

`consult` saves the caller's compare value and kind, then clears the compare register for the called schedule. `return` restores that saved comparison context.
