//! Primitive runtime memory interface used by the bytecode machine.

use crate::calendar::{CalendarValueType, Label};
use crate::std::string::String;
use nineto5_core::{U14, U14_MAX, U7, U7_MAX};

/// A memory access rejected because the address is outside the calendar range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    Unavailable,
    OutOfRange,
}

fn checked_range(
    size: usize,
    start: U14,
    len: usize,
) -> Result<core::ops::Range<usize>, MemoryError> {
    let start = usize::from(start);
    let end = start.checked_add(len).ok_or(MemoryError::OutOfRange)?;
    if end > size || end > usize::from(U14_MAX) + 1 {
        return Err(MemoryError::OutOfRange);
    }
    Ok(start..end)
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
    /// Number of 14-bit calendar words in the address space, including metadata.
    fn size(&self) -> usize;
    /// Exclusive end of the ROM image. Instruction decoding must not continue
    /// into the zero-filled RAM portion when an instruction is malformed or
    /// has a missing terminator.
    fn rom_end(&self) -> usize {
        self.size()
    }
    /// Arena address of the first instruction to execute.
    fn start_address(&self) -> U14;
    /// Empty-stack boundary for the mapped data address space. The stack
    /// grows down from this address, so the returned day itself is not used.
    fn stack_pointer_start(&self) -> U14;

    /// Read one descriptor from the fixed type table.
    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError>;
    /// Read the storage span for a type-table entry.
    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError>;
    /// Decode a label entry by index from the shared arena.
    fn get_label(&self, index: U14) -> Result<Label, MemoryError>;

    /// Read the low seven-bit byte, failing if the address is outside memory.
    fn read_low_byte(&self, index: U14) -> Result<U7, MemoryError>;
    /// Write the low seven-bit byte of a calendar word.
    fn write_low_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError>;
    /// Read the high seven-bit byte, failing if the address is outside memory.
    fn read_high_byte(&self, index: U14) -> Result<U7, MemoryError>;
    /// Write the high seven-bit byte of a calendar word.
    fn write_high_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError>;
    /// Read the complete 14-bit value, failing if the address is outside memory.
    fn read_word(&self, index: U14) -> Result<U14, MemoryError>;
    /// Write the complete 14-bit value stored for a day.
    fn write_word(&mut self, index: U14, value: U14) -> Result<(), MemoryError>;

    /// Read consecutive arena words. Backends can override this to perform a
    /// single bounds check or a burst transfer.
    fn read_words(&self, start: U14, output: &mut [U14]) -> Result<(), MemoryError> {
        let range = checked_range(self.size(), start, output.len())?;
        for (index, value) in range.zip(output) {
            *value = self.read_word(index as U14)?;
        }
        Ok(())
    }

    /// Write consecutive arena words. Values are truncated to 14 bits.
    fn write_words(&mut self, start: U14, values: &[U14]) -> Result<(), MemoryError> {
        let range = checked_range(self.size(), start, values.len())?;
        for (index, &value) in range.zip(values) {
            self.write_word(index as U14, value & U14_MAX)?;
        }
        Ok(())
    }

    /// Read the low seven-bit value from consecutive words.
    fn read_low_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let range = checked_range(self.size(), start, output.len())?;
        for (index, value) in range.zip(output) {
            *value = self.read_low_byte(index as U14)?;
        }
        Ok(())
    }

    /// Write consecutive low seven-bit values, preserving each word's high byte.
    fn write_low_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let range = checked_range(self.size(), start, values.len())?;
        for (index, &value) in range.zip(values) {
            self.write_low_byte(index as U14, value & U7_MAX)?;
        }
        Ok(())
    }
}
