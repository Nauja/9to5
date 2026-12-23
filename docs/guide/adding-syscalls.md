# Add custom syscalls

An embedding host can expose its own operations to schedules through custom
syscalls. Register each call's source name, numeric ID, and stack contract with
SCK before compiling, then implement the matching ID in the runtime host's
syscall handler. SCK uses the contract to verify stack usage; the handler
consumes the arguments, performs the operation, and pushes any results. The
compiler and runtime must agree on the IDs and stack contracts whenever they
exchange compiled calendars.

## Register a syscall with SCK

When embedding SCK, start with the shared mapping (enable the host crate's
`sck` feature), then add compiler metadata for host-specific calls. For the
shared syscall names and their stack behavior, see [Syscalls and text I/O](syscalls.md).

```rust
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
For richer stack effects, build a `SyscallDefinition` and register it with the
mapping. `CalendarTypeDescriptor` converts to the default `Value` input form.
For example, this syscall consumes one `bool`, followed by one or more `u7`
values:

```rust
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::{SyscallDefinition, SyscallStackEffect, SyscallStackInput};

let effect = SyscallStackEffect::builder()
    .input(SyscallStackInput::consume(T::Bool))
    .input(SyscallStackInput::one_or_more(T::U7))
    .build()?;
let definition = SyscallDefinition::builder()
    .name("draw_many")
    .id(50)
    .effect(Some(effect))
    .build()?;
syscalls.register(definition)?;
```

The repeated input must be last. `zero_or_more(T::U7)` allows zero or more
values; `zero_or_more_any()` accepts any type and any count. `consume_any()`
accepts one value of any type. For less specialized registrations,
`insert_typed` remains available. Host records use
`HostFieldType::Value(CalendarTypeDescriptor::HostRecord(...))`.
Arrays and pointers can be composed recursively, for example:

```rust
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::HostFieldType as H;

syscalls.insert_typed(
    "read_buffer".into(),
    49,
    vec![H::Array { element: Box::new(T::U7.into()), length: 16 }],
    vec![H::Pointer(Box::new(T::U7.into()))],
);
```

When a syscall is reached, SCK has emitted explicit argument shelves from
right to left, skipped shelves for `unshelve` arguments, shelved the total
argument count, and written a zero-word terminator. The runtime executes the
shelves up to the terminator. Pop the count before reading syscall arguments:

```rust
let argument_count = machine.pop_syscall_argument_count()?;
```

This count is zero for bare calls such as `draw_pixel` and otherwise includes
every inline argument, including each `unshelve`. It is stored in a character
shelf, allowing up to 127 arguments per call. Explicit arguments are shelved
in reverse source order, leaving the leftmost source argument on top.
Arguments marked `unshelve` are already on the stack and have no corresponding
shelve instruction.

`insert_typed` declares consumed inputs and pushed outputs. The CLI's
`--syscall NAME=ID` option adds names to the shared builtin mapping for that
CLI invocation; custom runtime behavior still requires a host handler.

Stack contracts can refer to host-defined record types with
`CalendarTypeDescriptor::HostRecord(tag, span)`. The host registers the same
tag, source name, and field layout with `Compiler::register_record`;
SCK resolves the tag to that registered shape for verification. This avoids
depending on SCK's compiler-local record ID in a syscall contract.
