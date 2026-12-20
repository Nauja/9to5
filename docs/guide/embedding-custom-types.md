# Add custom types

An embedding host can register record layouts with SCK before compiling a
schedule, then provide matching Rust value types to the runtime. The compiler
assigns each used type a local type-table index. Hosts identify custom record
types by stable tags, so the same tag must describe the same layout
whenever compiled calendars and hosts exchange values.

## Register a record with SCK

Enable `nineto5-host`'s `sck` and `packer` features, then register the host
record before adding schedule source. Add `nineto5-sck` as a direct dependency
when calling its compiler API. Field types use `HostFieldType` values; SCK
calculates field offsets and the record's payload span. These host configuration
APIs use descriptors and layout metadata instead of SCK's compile-time
`TypeExpr` representation.

```toml
[dependencies]
nineto5-lang = { version = "0.3", default-features = false, features = ["alloc", "source-map"] }
nineto5-host = { version = "0.3", features = ["sck", "packer"] }
nineto5-sck = { version = "0.3", default-features = false }
```

Convert primitive descriptors with `.into()`. Use `HostFieldType::Array {
element, length }` for fixed-size arrays and
`HostFieldType::Pointer(target)` for pointer fields. The nested value is another
`HostFieldType`, so layouts can combine these forms without depending on local
type-table indices. For example, a 16-byte buffer field is
`HostFieldType::Array { element: Box::new(T::U7.into()), length: 16 }`.

```rust
use nineto5_core::u14;
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::{Compiler, HostFieldType, SyscallMapping};

let mut compiler = Compiler::builder().build()?;
compiler.register_record(
    "Position",
    13,
    vec![
        ("x".into(), T::U7.into()),
        ("y".into(), T::U7.into()),
    ],
)?;

let mut syscalls = SyscallMapping::new();
syscalls.insert_typed(
    "draw_position".into(),
    u14::from(32),
    vec![HostFieldType::Value(T::HostRecord(13, 2).unwrap())],
    Vec::new(),
);
compiler.syscall_mapping = Some(syscalls);
```

This mapping is host-provided compiler metadata. SCK does not define a builtin
syscall enum or assume that a name has a fixed ID or stack effect. The runtime
host must implement the same ID and contract. `nineto5-host` exposes the
standard ID enum as `nineto5_host::syscall::Syscall`; the host crate's
`sck` feature provides the default mapping from
`nineto5_host::compiler::builtin_syscall_mapping()`. A host can extend or
reconfigure that mapping before compiling. Hosts with their own syscall set
can start from `SyscallMapping::new()` instead.

Pass the configured compiler to your normal source-compilation flow. The
returned ID is an SCK-local record identifier, not the runtime type-table
index. Use a `CalendarTypeDescriptor::HostRecord(tag, span)` in syscall stack
contracts to refer to a host type by its stable tag instead of that local ID.
The declared span must match the registered field layout. A generic record
descriptor (tag 11) accepts any source-defined record. The schedule can use
`Position` as a type name without a source `record` declaration. Register
nested host records before records that refer to them.

## Choose a stable tag

Tags are part of the host and schedule ABI:

- Tags 0–10 are built-in types.
- Tag 11 is the generic record representation for records declared in source.
- Tags 12–16383 are available for host-defined record types.

SCK does not reserve tag 12 or assign meaning to any host tag. The standard
`nineto5-host` runtime assigns tag 12 to its `Bcd` record because its builtin
`time` syscall returns that type. Other hosts can assign tag 12 to a different
record shape. Each host record tag must be unique in a compiler session and its runtime registry. A
compiled calendar only needs a type-table entry for types used by its labels or
other used types. The table index is local to that calendar; the tag is the
stable host identity.

## Implement the runtime value and type marker

Implement `CalendarValue` for the host value and `DecodeCalendarValue` for its
type marker. The marker validates the descriptor and decodes the payload; the
value encodes its payload and formats itself. The descriptor's custom record
kind is `Custom(tag - 11)`, so tag 12 uses `Custom(1)` and tag 13 uses
`Custom(2)`.

```rust
use core::fmt::Write as _;
use nineto5_core::{u14, u7};
use nineto5_lang::{
    CalendarCustomTypeRegistry, CalendarRecordType, CalendarType,
    CalendarTypeDescriptor, CalendarTypeTag, CalendarValue,
    DecodeCalendarValue, MachineError, Memory, SourceMap,
};

const POSITION_DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::Record(
    CalendarRecordType::Custom(2),
    2,
);

#[derive(Debug, Clone, Copy)]
struct Position {
    x: u7,
    y: u7,
}

#[derive(Debug, Clone, Copy)]
struct PositionType;
static POSITION_TYPE: PositionType = PositionType;

impl From<PositionType> for CalendarTypeDescriptor {
    fn from(_: PositionType) -> Self {
        POSITION_DESCRIPTOR
    }
}

impl TryFrom<CalendarTypeDescriptor> for PositionType {
    type Error = MachineError;

    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        (value == POSITION_DESCRIPTOR)
            .then_some(Self)
            .ok_or(MachineError::Runtime)
    }
}

impl DecodeCalendarValue for PositionType {
    type Value = Position;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &POSITION_DESCRIPTOR
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: u14,
    ) -> Result<Position, MachineError> {
        let y_address = address.checked_add(1).ok_or(MachineError::Runtime)?;
        Ok(Position {
            x: memory.read_ram_byte(address).map_err(MachineError::Memory)?,
            y: memory.read_ram_byte(y_address).map_err(MachineError::Memory)?,
        })
    }
}

impl CalendarValue for Position {
    fn calendar_type(&self) -> &dyn CalendarType {
        &POSITION_TYPE
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&SourceMap>,
        _custom_types: &dyn CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(output, "Position(x={}, y={})", self.x, self.y)
    }

    fn encode_value_to(&self, memory: &mut dyn Memory, address: u14)
        -> Result<(), MachineError>
    {
        memory
            .write_ram_bytes(address, &[self.x, self.y])
            .map_err(MachineError::Memory)
    }
}
```

## Configure SCK to always emit custom built-ins

Use the compiler builder's `builtin_types` setting when a descriptor must be
present in every calendar compiled by that compiler. The host supplies all
nine primitive descriptors and any custom descriptors, assigning each one a
type-table index. SCK recognizes primitive types by their tags; it does not
reserve particular indices for them. The descriptors may be supplied in any
order and may use any unique seven-bit indices. Unassigned slots are kept as
empty entries. Custom descriptors are emitted even when a schedule does not
use them.

```rust
use nineto5_lang::CalendarTypeDescriptor;
use nineto5_sck::{Compiler, HostFieldType};

// This host assigns Position index 0 and places primitive types at indices 1–9.
let mut builtin_types = vec![
    POSITION_DESCRIPTOR.with_indices(0, 0),
    CalendarTypeDescriptor::Label.with_indices(1, 1),
    CalendarTypeDescriptor::Bool.with_indices(2, 2),
    CalendarTypeDescriptor::Char.with_indices(3, 3),
    CalendarTypeDescriptor::U7.with_indices(4, 4),
    CalendarTypeDescriptor::I7.with_indices(5, 5),
    CalendarTypeDescriptor::U14.with_indices(6, 6),
    CalendarTypeDescriptor::I14.with_indices(7, 7),
    CalendarTypeDescriptor::F14.with_indices(8, 8),
    CalendarTypeDescriptor::Type.with_indices(9, 9),
];

let mut compiler = Compiler::builder()
    .packer(Box::new(packer))
    .builtin_types(builtin_types)
    .build()?;
let position_id = compiler.register_record(
    "MySchedule.Position",
    13,
    vec![
        ("x".into(), CalendarTypeDescriptor::U7.into()),
        ("y".into(), CalendarTypeDescriptor::U7.into()),
    ],
)?;
```

A bare record name such as `Position` registers a global type. Qualify the name
as `MySchedule.Position` to register it for one schedule. The qualified form
can be registered before that schedule is loaded, just like a host label.

The SCK discovers the registered record descriptor when it is used. It does
not register a source-level name or field layout from a descriptor alone, so call
`register_record` as well when schedules need to declare or construct
the record. A bare `Compiler::builder()` does not assign or reserve primitive
indices; each host must provide all nine primitive descriptors in
`builtin_types`. Primitive indices can be above 8, with skipped indices kept
empty. The host's `nineto5_host::compiler::configure_compiler` helper selects
the standard primitive mapping and registers the `Bcd` layout used by the
builtin `time` syscall; SCK itself has no such host-specific registration.

The host can then use the current stack API in its syscall handler. `pop_value`
checks the descriptor and decodes the payload; `push_value` writes a value back
onto the stack:

```rust
use nineto5_lang::Stack;

let position: Position = machine.pop_value::<PositionType>()?;
machine.push_value(&position)?;
```

## Register custom types for formatting

The runtime registry lets print services format and decode host-defined values.
Implement it for the host's type set, then pass it to the print service. Keep
the type marker available as a static value so `custom_type` can return a
reference to it.

```rust
struct HostTypes;

impl CalendarCustomTypeRegistry for HostTypes {
    fn custom_type(&self, tag: CalendarTypeTag) -> Option<&dyn CalendarType> {
        match tag {
            CalendarTypeTag::CustomType13 => Some(&POSITION_TYPE),
            _ => None,
        }
    }

    fn decode_value_from(
        &self,
        tag: CalendarTypeTag,
        memory: &dyn Memory,
        address: u14,
    ) -> Result<Box<dyn CalendarValue>, MachineError> {
        match tag {
            CalendarTypeTag::CustomType13 => {
                Ok(Box::new(PositionType.decode_value_from(memory, address)?))
            }
            _ => Err(MachineError::Runtime),
        }
    }
}
```

```rust
let print_service = WritePrintServiceBuilder::default()
    .writer(StdoutWriter)
    .custom_type_registry(HostTypes)
    .build()?;
```

`CalendarTypeDescriptor::decode_value_from` and the print syscalls use this
registry when they encounter a custom tag. `custom_type` supplies the type
marker for formatting; `decode_value_from` constructs an erased
`Box<dyn CalendarValue>` for generic decoding. For a type used only by typed
syscall handling, a print registry is not required: the syscall can decode it
through `Stack::pop_value::<PositionType>()`.

## Builtin Bcd example

The builtin `time` syscall demonstrates a host-provided record. The host crate
provides the `Bcd` value, `BcdType` marker, and custom type registry. It pushes
a `Bcd` record using tag 12 and stores `second`, `minute`, and `hour` in that order,
each as packed BCD in a `u7`. For example, `23:45:59` is encoded as `0x59`,
`0x45`, and `0x23`. The syscall reports the host's local wall-clock time;
standard OS and browser hosts use the user's local timezone, while embedded
hosts supply their device clock value. Hosts without a wall clock can report a
runtime error for `time`; the language crate has no built-in Bcd type or tag
assignment.

## Limits

Reserve and document host tag assignments. Do not reuse a tag for a different
record shape while older compiled schedules may still run. Register nested
types before the types that refer to them; self-referential and forward
references are not supported by SCK's host record registration API.
