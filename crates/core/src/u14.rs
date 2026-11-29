//! Native storage type for unsigned fourteen-bit values.

/// Largest value representable in fourteen bits.
pub const U14_MAX: u16 = 0x3fff;

/// A 14-bit value stored in a native 16-bit integer.
pub type U14 = u16;

/// Calendar day address stored in the 14-bit address space.
pub type CalendarDay = U14;

/// Day address selected by the machine's data pointer.
pub type DataPointer = U14;

/// Index of a word in a compiled instruction arena.
pub type ArenaIndex = U14;

/// One 14-bit word in a compiled instruction arena.
pub type ArenaWord = U14;
