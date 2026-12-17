use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;

impl super::calendar_type::CalendarPrimitiveType<bool> for BoolType {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::Bool;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: bool,
    ) -> Result<(), MachineError> {
        memory
            .write_ram_byte(address, crate::u7::from(value))
            .map_err(MachineError::Memory)
    }

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<bool, MachineError> {
        match memory
            .read_ram_byte(address)
            .map_err(MachineError::Memory)?
        {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(MachineError::InvalidPrimitiveValue {
                type_tag: crate::types::CalendarTypeTag::Bool,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct Bool {
    pub value: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BoolType;

impl From<BoolType> for CalendarTypeDescriptor {
    fn from(_: BoolType) -> Self {
        CalendarTypeDescriptor::Bool
    }
}

impl super::calendar_type::DecodeCalendarValue for BoolType {
    type Value = Bool;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        memory
            .read_primitive_with_type::<super::Bool>(
                address.checked_add(1).ok_or(MachineError::Runtime)?,
            )
            .map(Bool::from)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::Bool
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(Bool {
            value: <BoolType as super::calendar_type::CalendarPrimitiveType<bool>>::read_value(
                memory, address,
            )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for BoolType {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_bool() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::Bool,
                actual_type: value,
            })
        }
    }
}

impl Bool {
    pub const TYPE: BoolType = BoolType;
}

impl CalendarValue for Bool {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::Bool
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        output.write_str(if self.value { "True" } else { "False" })
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), MachineError> {
        <BoolType as super::calendar_type::CalendarPrimitiveType<bool>>::write_value(
            memory, address, self.value,
        )
    }
}

impl From<bool> for Bool {
    fn from(value: bool) -> Self {
        Self { value }
    }
}

impl Not for Bool {
    type Output = Bool;

    fn not(self) -> Self::Output {
        Self { value: !self.value }
    }
}

impl core::ops::Shl<usize> for Bool {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self {
            value: self.value && shift == 0,
        }
    }
}

impl core::ops::Shr<usize> for Bool {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self {
            value: self.value && shift == 0,
        }
    }
}

impl From<Bool> for bool {
    fn from(value: Bool) -> Self {
        value.value
    }
}

fn apply_bool(left: Bool, right: bool, op: super::PrimitiveOp) -> Bool {
    let left = u8::from(left.value);
    let right = u8::from(right);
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
    Bool { value: value != 0 }
}

impl_primitive_ops!(Bool, bool, apply_bool);
