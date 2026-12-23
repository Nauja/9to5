use super::CalendarTypeTag;
use super::{
    BoolType, CalendarPrimitiveValue, CharType, F14Type, I14Type, I7Type, Label, Primitive, Type,
    U14Type, U7Type,
};
use crate::{CalendarType, CalendarTypeDescriptor, CalendarValue, Memory};
use core::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div, DivAssign,
    Mul, MulAssign, Not, Rem, RemAssign, Shl, Shr, Sub, SubAssign,
};
use nineto5_core::{i14, i7, u14, u7};

/// Decoder marker for built-in numeric calendar types.
#[derive(Debug, Clone, Copy)]
pub struct NumericType {
    descriptor: CalendarTypeDescriptor,
}

impl Default for NumericType {
    fn default() -> Self {
        Self {
            descriptor: Self::DESCRIPTOR,
        }
    }
}

impl NumericType {
    pub const DESCRIPTOR: CalendarTypeDescriptor = CalendarTypeDescriptor::U14;
}

impl From<NumericType> for CalendarTypeDescriptor {
    fn from(value: NumericType) -> Self {
        value.descriptor
    }
}

impl TryFrom<CalendarTypeDescriptor> for NumericType {
    type Error = crate::MemoryError;

    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if matches!(
            value.tag(),
            CalendarTypeTag::Bool
                | CalendarTypeTag::Char
                | CalendarTypeTag::Label
                | CalendarTypeTag::U7
                | CalendarTypeTag::I7
                | CalendarTypeTag::U14
                | CalendarTypeTag::I14
                | CalendarTypeTag::F14
        ) {
            Ok(Self { descriptor: value })
        } else {
            Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::U14,
                actual_type: value,
            }))
        }
    }
}

impl super::calendar_type::DecodeCalendarValue for NumericType {
    type Value = Numeric;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &self.descriptor
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, crate::MemoryError> {
        let value = match self.descriptor.tag() {
            CalendarTypeTag::Bool => Numeric::Bool(BoolType.decode_value_from(memory, address)?),
            CalendarTypeTag::Char => Numeric::Char(CharType.decode_value_from(memory, address)?),
            CalendarTypeTag::Label => {
                Numeric::Label(super::LabelType.decode_value_from(memory, address)?)
            }
            CalendarTypeTag::U7 => Numeric::U7(U7Type.decode_value_from(memory, address)?),
            CalendarTypeTag::I7 => Numeric::I7(I7Type.decode_value_from(memory, address)?),
            CalendarTypeTag::U14 => Numeric::U14(U14Type.decode_value_from(memory, address)?),
            CalendarTypeTag::I14 => Numeric::I14(I14Type.decode_value_from(memory, address)?),
            CalendarTypeTag::F14 => Numeric::F14(F14Type.decode_value_from(memory, address)?),
            _ => {
                return Err(crate::MemoryError::Type(crate::TypeError::ExpectedTag {
                    expected: crate::CalendarTypeTag::U14,
                    actual_type: self.descriptor,
                }))
            }
        };
        Ok(value)
    }
}

impl super::calendar_type::CalendarPrimitiveType<u14> for NumericType {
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

/// A numeric value that retains the built-in type and its signedness.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "alloc", derive(serde::Serialize, serde::Deserialize))]
pub enum Numeric {
    Bool(super::Bool),
    Char(super::Char),
    Label(Label),
    U7(super::U7),
    I7(super::I7),
    U14(super::U14),
    I14(super::I14),
    F14(super::F14),
}

impl PartialEq for Numeric {
    fn eq(&self, other: &Self) -> bool {
        u14::from(*self) == u14::from(*other)
    }
}

impl Eq for Numeric {}

impl PartialOrd for Numeric {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Numeric {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        u14::from(*self).cmp(&u14::from(*other))
    }
}

impl Shl<usize> for Numeric {
    type Output = Self;

    fn shl(self, shift: usize) -> Self::Output {
        match self {
            Self::Bool(value) => Self::Bool(value << shift),
            Self::Char(value) => Self::Char(value << shift),
            Self::Label(value) => Self::Label(value << shift),
            Self::U7(value) => Self::U7(value << shift),
            Self::I7(value) => Self::I7(value << shift),
            Self::U14(value) => Self::U14(value << shift),
            Self::I14(value) => Self::I14(value << shift),
            Self::F14(value) => Self::F14(value << shift),
        }
    }
}

impl Shr<usize> for Numeric {
    type Output = Self;

    fn shr(self, shift: usize) -> Self::Output {
        match self {
            Self::Bool(value) => Self::Bool(value >> shift),
            Self::Char(value) => Self::Char(value >> shift),
            Self::Label(value) => Self::Label(value >> shift),
            Self::U7(value) => Self::U7(value >> shift),
            Self::I7(value) => Self::I7(value >> shift),
            Self::U14(value) => Self::U14(value >> shift),
            Self::I14(value) => Self::I14(value >> shift),
            Self::F14(value) => Self::F14(value >> shift),
        }
    }
}

impl Not for Numeric {
    type Output = super::Bool;

    fn not(self) -> Self::Output {
        match self {
            Self::Bool(value) => !value,
            Self::Char(value) => !value,
            Self::Label(value) => !value,
            Self::U7(value) => !value,
            Self::I7(value) => !value,
            Self::U14(value) => !value,
            Self::I14(value) => !value,
            Self::F14(value) => !value,
        }
    }
}

impl From<Primitive> for Numeric {
    fn from(value: Primitive) -> Self {
        match value {
            Primitive::Numeric(value) => value,
            Primitive::Type(value) => Self::U14(value.value.into()),
            Primitive::Ptr(value) => Self::U14(value.address.into()),
        }
    }
}

impl super::calendar_value::CalendarPrimitiveValue for Numeric {
    type Scalar = u14;
    type Type = NumericType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<Numeric, crate::TypeError> {
        let source_type = *self.calendar_type().descriptor();
        let destination_type = *target.descriptor();
        if source_type.tag() == destination_type.tag() {
            return Ok(self);
        }
        match target.tag() {
            CalendarTypeTag::Bool => Ok(Self::from(super::Bool::from(self))),
            CalendarTypeTag::Char => Ok(Self::from(super::Char::from(self))),
            CalendarTypeTag::Label => Ok(Self::from(Label::from(self))),
            CalendarTypeTag::U7 => Ok(Self::from(super::U7::from(self))),
            CalendarTypeTag::I7 => Ok(Self::from(super::I7::from(self))),
            CalendarTypeTag::U14 => match self {
                Self::F14(value) => Ok(Self::U14(super::U14::from(
                    u14::from(value.value) & crate::U14_MAX,
                ))),
                value => Ok(Self::from(super::U14::from(value))),
            },
            CalendarTypeTag::I14 => Ok(Self::from(super::I14::from(self))),
            CalendarTypeTag::F14 => Ok(Self::from(super::F14::from(self))),
            CalendarTypeTag::Type | CalendarTypeTag::Pointer => {
                Ok(Self::from(super::U14::from(self)))
            }
            _ => Err(crate::TypeError::InvalidCast {
                source_type,
                destination_type,
            }),
        }
    }

    fn cast_to_primitive<C: CalendarType>(self, target: &C) -> Result<Primitive, crate::TypeError> {
        self.cast_to_numeric(target).map(Primitive::from)
    }
}

impl Default for Numeric {
    fn default() -> Self {
        Self::U14(super::U14::default())
    }
}

impl Numeric {
    pub const TYPE: NumericType = NumericType {
        descriptor: NumericType::DESCRIPTOR,
    };
}

macro_rules! impl_numeric_ops {
    ($trait:ident, $assign_trait:ident, $method:ident, $assign_method:ident, $operator:tt) => {
        impl<Rhs: super::CalendarPrimitiveValue> $trait<Rhs> for Numeric {
            type Output = Self;

            fn $method(mut self, right: Rhs) -> Self::Output {
                let right_type = *right.calendar_type().descriptor();
                if self.calendar_type().value_span() < right_type.value_span() {
                    self = self
                        .cast_to_numeric(&right_type)
                        .expect("primitive right operand has a supported numeric cast target");
                }

                match self {
                    Numeric::Bool(left) => Numeric::Bool(left $operator right),
                    Numeric::Char(left) => Numeric::Char(left $operator right),
                    Numeric::Label(left) => Numeric::Label(left $operator right),
                    Numeric::U7(left) => Numeric::U7(left $operator right),
                    Numeric::I7(left) => Numeric::I7(left $operator right),
                    Numeric::U14(left) => Numeric::U14(left $operator right),
                    Numeric::I14(left) => Numeric::I14(left $operator right),
                    Numeric::F14(left) => Numeric::F14(left $operator right),
                }
            }
        }

        impl<Rhs: super::CalendarPrimitiveValue> $assign_trait<Rhs> for Numeric {
            fn $assign_method(&mut self, right: Rhs) {
                *self = (*self).$method(right);
            }
        }
    };
}

impl_numeric_ops!(Add, AddAssign, add, add_assign, +);
impl_numeric_ops!(Sub, SubAssign, sub, sub_assign, -);
impl_numeric_ops!(Mul, MulAssign, mul, mul_assign, *);
impl_numeric_ops!(Div, DivAssign, div, div_assign, /);
impl_numeric_ops!(Rem, RemAssign, rem, rem_assign, %);
impl_numeric_ops!(BitAnd, BitAndAssign, bitand, bitand_assign, &);
impl_numeric_ops!(BitOr, BitOrAssign, bitor, bitor_assign, |);
impl_numeric_ops!(BitXor, BitXorAssign, bitxor, bitxor_assign, ^);

impl From<bool> for Numeric {
    fn from(value: bool) -> Self {
        Self::Bool(value.into())
    }
}

impl From<u7> for Numeric {
    fn from(value: u7) -> Self {
        Self::U7(value.into())
    }
}

impl From<i7> for Numeric {
    fn from(value: i7) -> Self {
        Self::I7(value.into())
    }
}

impl From<u14> for Numeric {
    fn from(value: u14) -> Self {
        Self::U14(value.into())
    }
}

impl From<i14> for Numeric {
    fn from(value: i14) -> Self {
        Self::I14(value.into())
    }
}

impl From<super::Bool> for Numeric {
    fn from(value: super::Bool) -> Self {
        Self::Bool(value)
    }
}
impl From<super::Char> for Numeric {
    fn from(value: super::Char) -> Self {
        Self::Char(value)
    }
}
impl From<super::U7> for Numeric {
    fn from(value: super::U7) -> Self {
        Self::U7(value)
    }
}
impl From<super::I7> for Numeric {
    fn from(value: super::I7) -> Self {
        Self::I7(value)
    }
}
impl From<super::U14> for Numeric {
    fn from(value: super::U14) -> Self {
        Self::U14(value)
    }
}
impl From<super::I14> for Numeric {
    fn from(value: super::I14) -> Self {
        Self::I14(value)
    }
}
impl From<super::F14> for Numeric {
    fn from(value: super::F14) -> Self {
        Self::F14(value)
    }
}
impl From<Label> for Numeric {
    fn from(value: Label) -> Self {
        Self::Label(value)
    }
}
impl From<Type> for Numeric {
    fn from(value: Type) -> Self {
        Self::U14(value.value.into())
    }
}

macro_rules! from_numeric {
    ($($target:ty => $scalar:ty),+ $(,)?) => {$ (
        impl From<Numeric> for $target {
            fn from(value: Numeric) -> Self {
                Self::from(<$scalar>::from(value))
            }
        }
    )+ };
}

from_numeric!(
    super::Bool => bool,
    super::Char => nineto5_core::asciichar,
    super::U7 => crate::u7,
    super::I7 => crate::i7,
    super::U14 => crate::u14,
    super::I14 => crate::i14,
    Label => crate::u14,
    Type => crate::u14,
);

impl From<Numeric> for super::F14 {
    fn from(value: Numeric) -> Self {
        Self::from(nineto5_core::f14::from(value))
    }
}

macro_rules! numeric_conversions {
    ($source:ty => $($target:ty),+ $(,)?) => {
        $(
            impl From<$source> for $target {
                fn from(value: $source) -> Self {
                    Self::from(Numeric::from(value))
                }
            }
        )+
    };
}

numeric_conversions!(super::Bool => super::Char, super::U7, super::I7, super::U14, super::I14);
numeric_conversions!(super::Char => super::Bool, super::U7, super::I7, super::U14, super::I14);
numeric_conversions!(super::U7 => super::Bool, super::Char, super::I7, super::U14, super::I14);
numeric_conversions!(super::I7 => super::Bool, super::Char, super::U7, super::U14, super::I14);
numeric_conversions!(super::U14 => super::Bool, super::Char, super::U7, super::I7, super::I14);
numeric_conversions!(super::I14 => super::Bool, super::Char, super::U7, super::I7, super::U14);

macro_rules! primitive_to_f14 {
    ($($source:ty),+ $(,)?) => {$ (
        impl From<$source> for super::F14 {
            fn from(value: $source) -> Self {
                Self::from(nineto5_core::f14::from(value))
            }
        }
    )+ };
}

primitive_to_f14!(
    super::Bool,
    super::Char,
    super::Label,
    super::Type,
    super::U7,
    super::I7,
    super::U14,
    super::I14,
    super::Primitive,
    super::Ptr,
);
macro_rules! f14_numeric_conversions {
    ($($target:ty => $scalar:ty),+ $(,)?) => {$ (
        impl From<super::F14> for $target {
            fn from(value: super::F14) -> Self {
                Self::from(<$scalar>::from(value))
            }
        }
    )+ };
}

f14_numeric_conversions!(
    super::Bool => bool,
    super::Char => crate::u7,
    super::U7 => crate::u7,
    super::I7 => crate::i7,
    super::U14 => crate::u14,
    super::I14 => crate::i14,
    Label => crate::u14,
    Type => crate::u14,
);

impl CalendarValue for Numeric {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        match self {
            Self::Bool(value) => value.calendar_type(),
            Self::Char(value) => value.calendar_type(),
            Self::Label(value) => value.calendar_type(),
            Self::U7(value) => value.calendar_type(),
            Self::I7(value) => value.calendar_type(),
            Self::U14(value) => value.calendar_type(),
            Self::I14(value) => value.calendar_type(),
            Self::F14(value) => value.calendar_type(),
        }
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        match self {
            Self::Bool(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::Char(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::Label(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::U7(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::I7(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::U14(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::I14(value) => value.write_value_to(output, memory, source_map, custom_types),
            Self::F14(value) => value.write_value_to(output, memory, source_map, custom_types),
        }
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), crate::MemoryError> {
        match self {
            Self::Bool(value) => value.encode_value_to(memory, address),
            Self::Char(value) => value.encode_value_to(memory, address),
            Self::Label(value) => value.encode_value_to(memory, address),
            Self::U7(value) => value.encode_value_to(memory, address),
            Self::I7(value) => value.encode_value_to(memory, address),
            Self::U14(value) => value.encode_value_to(memory, address),
            Self::I14(value) => value.encode_value_to(memory, address),
            Self::F14(value) => value.encode_value_to(memory, address),
        }
    }
}
