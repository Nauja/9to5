# Syscalls and text I/O

Built-in syscall names can be written directly as instructions, such as
`print`, `brief`, or `sleep`. `dispatch <name>` is the equivalent explicit
form; `dispatch <address>` reads the syscall ID from a typed value. Syscalls
exchange typed arguments and results through the data stack. Hosts can add
their own IDs in a host dispatcher that tries them before falling back to the
language `SyscallHandler`. Clock and delay behavior for `sleep`, `time`, and
`millis` is provided separately through `TimeService`.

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

`type` inspects the top stack value without removing it and pushes its type
index. `datatype` pushes the type index of the value selected by the data
pointer, without changing that value. `span` and `length` inspect a `type`
value without removing it, then push the type's storage span or array length
(`1` for non-array types).
`isnumeric`, `isstring`, `isbool`, `istype`, `isfloat`, `issigned`,
`isunsigned`, `isint`, `ispointer`, `isrecord`, `isarray`, `ischar`, and
`islabel` inspect a `type` value and push a `bool`.

`isinstance` expects a typed value of type `type` below the expected `type`
argument. It removes the expected type, leaves the inspected type on the stack,
and pushes whether their type descriptions match recursively.

The value expressions `typeof(...)`, `span(...)`, and `length(...)` are
resolved when the schedule is compiled. They accept a type expression or label;
the resulting value is stored in the compiled program.

## Other built-ins

- **Integer division:** `div` takes a dividend followed by a divisor (the
  divisor is on top), converts both to `u14`, and shelves the quotient followed
  by the remainder. The remainder is on top of the stack. A zero divisor
  produces `0, 0`.

- **Control and I/O:** `noop`, `break`, `print`, `println`, `brief`, `peek`,
  `flush`, and `trace`.
- **GPIO:** `gpioget` pops a `u7` pin and pushes a `bool`; `gpioset` pops a
  `bool` state followed by a `u7` pin; `gpiorelease` pops a `u7` pin and returns
  it to input mode, releasing the output driver. A host without GPIO support
  reads low and ignores writes and releases.
- **Timing:** `sleep` pops a `u14` duration in milliseconds. The host may
  provide its own sleep implementation. `time` takes no arguments and shelves
  one `Bcd` record with `u7` fields `second`, `minute`, and `hour`, in that
  layout order. Each field is packed BCD, with the tens digit in the high
  nibble (for example, 23 is `0x23`). A host without a wall clock reports a
  runtime error. The compiler provides `Bcd` with stable host tag 12, so a
  schedule can declare `Bcd Now` and unshelve the returned record into it.
  Hosts can provide a clock through
  `TimeService::utc_seconds_since_midnight`.
  `millis` shelves monotonic milliseconds as two `u14` values: high 14 bits
  first, then low 14 bits on top. Callers unshelve low, then high. The origin
  is unspecified and the 28-bit
  count wraps every 268,435,456 ms (about 3.1 days); calculate elapsed time
  modulo 2²⁸. Resolution and behavior during system sleep depend on the host.
  A host without a monotonic clock reports a runtime error; embedded hosts can
  implement `TimeService::monotonic_millis`.
- **Floating point:** `ffrom`, `ftou`, `ftoi`, `fcmp`, `fadd`, `fsub`, `fmul`,
  `fdiv`, `flerp`, `fsqrt`, `ffloor`, `fceil`, and `fmod`. Numeric operations
  accept integer or `f14` operands unless stated otherwise; `ftou` and `ftoi`
  require `f14`, and `flerp` takes three `f14` values in A, B, t order.

See [Data widths and the stack](data-and-stack.md#syscall-stack-convention) for
the shared argument and return-value convention.
