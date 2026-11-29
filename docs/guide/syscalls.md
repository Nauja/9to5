# Syscalls and text I/O

Built-in syscall names can be written directly as instructions, such as
`print`, `brief`, or `sleep`. `dispatch <name>` is the equivalent explicit
form; `dispatch <address>` reads the syscall ID from a typed value. Syscalls
exchange typed arguments and results through the data stack. Hosts can add
their own IDs through `UnknownSyscallHandler`.

This example combines `print`, `println`, and `flush` to write text through
the host I/O service:

<!-- example: docs/syscalls/text-output.9t5 -->

## Text input and output

`print` removes the top typed value from the stack and asks the host I/O service
to format it. `println` does the same and appends a newline. `brief` reads and
pushes one seven-bit character; it waits when input is temporarily unavailable.
`peek` reads one character, pushes it, and returns it to the input stream so a
later read sees it again. `flush` asks the host to flush its output. `trace`
prints the current call stack through the host I/O service.

## Type inspection

`typeof` inspects the top stack value without removing it and pushes its type
index. `spanof` and `lengthof` inspect a `type` value without removing it, then
push the type's storage span or array length (`1` for non-array types).
`isnumeric`, `isstring`, `isbool`, `istype`, `isfloat`, `issigned`,
`isunsigned`, `isint`, `ispointer`, `isrecord`, `isarray`, `ischar`, and
`islabel` inspect a `type` value and push a `bool`.

`isinstanceof` expects a typed value of type `type` below the expected `type`
argument. It removes the expected type, leaves the inspected type on the stack,
and pushes whether their type descriptions match recursively.

The value expressions `typeof(...)`, `spanof(...)`, and `lengthof(...)` are
resolved when the schedule is compiled. They accept a type expression or label;
the resulting value is stored in the compiled program.

## Other built-ins

- **Control and I/O:** `noop`, `break`, `print`, `println`, `brief`, `peek`,
  `flush`, and `trace`.
- **GPIO:** `gpioget` pops a `u7` pin and pushes a `bool`; `gpioset` pops a
  `bool` state followed by a `u7` pin. A host without GPIO support reads low
  and ignores writes.
- **Timing:** `sleep` pops a `u14` duration in milliseconds. The host may
  provide its own sleep implementation.
- **Floating point:** `ffrom`, `ftou`, `ftoi`, `fcmp`, `fadd`, `fsub`, `fmul`,
  `fdiv`, `flerp`, `fsqrt`, `ffloor`, `fceil`, and `fmod`. Numeric operations
  accept integer or `f14` operands unless stated otherwise; `ftou` and `ftoi`
  require `f14`, and `flerp` takes three `f14` values in A, B, t order.

See [Data widths and the stack](data-and-stack.md#syscall-stack-convention) for
the shared argument and return-value convention.
