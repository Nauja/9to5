use core::fmt::Write as FmtWrite;
use core::ops::Not;

use crate::{
    u14, CalendarType, CalendarTypeDescriptor, CalendarValue, MachineError, Memory, SourceMap,
};

/// A typed pointer into the VM's RAM address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ptr {
    /// Type marker for this pointer's target type.
    pub ptr_type: PtrType,
    /// RAM address stored in this pointer value.
    pub address: u14,
}

impl Not for Ptr {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.address == 0,
        }
    }
}

impl core::ops::Shl<usize> for Ptr {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self::new(
            self.ptr_type,
            super::shift_raw(self.address, shift, 14, true),
        )
    }
}

impl core::ops::Shr<usize> for Ptr {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self::new(
            self.ptr_type,
            super::shift_raw(self.address, shift, 14, false),
        )
    }
}

impl super::calendar_type::DecodeCalendarValue for PtrType {
    type Value = Ptr;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &self.descriptor
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(Ptr::new(
            *self,
            memory
                .read_ram_word(address)
                .map_err(MachineError::Memory)?,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtrType {
    pub descriptor: CalendarTypeDescriptor,
}

impl From<PtrType> for CalendarTypeDescriptor {
    fn from(value: PtrType) -> Self {
        value.descriptor
    }
}

impl TryFrom<CalendarTypeDescriptor> for PtrType {
    type Error = MachineError;
    fn try_from(descriptor: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if descriptor.pointer_target().is_some() {
            Ok(Self { descriptor })
        } else {
            Err(MachineError::ExpectedTypeCategory {
                expected: "a pointer type",
                actual_type: descriptor,
            })
        }
    }
}

impl PtrType {}

impl Default for Ptr {
    fn default() -> Self {
        Self::new(
            PtrType {
                descriptor: CalendarTypeDescriptor::Ptr(0),
            },
            u14::from(0u16),
        )
    }
}

impl Ptr {
    pub const fn new(descriptor: PtrType, address: u14) -> Self {
        Self {
            ptr_type: descriptor,
            address,
        }
    }
}

impl CalendarValue for Ptr {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &self.ptr_type
    }

    fn write_value_to(
        &self,
        output: &mut dyn FmtWrite,
        _memory: &dyn Memory,
        _source_map: Option<&SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        #[cfg(feature = "source-map")]
        if let Some(source_day) = _source_map.and_then(|map| map.source_day_for_day(self.address)) {
            return output.write_str(&crate::day_to_iso(source_day));
        }

        write!(output, "0x{:04X}", self.address)
    }

    fn print_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        let target_index = self
            .ptr_type
            .descriptor
            .pointer_target()
            .ok_or(core::fmt::Error)?;
        memory
            .get_type(target_index)
            .map_err(|_| core::fmt::Error)?
            .write_value_to(output, memory, self.address, source_map, custom_types)
            .map_err(|_| core::fmt::Error)
    }

    fn encode_value_to(&self, memory: &mut dyn Memory, address: u14) -> Result<(), MachineError> {
        let element_type = self.ptr_type.descriptor.pointer_target().ok_or(
            MachineError::ExpectedTypeCategory {
                expected: "a pointer type",
                actual_type: self.ptr_type.descriptor,
            },
        )?;
        let target_type = memory
            .get_type(element_type)
            .map_err(MachineError::Memory)?;
        if target_type.is_empty() {
            return Err(MachineError::InvalidTypeIndex(element_type));
        }
        let value = self.address;
        memory
            .write_ram_bytes(
                address,
                &[
                    (value & 0x7f) as crate::u7,
                    ((value >> 7) & 0x7f) as crate::u7,
                ],
            )
            .map_err(MachineError::Memory)
    }
}
