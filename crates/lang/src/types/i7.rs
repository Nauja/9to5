use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;
use nineto5_core::{decode_i7, i7};

impl super::calendar_type::CalendarPrimitiveType<crate::i7> for I7Type {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::I7;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: crate::i7,
    ) -> Result<(), MachineError> {
        if !(-64..=63).contains(&value) {
            return Err(MachineError::InvalidPrimitiveValue {
                type_tag: crate::types::CalendarTypeTag::I7,
            });
        }
        memory
            .write_ram_byte(address, nineto5_core::encode_i7(value))
            .map_err(MachineError::Memory)
    }

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<crate::i7, MachineError> {
        memory
            .read_ram_byte(address)
            .map(decode_i7)
            .map_err(MachineError::Memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct I7 {
    pub value: i7,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct I7Type;

impl From<I7Type> for CalendarTypeDescriptor {
    fn from(_: I7Type) -> Self {
        CalendarTypeDescriptor::I7
    }
}

impl super::calendar_type::DecodeCalendarValue for I7Type {
    type Value = I7;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        memory
            .read_primitive_with_type::<super::I7>(
                address.checked_add(1).ok_or(MachineError::Runtime)?,
            )
            .map(I7::from)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::I7
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(I7 {
            value: <I7Type as super::calendar_type::CalendarPrimitiveType<crate::i7>>::read_value(
                memory, address,
            )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for I7Type {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_i7() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::I7,
                actual_type: value,
            })
        }
    }
}

impl I7 {
    pub const TYPE: I7Type = I7Type;
}

impl CalendarValue for I7 {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::I7
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(output, "{:+}", self.value)
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), MachineError> {
        <I7Type as super::calendar_type::CalendarPrimitiveType<crate::i7>>::write_value(
            memory, address, self.value,
        )
    }
}

impl From<i7> for I7 {
    fn from(value: i7) -> Self {
        Self {
            value: nineto5_core::decode_i7(value as crate::u7 & crate::U7_MAX),
        }
    }
}

impl From<I7> for i7 {
    fn from(value: I7) -> Self {
        value.value
    }
}

fn apply_i7(left: I7, right: crate::i7, op: super::PrimitiveOp) -> I7 {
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
    };
    I7 {
        value: ((value as u8).wrapping_shl(1) as i8) >> 1,
    }
}

impl_primitive_ops!(I7, crate::i7, apply_i7);

impl Not for I7 {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for I7 {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(
            (self.value as u8 & crate::U7_MAX) as crate::u14,
            shift,
            7,
            true,
        );
        Self::from(nineto5_core::decode_i7(bits as u8))
    }
}

impl core::ops::Shr<usize> for I7 {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(
            (self.value as u8 & crate::U7_MAX) as crate::u14,
            shift,
            7,
            false,
        );
        Self::from(nineto5_core::decode_i7(bits as u8))
    }
}
