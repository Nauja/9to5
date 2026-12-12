# Add custom types when embedding 9to5

An embedding host can register record types with SCK before compiling a
schedule. This lets source use host-owned types and lets typed syscall
contracts name them. At runtime, each custom record has a stable seven-bit
tag, while the compiler assigns it a type-table index local to the compiled
calendar.

## Register a record type

Enable SCK's `packer` feature, then register each host type before adding the
schedule source. Field types use SCK's `TypeExpr`; the compiler uses their
layout to calculate the record's span and field offsets.

```rust,ignore
use nineto5_sck::{Compiler, TypeExpr};

let mut compiler = Compiler::new();
let position_id = compiler.register_host_record_type(
    "Position",
    13,
    vec![
        ("x".into(), TypeExpr::U7),
        ("y".into(), TypeExpr::U7),
    ],
)?;

compiler.add_schedule_source(
    "name: Main\n---\nMon 07 Dec 2026 Start:\n  halt\nPosition Value\n",
)?;
let package = compiler.compile()?;
```

The source can use `Position` as a type name without declaring it with a
`record` block. The returned ID is a compiler-local handle for describing
field types and syscall contracts; it is not the runtime type-table index.
Register nested record types first, then refer to their IDs from the enclosing
record's fields.

## Choose tags

Tags are part of the host and schedule ABI, so assign them consistently across
all programs and versions that need to exchange these values:

- Tags 0–10 are reserved for built-in types.
- Tag 11 is the existing generic record representation used for records
  declared in 9to5 source.
- Tag 12 is reserved for the built-in `Bcd` record (`second`, `minute`,
  `hour`, each `u7`). Tags 13–127 are available for other host-defined record
  types.

`Bcd` is registered by the compiler automatically, so hosts should not
register another type with tag 12. Each other tag must be unique within a
compiler session. A compiled calendar only
includes a host record's metadata when the type is used by a label or another
used type. Its runtime descriptor contains the stable tag; record field names
and offsets remain compiler/source-map metadata.

## Declare typed syscall contracts

`time` is the built-in example: it returns a `Bcd` record using tag 12.
Schedules can declare a destination and unshelve the complete record:

```9to5
name: Clock
---
Mon 07 Dec 2026 Start:
  time
  on Now
  unshelve
  halt
Bcd Now
```

Use the returned record ID to declare the expected type for a custom syscall.
The compiler checks the stack contract while compiling schedules:

```rust,ignore
use nineto5_core::U14;
use nineto5_sck::{SyscallMapping, TypeExpr};

let mut syscalls = SyscallMapping::new();
syscalls.insert_typed(
    "draw_position".into(),
    U14::from(32),
    vec![TypeExpr::Record(U14::from(position_id))],
    Vec::new(),
);
```

Pass the mapping to `Compiler::syscall_mapping` before compiling. The host
dispatches syscall ID 32 and handles the value on the machine stack. At
runtime, get the stack entry's type-table index with `Machine::operand_stack_entries`,
then read its descriptor through the `Memory` trait:

```rust,ignore
use nineto5_lang::{CalendarTypeDescriptor, Memory};

let (_, type_index) = machine
    .operand_stack_entries()?
    .into_iter()
    .next()
    .ok_or("expected a position on the stack")?;
let expected = CalendarTypeDescriptor::from_host_record_tag(13)
    .ok_or("invalid host record tag")?;
let actual = machine.memory.get_type(type_index)?;
if actual != expected {
    return Err("unexpected stack type".into());
}
```

The runtime descriptor identifies the type by tag, not by record fields or a
global type index. Implement `CalendarValue` for the host's Rust type to encode
values on the machine stack. The trait is object-safe, so heterogeneous values
can also be held in `Box<dyn CalendarValue>`. Return a reference to its
`CalendarType` marker. The marker validates a descriptor before decoding the
payload; decoding returns a boxed `CalendarValue`:

```rust,ignore
use nineto5_lang::{
    CalendarRecordType, CalendarType, CalendarTypeDescriptor, CalendarValue,
    Machine, MachineError, MachineOptions, Memory, U7,
};

const POSITION_TYPE: CalendarTypeDescriptor = CalendarTypeDescriptor::Record(
    CalendarRecordType::Custom(U7::from(2)),
    2,
);

struct Position {
    x: U7,
    y: U7,
}

#[derive(Clone, Copy)]
struct PositionType;

const POSITION_MARKER: PositionType = PositionType;

impl From<PositionType> for CalendarTypeDescriptor {
    fn from(_: PositionType) -> Self {
        POSITION_TYPE
    }
}

impl TryFrom<CalendarTypeDescriptor> for PositionType {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        (value == POSITION_TYPE)
            .then_some(Self)
            .ok_or(MachineError::Runtime)
    }
}

impl CalendarType for PositionType {
    fn descriptor(&self) -> CalendarTypeDescriptor {
        POSITION_TYPE
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: nineto5_lang::U14,
    ) -> Result<Box<dyn CalendarValue>, MachineError> {
        let next = address.checked_add(1).ok_or(MachineError::Runtime)?;
        Ok(Box::new(Position {
            x: memory.read_ram_byte(address).map_err(MachineError::Memory)?,
            y: memory.read_ram_byte(next).map_err(MachineError::Memory)?,
        }))
    }

    fn write_encoded_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        address: nineto5_lang::U14,
        source_map: Option<&nineto5_lang::SourceMap>,
    ) -> Result<(), MachineError> {
        let value = self.decode_value_from(memory, address)?;
        value
            .write_to(output, source_map)
            .map_err(|_| MachineError::Runtime)
    }
}

impl CalendarValue for Position {
    fn calendar_type(&self) -> &dyn CalendarType {
        &POSITION_MARKER
    }

    fn write_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _source_map: Option<&nineto5_lang::SourceMap>,
    ) -> core::fmt::Result {
        write!(output, "Position(x={}, y={})", self.x, self.y)
    }

    fn encode_to(
        &self,
        memory: &mut dyn Memory,
        address: nineto5_lang::U14,
    ) -> Result<(), MachineError> {
        memory
            .write_ram_bytes(address, &[self.x, self.y])
            .map_err(MachineError::Memory)
    }
}

fn read_position<M: Memory>(
    machine: &mut Machine<M>,
) -> Result<Box<dyn CalendarValue>, MachineError> {
    machine.try_from_stack::<PositionType>()
}

fn push_position<M: Memory>(
    machine: &mut Machine<M>,
    value: &Position,
) -> Result<(), MachineError> {
    machine.encode_to_stack(value)
}

let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
let value_type = machine.try_from_calendar_type()?;
```

For a custom type, have `CalendarValue::calendar_type()` return its stable
`CalendarType` marker. The custom value is
the record kind offset, so `2` maps to tag `13`. Use the compiler's field
layout order in both conversions. The lang crate provides `types::Bcd`, which
implements `CalendarValue` with `CalendarTypeDescriptor::Record(CalendarRecordType::Bcd)`
for the built-in tag-12 `Bcd` record returned by `time`. The machine classifies
stack values directly as `CalendarTypeDescriptor`; the syscall mapping's
`TypeExpr::Record` ID remains a compile-time handle only.

## Limits

Host tags are fixed in the bytecode format. A host should reserve and document
its tag assignments, and should not reuse a tag for a different record shape
when old schedules may still run. Register nested types before the type that
uses them; self-referential and forward references are not supported by the
registration API yet.
