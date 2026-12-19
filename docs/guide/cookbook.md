# Cookbook

This guide shows small patterns for common tasks. Run the complete examples
with `9to5 run public/examples/<file>.9t5` from the repository root.

## Store and print a value

Declare typed data with a label, move the data pointer to it with `on`, and
write with `book`. To print a value, push it onto the stack with `shelve` and
call `println`:

::source-example{src="docs/cookbook/store-and-print.9t5"}

`Count` is a writable `u7` value initialized to zero. `&Count` is its address;
`shelve` pushes the value stored there. See [data types](data-types.md) and
[data and the stack](data-and-stack.md).

## Repeat work with a loop

Use a label as the loop target and a conditional `handoff` to leave the loop.
This example counts up to five:

::source-example{src="count-to-five.9t5"}

The instructions continue in order when `halt if >= 5` is false. Once the
condition is true, execution stops; otherwise `handoff Count` starts the next
iteration. See [control flow](control-flow.md).

## Choose between two paths

Compare a value and branch to a label when the condition matches:

::source-example{src="docs/cookbook/choose-a-path.9t5"}

An inline comparison reads the value at the data pointer (`Score`) and compares
it with the immediate `10`. See [control flow](control-flow.md) for other
conditions and calls.

## Group related values in a record

Declare a record when values belong together, then access a field through the
record label:

::source-example{src="records.9t5"}

Here `Position.x` addresses the `x` field. Record fields are packed according
to their declared types. See [data types](data-types.md) and
[addresses and labels](addresses.md).

## Call a reusable routine

Use `consult` to call a code label and `return` to resume after the call. A
routine can read and update shared data labels:

::source-example{src="docs/cookbook/call-a-routine.9t5"}

`inc Value` updates the value in place. `consult` saves the return location;
`handoff` would transfer control without saving one.

## Read a character

The `brief` syscall reads one character from the host and pushes it onto the
stack. Print that character with `println`:

::source-example{src="docs/cookbook/read-a-character.9t5"}

Syscalls depend on host support. See [text I/O and syscalls](syscalls.md) for
the available operations and stack conventions.

## Next steps

For declarations and initializer syntax, see [schedule source format](source-format.md).
For all instructions, see the [instruction guide](instructions.md) and the
[instruction set catalog](/9to5_instruction_set.html). If a program does not
compile or fails while running, see [understanding errors](errors.md).
