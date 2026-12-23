use super::calendar_type::CalendarType;
use crate::{u14, CalendarTypeDescriptor, CalendarValue, Memory};
#[cfg(feature = "source-map")]
use crate::{CalendarTypeIndex, U7_MAX};

/// A generic legacy record value, identified by its compiler record index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub record_type: GenericRecordType,
    pub address: u14,
}

impl super::calendar_type::DecodeCalendarValue for GenericRecordType {
    type Value = Record;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &self.descriptor
    }

    fn decode_value_from(
        &self,
        _memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(Record {
            address,
            record_type: *self,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenericRecordType {
    pub descriptor: CalendarTypeDescriptor,
}

impl From<GenericRecordType> for CalendarTypeDescriptor {
    fn from(value: GenericRecordType) -> Self {
        value.descriptor
    }
}

impl TryFrom<CalendarTypeDescriptor> for GenericRecordType {
    type Error = crate::MemoryError;
    fn try_from(descriptor: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if descriptor.is_generic_record() {
            Ok(Self { descriptor })
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::GenericRecord,
                actual_type: descriptor,
            }))
        }
    }
}

impl Default for Record {
    fn default() -> Self {
        Self::new(
            0,
            GenericRecordType {
                descriptor: CalendarTypeDescriptor::Record(
                    crate::types::CalendarRecordType::Generic,
                    0,
                ),
            },
        )
    }
}

impl Record {
    pub const fn new(address: u14, descriptor: GenericRecordType) -> Self {
        Self {
            address,
            record_type: descriptor,
        }
    }
}

impl CalendarValue for Record {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &self.record_type
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        #[cfg(feature = "source-map")]
        {
            let mut index = 0;
            let type_index = loop {
                if index > u14::from(U7_MAX) {
                    return Err(core::fmt::Error);
                }
                let type_index =
                    CalendarTypeIndex::try_from(index).map_err(|_| core::fmt::Error)?;
                if memory.get_type(type_index).ok() == Some(&self.record_type.descriptor) {
                    break type_index;
                }
                index = index.checked_add(1).ok_or(core::fmt::Error)?;
            };
            if let Some(record) = source_map.and_then(|source_map| {
                source_map
                    .record_types
                    .iter()
                    .find(|record| record.type_index == u8::try_from(type_index).ok())
            }) {
                output.write_str(&record.name)?;
                output.write_char('(')?;
                for (index, field) in record.fields.iter().enumerate() {
                    if index != 0 {
                        output.write_str(", ")?;
                    }
                    output.write_str(&field.name)?;
                    output.write_char('=')?;
                    let field_address = usize::from(self.address)
                        .checked_add(usize::from(field.offset))
                        .and_then(|address| u14::try_from(address).ok())
                        .ok_or(core::fmt::Error)?;
                    let field_type = memory
                        .get_type(u8::try_from(field.kind).map_err(|_| core::fmt::Error)?)
                        .map_err(|_| core::fmt::Error)?;
                    field_type
                        .write_value_to(output, memory, field_address, source_map, custom_types)
                        .map_err(|_| core::fmt::Error)?;
                }
                return output.write_char(')');
            }
        }
        #[cfg(not(feature = "source-map"))]
        let _ = (source_map, custom_types, memory);

        output.write_str("record")
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: u14,
    ) -> Result<(), crate::MemoryError> {
        if !self.record_type.descriptor.is_generic_record() {
            return Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::GenericRecord,
                actual_type: self.record_type.descriptor,
            }));
        }
        let span = self.record_type.descriptor.value_span;
        memory.copy_ram_range(self.address, address, usize::from(span))?;
        Ok(())
    }
}
