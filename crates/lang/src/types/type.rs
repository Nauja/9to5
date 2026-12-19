use super::calendar_type::CalendarType;
use crate::{u14, CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;

impl super::calendar_type::CalendarPrimitiveType<u14> for TypeType {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::Type;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: u14,
        value: u14,
    ) -> Result<(), MachineError> {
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

    fn read_value<M: Memory + ?Sized>(memory: &M, address: u14) -> Result<u14, MachineError> {
        memory.read_ram_word(address).map_err(MachineError::Memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct Type {
    pub value: u14,
}

impl From<u14> for Type {
    fn from(value: u14) -> Self {
        Self { value }
    }
}

impl From<Type> for u14 {
    fn from(value: Type) -> Self {
        value.value
    }
}

fn apply_type(left: Type, right: u14, op: super::PrimitiveOp) -> Type {
    let value = match op {
        super::PrimitiveOp::Add => left.value.wrapping_add(right),
        super::PrimitiveOp::Sub => left.value.wrapping_sub(right),
        super::PrimitiveOp::Mul => left.value.wrapping_mul(right),
        super::PrimitiveOp::Div => left.value / right,
        super::PrimitiveOp::Rem => left.value % right,
        super::PrimitiveOp::BitAnd => left.value & right,
        super::PrimitiveOp::BitOr => left.value | right,
        super::PrimitiveOp::BitXor => left.value ^ right,
    } & crate::U14_MAX;
    Type { value }
}

impl_primitive_ops!(Type, u14, apply_type);

impl Not for Type {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for Type {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self {
            value: super::shift_raw(self.value, shift, 14, true),
        }
    }
}

impl core::ops::Shr<usize> for Type {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self {
            value: super::shift_raw(self.value, shift, 14, false),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TypeType;

impl From<TypeType> for CalendarTypeDescriptor {
    fn from(_: TypeType) -> Self {
        CalendarTypeDescriptor::Type
    }
}

impl super::calendar_type::DecodeCalendarValue for TypeType {
    type Value = Type;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::Type
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(Type {
            value: <TypeType as super::calendar_type::CalendarPrimitiveType<u14>>::read_value(
                memory, address,
            )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for TypeType {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_type() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::Type,
                actual_type: value,
            })
        }
    }
}

impl Type {
    pub const TYPE: TypeType = TypeType;
}

impl CalendarValue for Type {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::Type
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(output, "type#{}", self.value)
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), MachineError> {
        <TypeType as super::calendar_type::CalendarPrimitiveType<u14>>::write_value(
            memory, address, self.value,
        )
    }
}
