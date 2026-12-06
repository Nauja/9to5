//! Primitive runtime memory interface used by the bytecode machine.

use crate::calendar::{CalendarValueType, Label};
use crate::std::string::String;
use nineto5_core::{U14, U14_MAX, U7};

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
    fn start_address(&self) -> U14;
    /// Empty-stack boundary in the zero-based RAM address space. The stack
    /// grows down from this exclusive boundary. The 14-bit address type cannot
    /// represent 16,384, so a full 16K-byte RAM reports 16,383.
    fn stack_pointer_start(&self) -> U14;
    /// Read one descriptor from the fixed type table.
    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError>;
    /// Read the storage span for a type-table entry.
    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError>;
    /// Decode a label entry by index from the label tables.
    fn get_label(&self, index: U14) -> Result<Label, MemoryError>;

    /// Read the complete 14-bit value, failing if the address is outside memory.
    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError>;

    /// Read one byte from the dedicated RAM address space.
    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError>;
    /// Write one byte to the dedicated RAM address space.
    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError>;

    /// Read a contiguous range in the dedicated RAM address space.
    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError>;
    /// Write a contiguous range in the dedicated RAM address space.
    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError>;

    /// Clear `count` consecutive bytes in the dedicated RAM address space.
    /// The default writes fixed-size zero chunks; backends with directly
    /// addressable RAM can override this with an in-place fill.
    fn clear_ram_range(&mut self, start: U14, count: usize) -> Result<(), MemoryError> {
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
            let address = U14::try_from(start + offset).map_err(|_| MemoryError::OutOfRange)?;
            self.write_ram_bytes(address, &zeros[..chunk_len])?;
            offset += chunk_len;
        }
        Ok(())
    }

    /// Clear the bits selected by each mask in a contiguous RAM range. A zero
    /// mask leaves its corresponding byte unchanged. Backends may override
    /// this to apply masks more efficiently in their storage.
    fn clear_ram_bits(&mut self, start: U14, masks: &[U7]) -> Result<(), MemoryError> {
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
            let address = U14::try_from(start + offset).map_err(|_| MemoryError::OutOfRange)?;
            let value = self.read_ram_byte(address)? & !mask;
            self.write_ram_byte(address, value)?;
        }
        Ok(())
    }

    /// Copy a range within the dedicated RAM address space. The default uses
    /// a small fixed buffer and preserves `memmove` behavior for overlapping
    /// source and destination ranges. Backends may override this to optimize
    /// copies in their own storage.
    fn copy_ram_range(
        &mut self,
        source: U14,
        destination: U14,
        count: usize,
    ) -> Result<(), MemoryError> {
        let source_start = usize::from(source);
        let destination_start = usize::from(destination);
        let max_end = usize::from(U14_MAX) + 1;
        let source_end = source_start
            .checked_add(count)
            .filter(|&end| end <= max_end)
            .ok_or(MemoryError::OutOfRange)?;
        let _destination_end = destination_start
            .checked_add(count)
            .filter(|&end| end <= max_end)
            .ok_or(MemoryError::OutOfRange)?;
        if count == 0 {
            return Ok(());
        }

        const CHUNK_SIZE: usize = 32;
        let mut buffer = [0; CHUNK_SIZE];
        let copy_backwards = destination_start > source_start && destination_start < source_end;
        if copy_backwards {
            let mut remaining = count;
            while remaining > 0 {
                let chunk_len = remaining.min(CHUNK_SIZE);
                let offset = remaining - chunk_len;
                let source_chunk =
                    U14::try_from(source_start + offset).map_err(|_| MemoryError::OutOfRange)?;
                let destination_chunk = U14::try_from(destination_start + offset)
                    .map_err(|_| MemoryError::OutOfRange)?;
                self.read_ram_bytes(source_chunk, &mut buffer[..chunk_len])?;
                self.write_ram_bytes(destination_chunk, &buffer[..chunk_len])?;
                remaining = offset;
            }
        } else {
            let mut offset = 0;
            while offset < count {
                let chunk_len = (count - offset).min(CHUNK_SIZE);
                let source_chunk =
                    U14::try_from(source_start + offset).map_err(|_| MemoryError::OutOfRange)?;
                let destination_chunk = U14::try_from(destination_start + offset)
                    .map_err(|_| MemoryError::OutOfRange)?;
                self.read_ram_bytes(source_chunk, &mut buffer[..chunk_len])?;
                self.write_ram_bytes(destination_chunk, &buffer[..chunk_len])?;
                offset += chunk_len;
            }
        }
        Ok(())
    }
}
