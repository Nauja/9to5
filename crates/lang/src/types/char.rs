use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, Memory, TypedMemory};
use core::ops::Not;
use nineto5_core::asciichar;

impl super::calendar_type::CalendarPrimitiveType<crate::u7> for CharType {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::Char;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: crate::u7,
    ) -> Result<(), crate::MemoryError> {
        if value > crate::U7_MAX {
            return Err(crate::MemoryError::Type(
                crate::TypeError::InvalidPrimitiveValue {
                    type_tag: crate::types::CalendarTypeTag::Char,
                },
            ));
        }
        memory.write_ram_byte(address, value)?;
        Ok(())
    }

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<crate::u7, crate::MemoryError> {
        let value = memory.read_ram_byte(address)?;
        if value > crate::U7_MAX {
            return Err(crate::MemoryError::Type(
                crate::TypeError::InvalidPrimitiveValue {
                    type_tag: crate::types::CalendarTypeTag::Char,
                },
            ));
        }
        Ok(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct Char {
    pub value: asciichar,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CharType;

impl From<CharType> for CalendarTypeDescriptor {
    fn from(_: CharType) -> Self {
        CalendarTypeDescriptor::Char
    }
}

impl super::calendar_type::DecodeCalendarValue for CharType {
    type Value = Char;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(memory.read_value_with_type::<CharType>(address)?)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::Char
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(Char {
            value:
                <CharType as super::calendar_type::CalendarPrimitiveType<crate::u7>>::read_value(
                    memory, address,
                )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for CharType {
    type Error = crate::MemoryError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_char() {
            Ok(Self)
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::Mismatch {
                expected_type: CalendarTypeDescriptor::Char,
                actual_type: value,
            }))
        }
    }
}

impl Char {
    pub const TYPE: CharType = CharType;
}

impl CalendarValue for Char {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::Char
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        output.write_char(char::from(self.value))
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), crate::MemoryError> {
        Ok(<CharType as super::calendar_type::CalendarPrimitiveType<
            crate::u7,
        >>::write_value(memory, address, self.value)?)
    }
}

impl From<asciichar> for Char {
    fn from(value: asciichar) -> Self {
        Self {
            value: value & crate::U7_MAX,
        }
    }
}

impl From<Char> for asciichar {
    fn from(value: Char) -> Self {
        value.value
    }
}

fn apply_char(left: Char, right: crate::u7, op: super::PrimitiveOp) -> Char {
    let left = left.value;
    let value = match op {
        super::PrimitiveOp::Add => left.wrapping_add(right),
        super::PrimitiveOp::Sub => left.wrapping_sub(right),
        super::PrimitiveOp::Mul => left.wrapping_mul(right),
        super::PrimitiveOp::Div => left / right,
        super::PrimitiveOp::Rem => left % right,
        super::PrimitiveOp::BitAnd => left & right,
        super::PrimitiveOp::BitOr => left | right,
        super::PrimitiveOp::BitXor => left ^ right,
    } & crate::U7_MAX;
    Char { value }
}

impl_primitive_ops!(Char, nineto5_core::asciichar, apply_char);

impl Not for Char {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for Char {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(crate::u14::from(self.value), shift, 7, true) as crate::u7)
    }
}

impl core::ops::Shr<usize> for Char {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(crate::u14::from(self.value), shift, 7, false) as crate::u7)
    }
}
