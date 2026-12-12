# Add custom types when embedding 9to5

An embedding host can register record layouts with SCK before compiling a
schedule, then provide matching Rust value types to the runtime. The compiler
assigns each used type a local type-table index. Hosts identify custom record
types by stable seven-bit tags, so the same tag must describe the same layout
whenever compiled calendars and hosts exchange values.

## Register a record with SCK

Enable SCK's `packer` feature, then register the host record before adding
schedule source. Field types use `TypeExpr`; SCK calculates field offsets and
the record's payload span from that layout.

```rust,ignore
use nineto5_core::u14;
use nineto5_sck::{Compiler, SyscallMapping, TypeExpr};

let mut compiler = Compiler::new();
let position_id = compiler.register_host_record_type(
    "Position",
    13,
    vec![
        ("x".into(), TypeExpr::U7),
        ("y".into(), TypeExpr::U7),
    ],
)?;

let mut syscalls = SyscallMapping::new();
syscalls.insert_typed(
    "draw_position".into(),
    u14::from(32),
    vec![TypeExpr::Record(position_id)],
    Vec::new(),
);
compiler = compiler.syscall_mapping(syscalls);
```

Pass the configured compiler to your normal source-compilation flow. The
returned ID is an SCK record identifier for type expressions; it is not the
runtime type-table index. The schedule can use `Position` as a type name without
a source `record` declaration. Register nested host records before records that
refer to them.

## Choose a stable tag

Tags are part of the host and schedule ABI:

- Tags 0–10 are built-in types.
- Tag 11 is the generic record representation for records declared in source.
- Tag 12 is the built-in `Bcd` record (`second`, `minute`, `hour`, each `u7`).
- Tags 13–127 are available for other host-defined record types.

SCK registers `Bcd` automatically. Do not register another type with tag 12.
Each other tag must be unique in a compiler session. A compiled calendar only
needs a type-table entry for types used by its labels or other used types. The
table index is local to that calendar; the tag is the stable host identity.

## Implement the runtime value and type marker

Implement `CalendarValue` for the host value and `DecodeCalendarValue` for its
type marker. The marker validates the descriptor and decodes the payload; the
value encodes its payload and formats itself. The descriptor's custom record
kind is `Custom(tag - 11)`, so tag 13 uses `Custom(2)`.

```rust,ignore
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

The host can then use the current stack API in its syscall handler. `pop_value`
checks the descriptor and decodes the payload; `push_value` writes a value back
onto the stack:

```rust,ignore
use nineto5_lang::Stack;

let position: Position = machine.pop_value::<PositionType>()?;
machine.push_value(&position)?;
```

## Register custom types for formatting

The runtime registry lets print services format and decode host-defined values.
Implement it for the host's type set, then pass it to the print service. Keep
the type marker available as a static value so `custom_type` can return a
reference to it.

```rust,ignore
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

```rust,ignore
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

## Built-in Bcd example

The `time` syscall demonstrates a built-in host record. It pushes a `Bcd`
record using tag 12 and stores `second`, `minute`, and `hour` in that order,
each as packed BCD in a `u7`. For example, 23:45:59 is encoded as `0x59`,
`0x45`, and `0x23`. The language crate provides `Bcd` and `BcdType`; hosts
without a wall clock can report a runtime error for `time`.

## Limits

Reserve and document host tag assignments. Do not reuse a tag for a different
record shape while older compiled schedules may still run. Register nested
types before the types that refer to them; self-referential and forward
references are not supported by SCK's host record registration API.
