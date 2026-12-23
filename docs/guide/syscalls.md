# Syscalls and text I/O

Syscall names are resolved by the host's compiler mapping. The language and
SCK do not reserve names or assign builtin syscall IDs. The `nineto5-host`
crate provides the standard `Syscall` ID enum, runtime handler, and (behind
the `sck` feature) `compiler::builtin_syscall_mapping()`, which recognizes
names such as `print`, `brief`, and `sleep`. A different host can supply a
different mapping and handler. Keep their IDs and stack behavior aligned.
Syscalls exchange typed arguments and results through the data stack. Syscalls
must be called with parentheses, including calls with no arguments. A syscall
can receive inline arguments, for example
`println('H')` or `sleep(250)`. SCK emits explicit argument shelves from right
to left, skips shelf instructions for `unshelve` arguments, then shelves the
total argument count and writes a zero-word terminator. The runtime executes
the shelves until that terminator. The host dispatch loop pops the count with
`machine.pop_syscall_argument_count()` and passes it to `SyscallHandler`.
The count is stored in a character shelf and supports up to 127 arguments per
call.
Clock and delay behavior for the builtin `sleep`, `time`, and `millis` syscalls
is provided through `TimeService`.

`print` and `println` accept one or more arguments. They format values in
argument order with one space between values; `println` also ends with a
newline. For example, `println('Hello', 2026)` prints `Hello 2026` followed by
a newline. Both calls require at least one argument.

This example passes typed values directly to `print` and `println`, then calls
`flush` without arguments:

::source-example{src="docs/syscalls/text-output.9t5"}

## Text input and output

`print` and `println` format each counted value in order and remove it from the
stack. `brief` reads and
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

The value expressions `type(...)`, `span(...)`, and `length(...)` are
resolved when the schedule is compiled. They accept a type expression or label;
the resulting value is stored in the compiled program.

## Builtin host syscalls

The following names and behaviors are provided by the shared host mapping and
`HostSyscallHandler` from `nineto5-host`. Other hosts can use that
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
- **I²C:** `i2cselect` pops a `u7` device address, then a `u14` bus index, and
  stores the selection in the current host return frame. `i2cread` reads one
  byte from that device and pushes it as `u14`; `i2cwrite` pops a `u14` value
  from 0 through 255 and writes it as one byte. These syscalls require the
  host's `embedded` feature, an I²C service, and a machine using
  `HostReturnFrame`. Missing support, selection, bus, or device I/O produces a
  runtime error.
- **SPI:** `spiselect` selects a configured SPI device by its `u14` device
  index. `spitransfer` takes a pointer to an array of `u14` byte values,
  transmits those bytes in one full-duplex transaction, writes the received
  bytes back into the array, and removes the pointer from the stack. The host
  supplies device configuration and an SPI service; both selections are kept
  in the current `HostReturnFrame`.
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
argument, but does not add another value to the stack. Put `unshelve`
arguments after any explicit values. Once an `unshelve` appears, no explicit
value may follow it.

```9to5
mysyscall(3, unshelve, unshelve, unshelve)
```

This call reports four arguments to the host: `3` is shelved first, followed
by three values already on the stack. A form such as
`mysyscall(3, unshelve, 2)` is invalid because explicit values cannot come
after an `unshelve` argument.

## Passing the data-pointer value

Use the `on` keyword as a syscall argument to shelf the value currently
pointed to by the data pointer. It counts as one syscall argument.

The example below consults a routine with the divisor already on the stack
and the data pointer aimed at `Dividend`. `div(on, unshelve)` shelves the
pointed-to dividend, then counts the existing divisor, so `div` receives its
arguments in source order. It leaves the quotient and remainder on the stack,
which the routine prints separately.

::source-example{src="syscall-unshelve-on.9t5"}

See [Data widths and the stack](data-and-stack.md#syscall-stack-convention) for
the shared argument and return-value convention.
