use super::calendar_type::CalendarType;
use crate::{CalendarTypeDescriptor, CalendarValue, MachineError, Memory};
use core::ops::Not;

impl super::calendar_type::CalendarPrimitiveType<nineto5_core::f14> for F14Type {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::F14;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: nineto5_core::f14,
    ) -> Result<(), MachineError> {
        let encoded = value.bits();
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
    ) -> Result<nineto5_core::f14, MachineError> {
        let bits = memory
            .read_ram_word(address)
            .map_err(MachineError::Memory)?;
        Ok(nineto5_core::f14::from_bits(bits))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub struct F14 {
    pub value: nineto5_core::f14,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct F14Type;

impl From<F14Type> for CalendarTypeDescriptor {
    fn from(_: F14Type) -> Self {
        CalendarTypeDescriptor::F14
    }
}

impl super::calendar_type::DecodeCalendarValue for F14Type {
    type Value = F14;
    fn decode_type_from<M: Memory>(
        memory: &M,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        memory
            .read_primitive_with_type::<super::F14>(
                address.checked_add(1).ok_or(MachineError::Runtime)?,
            )
            .map(F14::from)
    }

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &CalendarTypeDescriptor::F14
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        Ok(
            F14::from(<F14Type as super::calendar_type::CalendarPrimitiveType<
                nineto5_core::f14,
            >>::read_value(memory, address)?),
        )
    }
}

impl TryFrom<CalendarTypeDescriptor> for F14Type {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value.is_float() {
            Ok(Self)
        } else {
            Err(MachineError::TypeMismatch {
                expected_type: CalendarTypeDescriptor::F14,
                actual_type: value,
            })
        }
    }
}

impl F14 {
    pub const TYPE: F14Type = F14Type;
}

impl CalendarValue for F14 {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &CalendarTypeDescriptor::F14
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
        <F14Type as super::calendar_type::CalendarPrimitiveType<nineto5_core::f14>>::write_value(
            memory, address, self.value,
        )
    }
}

impl From<nineto5_core::f14> for F14 {
    fn from(value: nineto5_core::f14) -> Self {
        Self { value }
    }
}

impl From<F14> for nineto5_core::f14 {
    fn from(value: F14) -> Self {
        value.value
    }
}

fn apply_f14(left: F14, right: nineto5_core::f14, op: super::PrimitiveOp) -> F14 {
    let result = match op {
        super::PrimitiveOp::Add => left.value + right,
        super::PrimitiveOp::Sub => left.value - right,
        super::PrimitiveOp::Mul => left.value * right,
        super::PrimitiveOp::Div => left.value / right,
        super::PrimitiveOp::Rem => left.value % right,
        super::PrimitiveOp::BitAnd => {
            nineto5_core::f14::from_bits(left.value.bits() & right.bits())
        }
        super::PrimitiveOp::BitOr => nineto5_core::f14::from_bits(left.value.bits() | right.bits()),
        super::PrimitiveOp::BitXor => {
            nineto5_core::f14::from_bits(left.value.bits() ^ right.bits())
        }
    };
    F14::from(result)
}

impl_primitive_ops!(F14, nineto5_core::f14, apply_f14);

impl F14 {
    pub fn sqrt(self) -> Self {
        Self::from(self.value.sqrt())
    }

    pub fn floor(self) -> Self {
        Self::from(self.value.floor())
    }

    pub fn ceil(self) -> Self {
        Self::from(self.value.ceil())
    }
}

impl PartialOrd for F14 {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for F14 {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.value.bits().cmp(&other.value.bits())
    }
}

impl Not for F14 {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        super::Bool {
            value: self.value.is_zero(),
        }
    }
}

impl core::ops::Shl<usize> for F14 {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(self.value.bits(), shift, 14, true);
        Self::from(nineto5_core::f14::from_bits(bits))
    }
}

impl core::ops::Shr<usize> for F14 {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        let bits = super::shift_raw(self.value.bits(), shift, 14, false);
        Self::from(nineto5_core::f14::from_bits(bits))
    }
}
