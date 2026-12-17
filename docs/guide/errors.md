# Understanding errors

9to5 reports problems at different stages. First check whether the source is
valid, then whether its labels and instructions can be compiled, and finally
whether execution reaches a runtime fault. The error stage usually points to
the kind of fix needed.

## What is checked when?

| Stage | What it can catch | Example |
| --- | --- | --- |
| Parsing and compilation | Invalid syntax, unresolved labels, unknown syscall names, and declarations or addresses that do not fit the compiled calendar. | A misspelled instruction or reference to an undeclared label. |
| Stack verification during compilation | Known stack underflow, known stack type mismatches, and incompatible stack depths where control-flow paths meet. | Calling `println` when the stack is statically known to be empty. |
| Runtime | Problems that depend on values or state only available while executing, plus host service failures. | A label-based array index whose value is outside the array, or a failing host syscall. |

Passing compilation means these static checks succeeded; it does not prove
that every execution will succeed. For example, `Buffer[Index]` can compile
because `Index` is a valid numeric label, while its value is checked against
the array bounds when the address is resolved at runtime. The stack verifier
also has limited knowledge when a stack effect is unknown, such as for a
dynamically selected syscall. Runtime checks still apply in those cases.

## Source and syntax errors

The parser checks the schedule structure and instruction syntax. Common causes
include a misspelled instruction, a missing operand, an invalid date or time,
or a label written with the wrong capitalization. Compare the reported text
with the [source format](source-format.md) and [instruction guide](instructions.md).

In VS Code, parser and compiler diagnostics appear inline as you edit a `.9t5`
file. The language server can also report more than one problem at a time.
From the CLI, the error output includes the schedule and source line when that
information is available.

## Compilation errors

The compiler resolves labels, types, addresses, and syscalls. A compile error
may mean that a referenced label does not exist, a syscall name is unknown to
the selected host, or a declaration or address cannot be represented in the
calendar. Check spelling and schedule imports first, then confirm that the
operand has the type and form expected by the instruction.

The compiler can report several independent instruction errors together. This
example is intentionally invalid: it uses an unknown syscall and an invalid
`unshelve as` operand.

::source-example{src="multi-errors.9t5"}

Read each diagnostic at the indicated line and column. The caret marks the
instruction text the compiler associated with the error. Fixing an earlier
error can reveal later problems that could not be checked before.

## Stack verification errors

Before producing a package, SCK analyzes stack use along reachable control-flow
paths. It reports cases such as popping from an empty stack, passing a known
wrong type to a syscall, or reaching the same instruction with incompatible
stack depths. Each diagnostic points to the instruction where the problem is
detected.

For example, `println` consumes a value from the stack. Calling it without
first pushing a value causes a stack underflow. This example demonstrates the
mistake; it is intentionally invalid and does not compile.

::source-example{src="stack-verifier.9t5"}

See [data and the stack](data-and-stack.md) for stack behavior and
[syscalls](syscalls.md) for syscall stack conventions.

## Runtime errors

Some problems depend on values or state that are only known while the program
runs. Examples include an out-of-range dynamic array index, stack or memory
bounds, an invalid dynamic control-flow target, or a host syscall failure. The
CLI reports a runtime traceback; when
the package contains source-map data, it can also identify the source
instruction. Packages made without source maps cannot provide those source
locations.

For an execution failure, start at the last instruction in the traceback and
inspect the values it reads, the current data pointer, and the stack. The
[VS Code debugger](vscode.md#debug-a-schedule) can pause at instructions and
show those values.

## When the error is unclear

Reduce the schedule to the smallest case that still fails, then compile or run
that case again. For a build issue, include the command and complete compiler
output. For a runtime issue, include the traceback and say which host you used,
since syscalls and hardware services are supplied by the host.
