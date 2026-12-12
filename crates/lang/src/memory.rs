//! Primitive runtime memory interface used by the bytecode machine.

use crate::calendar::Label;
use crate::std::string::String;
use crate::types::{
    CalendarPrimitiveType, CalendarPrimitiveValue, CalendarType, DecodeCalendarValue, Numeric,
    NumericType,
};
use crate::{CalendarTypeDescriptor, CalendarTypeIndex, MachineError};
use nineto5_core::{u14, u7, U14_MAX, U7_MAX};

/// A memory access rejected because the address is outside the calendar range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    Unavailable,
    OutOfRange,
}

impl MemoryError {
    pub fn message(self) -> String {
        match self {
            Self::Unavailable => "memory backend is unavailable".into(),
            Self::OutOfRange => "memory access is outside the 14-bit address range".into(),
        }
    }
}

/// Primitive memory access required by the interpreter.
///
/// Higher-level operations such as typed serialization, range clearing, and
/// copying are implemented by `Machine`, leaving each backend free to optimize
/// access to its own representation.
pub trait Memory {
    /// Program address of the first instruction to execute.
    fn start_address(&self) -> u14;
    /// Empty-stack boundary in the zero-based RAM address space. The stack
    /// grows down from this exclusive boundary. The 14-bit address type cannot
    /// represent 16,384, so a full 16K-byte RAM reports 16,383.
    fn stack_pointer_start(&self) -> u14;
    /// Read one descriptor from the fixed type table.
    fn get_type(&self, index: CalendarTypeIndex) -> Result<&CalendarTypeDescriptor, MemoryError>;
    /// Find a type-table index for a calendar type marker.
    fn get_type_index<T: CalendarType + ?Sized>(
        &self,
        calendar_type: &T,
    ) -> Result<CalendarTypeIndex, MachineError>
    where
        Self: Sized,
    {
        let mut index = 0;
        while index <= u14::from(U7_MAX) {
            let type_index =
                CalendarTypeIndex::try_from(index).map_err(|_| MachineError::Runtime)?;
            if self.get_type(type_index).ok() == Some(calendar_type.descriptor()) {
                return Ok(type_index);
            }
            index = index.checked_add(1).ok_or(MachineError::Runtime)?;
        }
        Err(MachineError::Runtime)
    }
    /// Decode a label entry by index from the label tables.
    fn get_label(&self, index: u14) -> Result<Label, MemoryError>;

    /// Read the complete 14-bit value, failing if the address is outside memory.
    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError>;

    /// Read one byte from the dedicated RAM address space.
    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError>;
    /// Write one byte to the dedicated RAM address space.
    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError>;

    /// Read the type-table index stored immediately before a value's payload.
    fn read_type(&self, address: u14) -> Result<CalendarTypeIndex, MachineError> {
        let type_address = address.checked_sub(1).ok_or(MachineError::Runtime)?;
        self.read_ram_byte(type_address)
            .map_err(MachineError::Memory)
    }

    /// Set the bits selected by `mask` in one RAM byte, preserving all others.
    fn or_ram_byte(&mut self, address: u14, mask: u7) -> Result<(), MemoryError> {
        let value = self.read_ram_byte(address)? | (mask & 0x7f);
        self.write_ram_byte(address, value)
    }

    /// Read a contiguous range in the dedicated RAM address space.
    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError>;
    /// Write a contiguous range in the dedicated RAM address space.
    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError>;

    /// Read two consecutive seven-bit RAM cells as a little-endian 14-bit word.
    fn read_ram_word(&self, address: u14) -> Result<u14, MemoryError> {
        let low = self.read_ram_byte(address)?;
        let next = usize::from(address)
            .checked_add(1)
            .and_then(|next| u14::try_from(next).ok())
            .ok_or(MemoryError::OutOfRange)?;
        let high = self.read_ram_byte(next)?;
        Ok(u16::from(low) | (u16::from(high) << 7))
    }

    /// Clear `count` consecutive bytes in the dedicated RAM address space.
    /// The default writes fixed-size zero chunks; backends with directly
    /// addressable RAM can override this with an in-place fill.
    fn clear_ram_range(&mut self, start: u14, count: usize) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let _end = start
            .checked_add(count)
            .filter(|&end| end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        if count == 0 {
            return Ok(());
        }

        const CHUNK_SIZE: usize = 32;
        let zeros = [0; CHUNK_SIZE];
        let mut offset = 0;
        while offset < count {
            let chunk_len = (count - offset).min(CHUNK_SIZE);
            let address = u14::try_from(start + offset).map_err(|_| MemoryError::OutOfRange)?;
            self.write_ram_bytes(address, &zeros[..chunk_len])?;
            offset += chunk_len;
        }
        Ok(())
    }

    /// Clear the bits selected by each mask in a contiguous RAM range. A zero
    /// mask leaves its corresponding byte unchanged. Backends may override
    /// this to apply masks more efficiently in their storage.
    fn clear_ram_bits(&mut self, start: u14, masks: &[u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        start
            .checked_add(masks.len())
            .filter(|&end| end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        for (offset, &mask) in masks.iter().enumerate() {
            let mask = mask & 0x7f;
            if mask == 0 {
                continue;
            }
            let address = u14::try_from(start + offset).map_err(|_| MemoryError::OutOfRange)?;
            let value = self.read_ram_byte(address)? & !mask;
            self.write_ram_byte(address, value)?;
        }
        Ok(())
    }

    /// Copy a non-overlapping range within this memory's RAM address space.
    /// Backends may override this to optimize copies in their own storage.
    fn copy_ram_range(
        &mut self,
        source: u14,
        destination: u14,
        count: usize,
    ) -> Result<(), MemoryError> {
        let source_start = usize::from(source);
        let destination_start = usize::from(destination);
        let max_end = usize::from(U14_MAX) + 1;
        source_start
            .checked_add(count)
            .filter(|&end| end <= max_end)
            .ok_or(MemoryError::OutOfRange)?;
        destination_start
            .checked_add(count)
            .filter(|&end| end <= max_end)
            .ok_or(MemoryError::OutOfRange)?;
        if count == 0 {
            return Ok(());
        }

        const CHUNK_SIZE: usize = 32;
        let mut buffer = [0; CHUNK_SIZE];
        let mut offset = 0;
        while offset < count {
            let chunk_len = (count - offset).min(CHUNK_SIZE);
            let source_chunk =
                u14::try_from(source_start + offset).map_err(|_| MemoryError::OutOfRange)?;
            let destination_chunk =
                u14::try_from(destination_start + offset).map_err(|_| MemoryError::OutOfRange)?;
            self.read_ram_bytes(source_chunk, &mut buffer[..chunk_len])?;
            self.write_ram_bytes(destination_chunk, &buffer[..chunk_len])?;
            offset += chunk_len;
        }
        Ok(())
    }

    /// Read a primitive Rust value from its payload.
    fn read_primitive<V: CalendarPrimitiveValue>(
        &self,
        address: u14,
    ) -> Result<V::Scalar, MachineError>
    where
        Self: Sized,
    {
        <V::Type as CalendarPrimitiveType<V::Scalar>>::read_value(self, address)
    }

    /// Read a primitive Rust value from its payload address, validating the
    /// type-index cell immediately before it.
    fn read_primitive_with_type<V: CalendarPrimitiveValue>(
        &self,
        address: u14,
    ) -> Result<V::Scalar, MachineError>
    where
        Self: Sized,
    {
        let type_index = self.read_type(address)?;
        let actual_type = self.get_type(type_index).map_err(MachineError::Memory)?;
        if *actual_type != <V::Type as CalendarPrimitiveType<V::Scalar>>::DESCRIPTOR {
            return Err(MachineError::Runtime);
        }
        <V::Type as CalendarPrimitiveType<V::Scalar>>::read_value(self, address)
    }

    /// Encode a primitive Rust value's payload at `address`.
    fn write_primitive<V: CalendarPrimitiveValue>(
        &mut self,
        address: u14,
        value: impl Into<V::Scalar>,
    ) -> Result<(), MachineError>
    where
        Self: Sized,
    {
        <V::Type as CalendarPrimitiveType<V::Scalar>>::write_value(self, address, value.into())
    }

    /// Encode a primitive value at its payload address, writing its type-table
    /// index in the cell immediately before it.
    fn write_primitive_with_type<V: CalendarPrimitiveValue>(
        &mut self,
        address: u14,
        value: impl Into<V::Scalar>,
    ) -> Result<(), MachineError>
    where
        Self: Sized,
    {
        let descriptor = &<V::Type as CalendarPrimitiveType<V::Scalar>>::DESCRIPTOR;
        let type_index = self.get_type_index(descriptor)?;
        let type_address = address.checked_sub(1).ok_or(MachineError::Runtime)?;
        self.write_ram_byte(type_address, type_index)
            .map_err(MachineError::Memory)?;
        <V::Type as CalendarPrimitiveType<V::Scalar>>::write_value(self, address, value.into())
    }

    /// Decode only a value's payload at `address`, without reading a type-index
    /// cell. The decoder supplies the expected type explicitly.
    fn read_value<T: DecodeCalendarValue>(
        &self,
        address: u14,
        decoder: &T,
    ) -> Result<T::Value, MachineError>
    where
        Self: Sized,
    {
        decoder.decode_value_from(self, address)
    }

    /// Decode a value at its payload address, validating the type-table index
    /// in the preceding cell.
    fn read_value_with_type<T: DecodeCalendarValue>(
        &self,
        address: u14,
    ) -> Result<T::Value, MachineError>
    where
        Self: Sized,
    {
        let type_index = self.read_type(address)?;
        let actual_type = self.get_type(type_index).map_err(MachineError::Memory)?;
        let decoder = T::try_from(*actual_type).map_err(|_| MachineError::Runtime)?;
        decoder.decode_value_from(self, address)
    }

    /// Read a built-in numeric value while preserving its type and signedness.
    fn read_numeric_with_type(&self, address: u14) -> Result<Numeric, MachineError>
    where
        Self: Sized,
    {
        Memory::read_value_with_type::<NumericType>(self, address)
    }

    /// Read a built-in numeric value and convert it to the requested type.
    fn read_numeric_with_type_into<T>(&self, address: u14) -> Result<T, MachineError>
    where
        Self: Sized,
        T: From<Numeric>,
    {
        self.read_numeric_with_type(address).map(T::from)
    }

    /// Encode a `CalendarValue` at its payload address, with its type-table
    /// index in the preceding cell.
    fn write_value_with_type<V: crate::CalendarValue>(
        &mut self,
        address: u14,
        value: &V,
    ) -> Result<(), MachineError>
    where
        Self: Sized,
    {
        let type_index = self.get_type_index(value.calendar_type())?;
        let type_address = address.checked_sub(1).ok_or(MachineError::Runtime)?;
        self.write_ram_byte(type_address, type_index)
            .map_err(MachineError::Memory)?;
        self.write_value(address, value)
    }

    /// Encode only a `CalendarValue` payload at `address`, without a type-index cell.
    fn write_value<V: crate::CalendarValue>(
        &mut self,
        address: u14,
        value: &V,
    ) -> Result<(), MachineError>
    where
        Self: Sized,
    {
        value.encode_value_to(self, address)
    }
}
