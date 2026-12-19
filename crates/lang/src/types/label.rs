use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;
use nineto5_core::u14;

impl super::calendar_type::CalendarPrimitiveType<u14> for LabelType {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::Label;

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

/// A 14-bit calendar address stored in a value with the built-in `Label` descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct Label {
    pub value: u14,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LabelType;

impl From<LabelType> for CalendarTypeDescriptor {
    fn from(_: LabelType) -> Self {
        CalendarTypeDescriptor::Label
    }
}

impl super::calendar_type::DecodeCalendarValue for LabelType {
    type Value = Label;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::Label
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(Label {
            value:
                <LabelType as super::calendar_type::CalendarPrimitiveType<crate::u14>>::read_value(
                    memory, address,
                )?,
        })
    }
}

impl TryFrom<CalendarTypeDescriptor> for LabelType {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_label() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::Label,
                actual_type: value,
            })
        }
    }
}

impl Label {
    pub const TYPE: LabelType = LabelType;
}

impl From<u14> for Label {
    fn from(value: u14) -> Self {
        Self { value }
    }
}

impl From<Label> for u14 {
    fn from(value: Label) -> Self {
        value.value
    }
}

fn apply_label(left: Label, right: u14, op: super::PrimitiveOp) -> Label {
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
    Label { value }
}

impl_primitive_ops!(Label, u14, apply_label);

impl Not for Label {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value == 0,
        }
    }
}

impl core::ops::Shl<usize> for Label {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        Self {
            value: super::shift_raw(self.value, shift, 14, true),
        }
    }
}

impl core::ops::Shr<usize> for Label {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        Self {
            value: super::shift_raw(self.value, shift, 14, false),
        }
    }
}

impl CalendarValue for Label {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::Label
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
        <LabelType as super::calendar_type::CalendarPrimitiveType<u14>>::write_value(
            memory, address, self.value,
        )
    }
}
