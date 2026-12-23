//! Host type returned by the built-in `time` syscall.

use crate::types::HostRecordDefinition;
use nineto5_core::u7;
use nineto5_lang::{
    CalendarRecordType, CalendarType, CalendarTypeDescriptor, CalendarTypeTag, CalendarValue,
    DecodeCalendarValue, Memory,
};

/// Stable host tag assigned to the BCD time record.
pub const BCD_TAG: nineto5_core::u14 = 12;
pub const BCD_TYPE_NAME: &str = "Bcd";

/// Source-level fields and types registered for the BCD host record.
pub const BCD_FIELDS: [(&str, CalendarTypeDescriptor); 3] = [
    ("second", CalendarTypeDescriptor::U7),
    ("minute", CalendarTypeDescriptor::U7),
    ("hour", CalendarTypeDescriptor::U7),
];

static BCD_DESCRIPTOR: CalendarTypeDescriptor =
    CalendarTypeDescriptor::Record(CalendarRecordType::Custom(BCD_TAG - 11), 3).with_indices(9, 9);

/// Compiler and runtime metadata for the builtin BCD record.
pub const BUILTIN_RECORD: HostRecordDefinition = HostRecordDefinition {
    name: BCD_TYPE_NAME,
    tag: BCD_TAG,
    descriptor: BCD_DESCRIPTOR,
    fields: &BCD_FIELDS,
};

/// Binary-coded decimal time record used by the host ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bcd {
    pub second: u7,
    pub minute: u7,
    pub hour: u7,
}

/// Runtime type marker for the tag 12 BCD record.
#[derive(Debug, Clone, Copy, Default)]
pub struct BcdType;

impl BcdType {
    pub const DESCRIPTOR: CalendarTypeDescriptor = BCD_DESCRIPTOR;
    pub const TYPE: Self = Self;
}

impl From<BcdType> for CalendarTypeDescriptor {
    fn from(_: BcdType) -> Self {
        BcdType::DESCRIPTOR
    }
}

impl TryFrom<CalendarTypeDescriptor> for BcdType {
    type Error = nineto5_lang::MemoryError;

    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value == Self::DESCRIPTOR {
            Ok(Self)
        } else {
            Err(nineto5_lang::MemoryError::Type(
                nineto5_lang::TypeError::Mismatch {
                    expected_type: Self::DESCRIPTOR,
                    actual_type: value,
                },
            ))
        }
    }
}

impl DecodeCalendarValue for BcdType {
    type Value = Bcd;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &Self::DESCRIPTOR
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: nineto5_core::u14,
    ) -> Result<Self::Value, nineto5_lang::MemoryError> {
        let mut fields = [0; 3];
        memory.read_ram_bytes(address, &mut fields)?;
        Ok(Bcd {
            second: fields[0],
            minute: fields[1],
            hour: fields[2],
        })
    }
}

impl CalendarValue for Bcd {
    fn calendar_type(&self) -> &dyn CalendarType {
        &BCD_DESCRIPTOR
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&nineto5_lang::SourceMap>,
        _custom_types: &dyn nineto5_lang::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(
            output,
            "Bcd(second={}, minute={}, hour={})",
            self.second, self.minute, self.hour
        )
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: nineto5_core::u14,
    ) -> Result<(), nineto5_lang::MemoryError> {
        memory.write_ram_bytes(address, &[self.second, self.minute, self.hour])?;
        Ok(())
    }
}

/// Custom type registry for the host's built-in BCD record.
#[derive(Debug, Default, Clone, Copy)]
pub struct BcdCustomTypeRegistry;

impl nineto5_lang::CalendarCustomTypeRegistry for BcdCustomTypeRegistry {
    fn custom_type(&self, tag: CalendarTypeTag) -> Option<&dyn CalendarType> {
        (tag == CalendarTypeTag::from_raw(BCD_TAG)).then_some(&BcdType::TYPE)
    }

    fn decode_value_from(
        &self,
        tag: CalendarTypeTag,
        memory: &dyn Memory,
        address: nineto5_core::u14,
    ) -> Result<alloc::boxed::Box<dyn CalendarValue>, nineto5_lang::MemoryError> {
        if tag != CalendarTypeTag::from_raw(BCD_TAG) {
            return Err(nineto5_lang::MemoryError::Unavailable);
        }
        Ok(alloc::boxed::Box::new(
            BcdType::TYPE.decode_value_from(memory, address)?,
        ))
    }
}
