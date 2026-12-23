use core::fmt::{self, Write as FmtWrite};

use super::calendar_type::CalendarType;
use crate::{u14, CalendarTypeDescriptor, CalendarValue, Memory, SourceMap};

/// A view over a contiguous array payload in VM RAM.
pub struct Array {
    /// Type marker for this array's element type and payload span.
    pub array_type: ArrayType,
    /// RAM address of the array's first payload cell.
    pub address: u14,
}

impl super::calendar_type::DecodeCalendarValue for ArrayType {
    type Value = Array;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &self.descriptor
    }

    fn decode_value_from(
        &self,
        _memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(Array::new(*self, address))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ArrayType {
    pub descriptor: CalendarTypeDescriptor,
}

impl From<ArrayType> for CalendarTypeDescriptor {
    fn from(value: ArrayType) -> Self {
        value.descriptor
    }
}

impl TryFrom<CalendarTypeDescriptor> for ArrayType {
    type Error = crate::MemoryError;
    fn try_from(descriptor: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if descriptor.array_element().is_some() {
            Ok(Self { descriptor })
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::Array,
                actual_type: descriptor,
            }))
        }
    }
}

impl ArrayType {}

impl Array {
    pub const fn new(descriptor: ArrayType, address: u14) -> Self {
        Self {
            array_type: descriptor,
            address,
        }
    }
}

impl fmt::Debug for Array {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Array")
            .field("array_type", &self.array_type)
            .field("address", &self.address)
            .finish()
    }
}

impl CalendarValue for Array {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &self.array_type
    }

    fn write_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> fmt::Result {
        let element_index = u14::from(
            self.array_type
                .descriptor
                .array_element()
                .ok_or(fmt::Error)?,
        );
        let element_kind = memory
            .get_type(u8::try_from(element_index).map_err(|_| fmt::Error)?)
            .map_err(|_| fmt::Error)?;
        let total_span = usize::from(self.array_type.descriptor.value_span);
        let stride = usize::from(element_kind.value_span().max(1));
        let count = total_span / stride;

        if element_kind.is_char() {
            const CHUNK_SIZE: usize = 32;
            let mut chunk = [0; CHUNK_SIZE];
            let start = usize::from(self.address);
            for offset in (0..count).step_by(CHUNK_SIZE) {
                let chunk_len = (count - offset).min(CHUNK_SIZE);
                let chunk_start = start
                    .checked_add(offset)
                    .and_then(|index| u14::try_from(index).ok())
                    .ok_or(fmt::Error)?;
                match memory.read_ram_bytes(chunk_start, &mut chunk[..chunk_len]) {
                    Ok(()) => {
                        let text_len = chunk[..chunk_len]
                            .iter()
                            .position(|&byte| byte == 0)
                            .unwrap_or(chunk_len);
                        if text_len != 0 {
                            let text =
                                core::str::from_utf8(&chunk[..text_len]).map_err(|_| fmt::Error)?;
                            output.write_str(text)?;
                        }
                        if text_len != chunk_len {
                            return Ok(());
                        }
                    }
                    Err(_) => {
                        for inner in 0..chunk_len {
                            let index = start
                                .checked_add(offset + inner)
                                .and_then(|index| u14::try_from(index).ok())
                                .ok_or(fmt::Error)?;
                            let byte = memory.read_ram_byte(index).map_err(|_| fmt::Error)?;
                            if byte == 0 {
                                return Ok(());
                            }
                            output.write_char(char::from(byte))?;
                        }
                    }
                }
            }
            return Ok(());
        }

        output.write_char('[')?;
        for item in 0..count {
            if item != 0 {
                output.write_str(", ")?;
            }
            let item_address = usize::from(self.address)
                .checked_add(item.saturating_mul(stride))
                .and_then(|index| u14::try_from(index).ok())
                .ok_or(fmt::Error)?;
            element_kind
                .write_value_to(output, memory, item_address, source_map, custom_types)
                .map_err(|_| fmt::Error)?;
        }
        output.write_char(']')
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: u14,
    ) -> Result<(), crate::MemoryError> {
        memory.copy_ram_range(
            self.address,
            address,
            usize::from(self.array_type.descriptor.value_span),
        )?;
        Ok(())
    }
}
