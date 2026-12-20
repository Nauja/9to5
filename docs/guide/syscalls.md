# Syscalls and text I/O

Syscall names are resolved by the host's compiler mapping. The language and
SCK do not reserve names or assign builtin syscall IDs. The `nineto5-host`
crate provides the standard `Syscall` ID enum, runtime handler, and (behind
the `sck` feature) `compiler::builtin_syscall_mapping()`, which recognizes
names such as `print`, `brief`, and `sleep`. A different host can supply a
different mapping and handler. Keep their IDs and stack behavior aligned.
`dispatch <name>`
resolves through the same mapping; `dispatch <address>` reads the syscall ID
from a typed value. Syscalls exchange typed arguments and results through the
data stack. A named syscall can also receive inline arguments, for example
`println('H')` or `sleep(250)`. The runtime shelves these values in source order
and places their U7 count on top of the stack while the host dispatches the
call. A host handler pops that count with
`machine.pop_syscall_argument_count()` before handling arguments; bare syscall
instructions still pass a count of zero and can use values already on the
stack. Clock and delay behavior for the builtin `sleep`, `time`, and `millis`
syscalls is provided through `TimeService`.

This example passes typed values directly to `print` and `println`, then calls
`flush` without arguments:

::source-example{src="docs/syscalls/text-output.9t5"}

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

## Builtin host syscalls

The following names and behaviors are provided by the shared host mapping and
`BuiltinSyscallHandler` from `nineto5-host`. Other hosts can use that
handler or provide compatible behavior with matching IDs and stack contracts.
To register and implement host-specific calls when embedding SCK, see
[Add custom syscalls](adding-syscalls.md).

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
  runtime error. The shared host compiler configuration registers its `Bcd`
  record at host tag 12, so a schedule compiled with that configuration can
  declare `Bcd Now` and unshelve the returned record into it. Other hosts
  assign their own meaning to tag 12 through their compiler configuration and
  custom type registry.
  The syscall reports the host's local wall-clock time. Hosts can provide it
  through `TimeService::local_seconds_since_midnight`; browser and standard OS
  hosts use the user's local timezone.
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

## Reusing values already on the stack

Use the `unshelve` keyword in a syscall's parenthesized argument list when an
argument is already on the data stack. Each `unshelve` counts as one syscall
argument, but does not add another value to the stack. Put all `unshelve`
arguments before any explicit values; explicit arguments after them are
shelved in order.

```9to5
mysyscall(unshelve, unshelve, unshelve, 3)
```

This call reports four arguments to the host: the first three values are
already on the stack, and `3` is shelved by the call. A form such as
`mysyscall(1, 2, unshelve, 3)` is invalid because explicit values cannot come
before an `unshelve` argument.

## Passing the data-pointer value

Use the `on` keyword as a syscall argument to shelf the value currently
pointed to by the data pointer. It counts as one syscall argument.

The example below consults a routine with the dividend already on the stack
and the data pointer aimed at `Divisor`. `div(unshelve, on)` counts the
existing dividend and shelves the pointed-to divisor, so `div` receives both
values. It leaves the quotient and remainder on the stack, which the routine
prints separately.

::source-example{src="syscall-unshelve-on.9t5"}

See [Data widths and the stack](data-and-stack.md#syscall-stack-convention) for
the shared argument and return-value convention.
