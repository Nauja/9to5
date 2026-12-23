use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, Memory, TypedMemory};
use core::ops::Not;

impl super::calendar_type::CalendarPrimitiveType<crate::u7> for U7Type {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::U7;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: crate::u7,
    ) -> Result<(), crate::MemoryError> {
        if value > crate::U7_MAX {
            return Err(crate::MemoryError::Type(
                crate::TypeError::InvalidPrimitiveValue {
                    type_tag: crate::types::CalendarTypeTag::U7,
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
                    type_tag: crate::types::CalendarTypeTag::U7,
                },
            ));
        }
        Ok(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct U7 {
    pub value: u8,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct U7Type;

impl From<U7Type> for CalendarTypeDescriptor {
    fn from(_: U7Type) -> Self {
        CalendarTypeDescriptor::U7
    }
}

impl super::calendar_type::DecodeCalendarValue for U7Type {
    type Value = U7;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(memory
            .read_primitive_with_type::<super::U7>(address)
            .map(U7::from)?)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::U7
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(U7 {
            value: <U7Type as super::calendar_type::CalendarPrimitiveType<crate::u7>>::read_value(
                memory, address,
            )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for U7Type {
    type Error = crate::MemoryError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_u7() {
            Ok(Self)
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::Mismatch {
                expected_type: CalendarTypeDescriptor::U7,
                actual_type: value,
            }))
        }
    }
}

impl U7 {
    pub const TYPE: U7Type = U7Type;
}

impl CalendarValue for U7 {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::U7
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(output, "{}", self.value)
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), crate::MemoryError> {
        Ok(<U7Type as super::calendar_type::CalendarPrimitiveType<
            crate::u7,
        >>::write_value(
            memory, address, self.value as crate::u7
        )?)
    }
}

impl From<crate::u7> for U7 {
    fn from(value: crate::u7) -> Self {
        Self {
            value: value & crate::U7_MAX,
        }
    }
}

impl From<U7> for crate::u7 {
    fn from(value: U7) -> Self {
        value.value as Self
    }
}

fn apply_u7(left: U7, right: crate::u7, op: super::PrimitiveOp) -> U7 {
    let left = left.value as crate::u7;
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
    U7 { value }
}

impl_primitive_ops!(U7, crate::u7, apply_u7);

impl Not for U7 {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for U7 {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(crate::u14::from(self.value), shift, 7, true) as crate::u7)
    }
}

impl core::ops::Shr<usize> for U7 {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(crate::u14::from(self.value), shift, 7, false) as crate::u7)
    }
}
