//! Native storage type for unsigned fourteen-bit values.

/// Largest value representable in fourteen bits.
pub const U14_MAX: u16 = 0x3fff;

/// A 14-bit value stored in a native 16-bit integer.
#[allow(non_camel_case_types)]
pub type u14 = u16;

/// Calendar day address stored in the 14-bit address space.
pub type CalendarDay = u14;

/// Authored source-calendar day index, which is not limited by calendar RAM.
pub type SourceDay = u32;

/// Day address selected by the machine's data pointer.
pub type DataPointer = u14;
