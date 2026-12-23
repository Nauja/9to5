use super::CalendarTypeTag;
use super::{
    Bool, BoolType, CalendarType, CalendarTypeDescriptor, CalendarValue, Char, CharType,
    DecodeCalendarValue, F14Type, I14Type, I7Type, Label, LabelType, Numeric, Ptr, PtrType, Type,
    TypeType, U14Type, U7Type, F14, I14, I7, U14, U7,
};
use crate::{u14, Memory};
use core::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div, DivAssign,
    Mul, MulAssign, Not, Rem, RemAssign, Shl, Shr, Sub, SubAssign,
};

/// Decoder marker for any built-in primitive calendar type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimitiveType {
    descriptor: CalendarTypeDescriptor,
}

impl Default for PrimitiveType {
    fn default() -> Self {
        Self {
            descriptor: CalendarTypeDescriptor::U14,
        }
    }
}

impl From<PrimitiveType> for CalendarTypeDescriptor {
    fn from(value: PrimitiveType) -> Self {
        value.descriptor
    }
}

impl TryFrom<CalendarTypeDescriptor> for PrimitiveType {
    type Error = crate::MemoryError;

    fn try_from(descriptor: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if matches!(
            descriptor.tag(),
            CalendarTypeTag::Bool
                | CalendarTypeTag::Char
                | CalendarTypeTag::Label
                | CalendarTypeTag::Type
                | CalendarTypeTag::U7
                | CalendarTypeTag::I7
                | CalendarTypeTag::U14
                | CalendarTypeTag::I14
                | CalendarTypeTag::F14
        ) || descriptor.is_pointer()
        {
            Ok(Self { descriptor })
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::Bool,
                actual_type: descriptor,
            }))
        }
    }
}

impl PrimitiveType {
    /// Build a host value from raw bits interpreted using this primitive's
    /// descriptor.
    pub fn from_raw(self, value: u14) -> Result<Primitive, crate::TypeError> {
        Ok(match self.descriptor.tag() {
            CalendarTypeTag::Bool => Primitive::Numeric(Numeric::Bool(Bool { value: value != 0 })),
            CalendarTypeTag::Char => Primitive::Numeric(Numeric::Char(Char::from(
                (value & crate::U7_MAX as u14) as crate::u7,
            ))),
            CalendarTypeTag::Label => Primitive::Numeric(Numeric::Label(Label {
                value: value & crate::U14_MAX,
            })),
            CalendarTypeTag::Type => Primitive::Type(Type {
                value: value & crate::U14_MAX,
            }),
            CalendarTypeTag::U7 => Primitive::Numeric(Numeric::U7(U7::from(
                (value & crate::U7_MAX as u14) as crate::u7,
            ))),
            CalendarTypeTag::I7 => Primitive::Numeric(Numeric::I7(I7::from(
                nineto5_core::decode_i7((value & crate::U7_MAX as u14) as u8),
            ))),
            CalendarTypeTag::U14 => Primitive::Numeric(Numeric::U14(U14::from(value))),
            CalendarTypeTag::I14 => {
                Primitive::Numeric(Numeric::I14(I14::from(nineto5_core::decode_i14(value))))
            }
            CalendarTypeTag::F14 => Primitive::Numeric(Numeric::F14(
                nineto5_core::f14::from_bits(value as crate::u14).into(),
            )),
            tag if tag == CalendarTypeTag::Pointer => Primitive::Ptr(Ptr::new(
                PtrType {
                    descriptor: self.descriptor,
                },
                value & crate::U14_MAX,
            )),
            _ => {
                return Err(crate::TypeError::ExpectedTag {
                    expected: crate::CalendarTypeTag::Bool,
                    actual_type: self.descriptor,
                })
            }
        })
    }
}

impl DecodeCalendarValue for PrimitiveType {
    type Value = Primitive;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &self.descriptor
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        Ok(match self.descriptor.tag() {
            CalendarTypeTag::Bool => {
                Primitive::Numeric(Numeric::Bool(BoolType.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::Char => {
                Primitive::Numeric(Numeric::Char(CharType.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::Label => Primitive::Numeric(Numeric::Label(
                LabelType.decode_value_from(memory, address)?,
            )),
            CalendarTypeTag::Type => Primitive::Type(TypeType.decode_value_from(memory, address)?),
            CalendarTypeTag::U7 => {
                Primitive::Numeric(Numeric::U7(U7Type.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::I7 => {
                Primitive::Numeric(Numeric::I7(I7Type.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::U14 => {
                Primitive::Numeric(Numeric::U14(U14Type.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::I14 => {
                Primitive::Numeric(Numeric::I14(I14Type.decode_value_from(memory, address)?))
            }
            CalendarTypeTag::F14 => {
                Primitive::Numeric(Numeric::F14(F14Type.decode_value_from(memory, address)?))
            }
            tag if tag == CalendarTypeTag::Pointer => Primitive::Ptr(
                <PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(self.descriptor)?
                    .decode_value_from(memory, address)?,
            ),
            _ => {
                return Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                    expected: crate::CalendarTypeTag::Bool,
                    actual_type: self.descriptor,
                }))
            }
        })
    }
}

impl super::calendar_type::CalendarPrimitiveType<u14> for PrimitiveType {
    const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::U14;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: crate::u14,
        value: u14,
    ) -> Result<(), crate::MemoryError> {
        U14Type::write_value(memory, address, value)
    }

    fn read_value<M: Memory + ?Sized>(
        memory: &M,
        address: crate::u14,
    ) -> Result<u14, crate::MemoryError> {
        U14Type::read_value(memory, address)
    }
}

/// A decoded value of any built-in primitive calendar type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Numeric(Numeric),
    Type(Type),
    Ptr(Ptr),
}

impl Not for Primitive {
    type Output = Bool;

    fn not(self) -> Self::Output {
        match self {
            Self::Numeric(value) => !value,
            Self::Type(value) => !value,
            Self::Ptr(value) => !value,
        }
    }
}

impl Shl<usize> for Primitive {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        match self {
            Self::Numeric(value) => Self::Numeric(value << shift),
            Self::Type(value) => Self::Type(value << shift),
            Self::Ptr(value) => Self::Ptr(value << shift),
        }
    }
}

impl Shr<usize> for Primitive {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        match self {
            Self::Numeric(value) => Self::Numeric(value >> shift),
            Self::Type(value) => Self::Type(value >> shift),
            Self::Ptr(value) => Self::Ptr(value >> shift),
        }
    }
}

impl PartialOrd for Primitive {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Primitive {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        use core::cmp::Ordering;

        let tag = |value: &Self| match value {
            Self::Numeric(Numeric::Bool(_)) => 0,
            Self::Numeric(Numeric::Char(_)) => 1,
            Self::Numeric(Numeric::Label(_)) => 2,
            Self::Type(_) => 3,
            Self::Numeric(Numeric::U7(_)) => 4,
            Self::Numeric(Numeric::I7(_)) => 5,
            Self::Numeric(Numeric::U14(_)) => 6,
            Self::Numeric(Numeric::I14(_)) => 7,
            Self::Numeric(Numeric::F14(_)) => 8,
            Self::Ptr(_) => 9,
        };

        match tag(self).cmp(&tag(other)) {
            Ordering::Equal => match (self, other) {
                (Self::Type(a), Self::Type(b)) => a.cmp(b),
                (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
                (Self::Ptr(a), Self::Ptr(b)) => a.address.cmp(&b.address),
                _ => Ordering::Equal,
            },
            ordering => ordering,
        }
    }
}

impl super::calendar_value::CalendarPrimitiveValue for Primitive {
    type Scalar = u14;
    type Type = PrimitiveType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<Numeric, crate::TypeError> {
        Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(self, target: &C) -> Result<Primitive, crate::TypeError> {
        Numeric::from(self)
            .cast_to_numeric(target)
            .map(Primitive::from)
    }
}

impl From<Numeric> for Primitive {
    fn from(value: super::Numeric) -> Self {
        Self::Numeric(value)
    }
}

macro_rules! impl_from_value_for_primitive {
    ($($value:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<$value> for Primitive {
                fn from(value: $value) -> Self {
                    Self::$variant(value)
                }
            }
        )+
    };
}

impl From<Bool> for Primitive {
    fn from(value: Bool) -> Self {
        Self::Numeric(Numeric::Bool(value))
    }
}
impl From<Char> for Primitive {
    fn from(value: Char) -> Self {
        Self::Numeric(Numeric::Char(value))
    }
}
impl From<U7> for Primitive {
    fn from(value: U7) -> Self {
        Self::Numeric(Numeric::U7(value))
    }
}
impl From<I7> for Primitive {
    fn from(value: I7) -> Self {
        Self::Numeric(Numeric::I7(value))
    }
}
impl From<U14> for Primitive {
    fn from(value: U14) -> Self {
        Self::Numeric(Numeric::U14(value))
    }
}
impl From<I14> for Primitive {
    fn from(value: I14) -> Self {
        Self::Numeric(Numeric::I14(value))
    }
}
impl From<F14> for Primitive {
    fn from(value: F14) -> Self {
        Self::Numeric(Numeric::F14(value))
    }
}

impl From<Label> for Primitive {
    fn from(value: Label) -> Self {
        Self::Numeric(Numeric::Label(value))
    }
}

impl_from_value_for_primitive!(Type => Type, Ptr => Ptr,);

fn apply_primitive<Rhs: super::CalendarPrimitiveValue>(
    left: Primitive,
    right: Rhs,
    op: super::PrimitiveOp,
) -> Primitive {
    match left {
        Primitive::Numeric(left) => Primitive::Numeric(match op {
            super::PrimitiveOp::Add => left + right,
            super::PrimitiveOp::Sub => left - right,
            super::PrimitiveOp::Mul => left * right,
            super::PrimitiveOp::Div => left / right,
            super::PrimitiveOp::Rem => left % right,
            super::PrimitiveOp::BitAnd => left & right,
            super::PrimitiveOp::BitOr => left | right,
            super::PrimitiveOp::BitXor => left ^ right,
        }),
        Primitive::Type(left) => Primitive::Type(match op {
            super::PrimitiveOp::Add => left + right,
            super::PrimitiveOp::Sub => left - right,
            super::PrimitiveOp::Mul => left * right,
            super::PrimitiveOp::Div => left / right,
            super::PrimitiveOp::Rem => left % right,
            super::PrimitiveOp::BitAnd => left & right,
            super::PrimitiveOp::BitOr => left | right,
            super::PrimitiveOp::BitXor => left ^ right,
        }),
        Primitive::Ptr(left) => {
            let right: u14 = right.into();
            let address = match op {
                super::PrimitiveOp::Add => left.address.wrapping_add(right),
                super::PrimitiveOp::Sub => left.address.wrapping_sub(right),
                super::PrimitiveOp::Mul => left.address.wrapping_mul(right),
                super::PrimitiveOp::Div => left.address / right,
                super::PrimitiveOp::Rem => left.address % right,
                super::PrimitiveOp::BitAnd => left.address & right,
                super::PrimitiveOp::BitOr => left.address | right,
                super::PrimitiveOp::BitXor => left.address ^ right,
            } & crate::U14_MAX;
            Primitive::Ptr(Ptr::new(left.ptr_type, address))
        }
    }
}

macro_rules! impl_primitive_enum_ops {
    ($trait:ident, $assign_trait:ident, $method:ident, $assign_method:ident, $op:ident) => {
        impl<Rhs: super::CalendarPrimitiveValue> $trait<Rhs> for Primitive {
            type Output = Self;

            fn $method(self, right: Rhs) -> Self::Output {
                apply_primitive(self, right, super::PrimitiveOp::$op)
            }
        }

        impl<Rhs: super::CalendarPrimitiveValue> $assign_trait<Rhs> for Primitive {
            fn $assign_method(&mut self, right: Rhs) {
                *self = apply_primitive(*self, right, super::PrimitiveOp::$op);
            }
        }
    };
}

impl_primitive_enum_ops!(Add, AddAssign, add, add_assign, Add);
impl_primitive_enum_ops!(Sub, SubAssign, sub, sub_assign, Sub);
impl_primitive_enum_ops!(Mul, MulAssign, mul, mul_assign, Mul);
impl_primitive_enum_ops!(Div, DivAssign, div, div_assign, Div);
impl_primitive_enum_ops!(Rem, RemAssign, rem, rem_assign, Rem);
impl_primitive_enum_ops!(BitAnd, BitAndAssign, bitand, bitand_assign, BitAnd);
impl_primitive_enum_ops!(BitOr, BitOrAssign, bitor, bitor_assign, BitOr);
impl_primitive_enum_ops!(BitXor, BitXorAssign, bitxor, bitxor_assign, BitXor);

impl Default for Primitive {
    fn default() -> Self {
        Self::Numeric(Numeric::U14(U14::default()))
    }
}

impl From<Primitive> for u14 {
    fn from(value: Primitive) -> Self {
        match value {
            Primitive::Numeric(value) => match value {
                Numeric::Bool(value) => u14::from(bool::from(value)),
                Numeric::Char(value) => u14::from(crate::u7::from(value)),
                Numeric::Label(value) => value.value,
                Numeric::U7(value) => u14::from(crate::u7::from(value)),
                Numeric::I7(value) => (crate::i7::from(value) as u14) & crate::U14_MAX,
                Numeric::U14(value) => crate::u14::from(value),
                Numeric::I14(value) => (crate::i14::from(value) as u14) & crate::U14_MAX,
                Numeric::F14(value) => value.value.bits(),
            },
            Primitive::Type(value) => value.value,
            Primitive::Ptr(value) => value.address,
        }
    }
}

impl CalendarValue for Primitive {
    fn calendar_type(&self) -> &dyn CalendarType {
        match self {
            Self::Numeric(value) => value.calendar_type(),
            Self::Type(value) => value.calendar_type(),
            Self::Ptr(value) => value.calendar_type(),
        }
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn super::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        match self {
            Self::Numeric(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::Type(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::Ptr(value) => value.write_value_to(output, memory, source_map, custom_types),
        }
    }

    fn print_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn super::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        match self {
            Self::Numeric(value) => value.print_value_to(output, memory, source_map, custom_types),
            Self::Type(value) => value.print_value_to(output, memory, source_map, custom_types),
            Self::Ptr(value) => value.print_value_to(output, memory, source_map, custom_types),
        }
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), crate::MemoryError> {
        match self {
            Self::Numeric(value) => value.encode_value_to(memory, address),
            Self::Type(value) => value.encode_value_to(memory, address),
            Self::Ptr(value) => value.encode_value_to(memory, address),
        }
    }
}
