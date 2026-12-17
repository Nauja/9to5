use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;
use nineto5_core::u14;

impl super::calendar_type::CalendarPrimitiveType<crate::u14> for U14Type {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::U14;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: crate::u14,
    ) -> Result<(), MachineError> {
        if value > nineto5_core::U14_MAX {
            return Err(MachineError::InvalidPrimitiveValue {
                type_tag: crate::types::CalendarTypeTag::U14,
            });
        }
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

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<crate::u14, MachineError> {
        memory.read_ram_word(address).map_err(MachineError::Memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct U14 {
    pub value: u14,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct U14Type;

impl From<U14Type> for CalendarTypeDescriptor {
    fn from(_: U14Type) -> Self {
        CalendarTypeDescriptor::U14
    }
}

impl super::calendar_type::DecodeCalendarValue for U14Type {
    type Value = U14;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        memory
            .read_primitive_with_type::<super::U14>(
                address.checked_add(1).ok_or(MachineError::Runtime)?,
            )
            .map(U14::from)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::U14
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(U14 {
            value:
                <U14Type as super::calendar_type::CalendarPrimitiveType<crate::u14>>::read_value(
                    memory, address,
                )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for U14Type {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_u14() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::U14,
                actual_type: value,
            })
        }
    }
}

impl U14 {
    pub const TYPE: U14Type = U14Type;
}

impl CalendarValue for U14 {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::U14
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
    ) -> Result<(), MachineError> {
        <U14Type as super::calendar_type::CalendarPrimitiveType<crate::u14>>::write_value(
            memory, address, self.value,
        )
    }
}

impl From<u14> for U14 {
    fn from(value: u14) -> Self {
        Self {
            value: value & crate::U14_MAX,
        }
    }
}

impl From<U14> for u14 {
    fn from(value: U14) -> Self {
        value.value
    }
}

fn apply_u14(left: U14, right: crate::u14, op: super::PrimitiveOp) -> U14 {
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
    } & crate::U14_MAX;
    U14 { value }
}

impl_primitive_ops!(U14, crate::u14, apply_u14);

impl Not for U14 {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for U14 {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(self.value, shift, 14, true))
    }
}

impl core::ops::Shr<usize> for U14 {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self::from(super::shift_raw(self.value, shift, 14, false))
    }
}
