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
data stack. Clock and delay behavior for the builtin `sleep`, `time`, and
`millis` syscalls is provided through `TimeService`.

This example combines `print`, `println`, and `flush` to write text through
the host I/O service:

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

When embedding SCK, start with the shared mapping (enable the host crate's
`sck` feature), then add compiler
metadata for host-specific calls:

```rust,ignore
let mut syscalls = nineto5_host::compiler::builtin_syscall_mapping();
syscalls.insert_typed(
    "draw_pixel".into(),
    48,
    vec![
        nineto5_lang::CalendarTypeDescriptor::U7.into(),
        nineto5_lang::CalendarTypeDescriptor::U7.into(),
    ],
    Vec::new(),
);
let options = nineto5_sck::CompileOptions::builder()
    .syscalls(syscalls)
    .build()?;
let package = nineto5_sck::compile_path_with_options("path/to/program.9t5", &options)?;
```

The host must also dispatch ID `48` and implement the declared stack behavior.
For richer stack effects, use `SyscallMapping::insert_effect` with
`SyscallStackEffect`, `SyscallStackInput`, and `SyscallStackValueType`; their
type alternatives are `HostFieldType` values. Primitive descriptors convert
directly with `.into()`; host records use
`HostFieldType::Value(CalendarTypeDescriptor::HostRecord(...))`.
Arrays and pointers can be composed recursively, for example:

```rust,ignore
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::HostFieldType as H;

syscalls.insert_typed(
    "read_buffer".into(),
    49,
    vec![H::Array { element: Box::new(T::U7.into()), length: 16 }],
    vec![H::Pointer(Box::new(T::U7.into()))],
);
```

`insert_typed` declares consumed inputs and pushed outputs. Use
`SyscallMapping::insert_effect` for peeked or unconstrained inputs. The CLI's
`--syscall NAME=ID` option adds names to the shared builtin mapping for that
CLI invocation; custom runtime behavior still requires a host handler.

Stack contracts can refer to host-defined record types with
`CalendarTypeDescriptor::HostRecord(tag, span)`. The host registers the same
tag, source name, and field layout with `Compiler::register_host_record_type`;
SCK resolves the tag to that registered shape for verification. This avoids
depending on SCK's compiler-local record ID in a syscall contract.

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
