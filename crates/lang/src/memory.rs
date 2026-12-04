//! Primitive runtime memory interface used by the bytecode machine.

use crate::calendar::{CalendarValueType, Label};
use crate::std::string::String;
use nineto5_core::{U14, U7};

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
}
