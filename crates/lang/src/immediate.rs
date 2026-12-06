//! Typed values carried by immediate bytecode operands.

use nineto5_core::{Char, F14, I14, I7, U14, U7};
use serde::{Deserialize, Serialize};

/// A typed numeric value encoded in the bytecode operand payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ImmediateValue {
    U7(U7),
    I7(I7),
    U14(U14),
    /// Calendar type-table index.
    Type(U14),
    I14(I14),
    F14(F14),
    Char(Char),
}

// ImmediateValue is used while lowering and executing typed operands. Compact
// program instructions store its type in the opcode and the value in U14 words.

impl ImmediateValue {
    /// Numeric value bits, sign-extended where the source type is signed.
    pub const fn as_u32(self) -> u32 {
        match self {
            Self::U7(value) => value as u32,
            Self::I7(value) => value.get() as i32 as u32,
            Self::U14(value) => value as u32,
            Self::Type(value) => value as u32,
            Self::I14(value) => value.get() as i32 as u32,
            Self::F14(value) => value.bits() as u32,
            Self::Char(value) => value as u32,
        }
    }

    pub const fn bits(self) -> U14 {
        match self {
            Self::U7(value) => value as U14,
            Self::I7(value) => value.bits() as U14,
            Self::U14(value) => value,
            Self::Type(value) => value,
            Self::I14(value) => value.bits(),
            Self::F14(value) => value.bits(),
            Self::Char(value) => value as u16,
        }
    }
}
