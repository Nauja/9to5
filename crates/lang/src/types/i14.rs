use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;
use nineto5_core::{decode_i14, i14};

impl super::calendar_type::CalendarPrimitiveType<crate::i14> for I14Type {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::I14;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: crate::i14,
    ) -> Result<(), MachineError> {
        if !(-8192..=8191).contains(&value) {
            return Err(MachineError::InvalidPrimitiveValue {
                type_tag: crate::types::CalendarTypeTag::I14,
            });
        }
        let encoded = nineto5_core::encode_i14(value);
        memory
            .write_ram_bytes(
                address,
                &[
                    (encoded & 0x7f) as crate::u7,
                    ((encoded >> 7) & 0x7f) as crate::u7,
                ],
            )
            .map_err(MachineError::Memory)
    }

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<crate::i14, MachineError> {
        memory
            .read_ram_word(address)
            .map(decode_i14)
            .map_err(MachineError::Memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct I14 {
    pub value: i14,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct I14Type;

impl From<I14Type> for CalendarTypeDescriptor {
    fn from(_: I14Type) -> Self {
        CalendarTypeDescriptor::I14
    }
}

impl super::calendar_type::DecodeCalendarValue for I14Type {
    type Value = I14;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        memory
            .read_primitive_with_type::<super::I14>(
                address.checked_add(1).ok_or(MachineError::Runtime)?,
            )
            .map(I14::from)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::I14
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(I14 {
            value:
                <I14Type as super::calendar_type::CalendarPrimitiveType<crate::i14>>::read_value(
                    memory, address,
                )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for I14Type {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_i14() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::I14,
                actual_type: value,
            })
        }
    }
}

impl I14 {
    pub const TYPE: I14Type = I14Type;
}

impl CalendarValue for I14 {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::I14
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
        <I14Type as super::calendar_type::CalendarPrimitiveType<crate::i14>>::write_value(
            memory, address, self.value,
        )
    }
}

impl From<i14> for I14 {
    fn from(value: i14) -> Self {
        Self {
            value: nineto5_core::decode_i14(value as crate::u14 & crate::U14_MAX),
        }
    }
}

impl From<I14> for i14 {
    fn from(value: I14) -> Self {
        value.value
    }
}

fn apply_i14(left: I14, right: crate::i14, op: super::PrimitiveOp) -> I14 {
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
    I14 {
        value: ((value as u16).wrapping_shl(2) as i16) >> 2,
    }
}

impl_primitive_ops!(I14, crate::i14, apply_i14);

impl Not for I14 {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for I14 {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(
            (self.value as u16 & crate::U14_MAX) as crate::u14,
            shift,
            14,
            true,
        );
        Self::from(nineto5_core::decode_i14(bits))
    }
}

impl core::ops::Shr<usize> for I14 {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(
            (self.value as u16 & crate::U14_MAX) as crate::u14,
            shift,
            14,
            false,
        );
        Self::from(nineto5_core::decode_i14(bits))
    }
}
