use crate::{machine::MachineError, types::CalendarType, u14, Memory};
use alloc::boxed::Box;
use core::cmp::{Eq, Ord, PartialEq, PartialOrd};
use core::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div, DivAssign,
    Mul, MulAssign, Not, Rem, RemAssign, Shl, Shr, Sub, SubAssign,
};

/// A built-in primitive value that supports the language's scalar operations.
pub trait CalendarPrimitiveValue:
    Sized
    + CalendarValue
    + Add
    + AddAssign
    + Sub
    + SubAssign
    + Mul
    + MulAssign
    + Shl<usize, Output = Self>
    + Shr<usize, Output = Self>
    + Div
    + DivAssign
    + Rem
    + RemAssign
    + BitAnd
    + BitAndAssign
    + BitOr
    + BitOrAssign
    + BitXor
    + BitXorAssign
    + Not<Output = super::Bool>
    + Eq
    + PartialEq
    + Ord
    + PartialOrd
    + Into<Self::Scalar>
    + Into<nineto5_core::asciichar>
    + Into<bool>
    + Into<crate::u7>
    + Into<crate::u14>
    + Into<crate::i7>
    + Into<crate::i14>
    + Into<crate::f14>
{
    /// Rust scalar used by host-facing primitive memory and stack operations.
    type Scalar;
    /// The static marker that describes this value's primitive language type.
    type Type: super::CalendarPrimitiveType<Self::Scalar> + super::DecodeCalendarValue<Value = Self>;

    /// Cast this primitive to a numeric value of the language type represented
    /// by `target`.
    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError>;

    /// Cast this primitive to a value of the language type represented by
    /// `target`.
    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError>;
}

macro_rules! impl_primitive_integer_conversions {
    (u7: $($byte_type:ty),*; u14: $($word_type:ty),*; i7: $($signed_byte_type:ty),*; i14: $($signed_word_type:ty),* $(;)?) => {
        $(
            impl From<$byte_type> for crate::u7 {
                fn from(value: $byte_type) -> Self {
                    crate::u7::from(super::Numeric::from(value))
                }
            }
        )*
        $(
            impl From<$word_type> for crate::u14 {
                fn from(value: $word_type) -> Self {
                    crate::u14::from(super::Numeric::from(value))
                }
            }
        )*
        $(
            impl From<$signed_byte_type> for crate::i7 {
                fn from(value: $signed_byte_type) -> Self {
                    crate::i7::from(super::Numeric::from(value))
                }
            }
        )*
        $(
            impl From<$signed_word_type> for crate::i14 {
                fn from(value: $signed_word_type) -> Self {
                    crate::i14::from(super::Numeric::from(value))
                }
            }
        )*
    };
}

impl_primitive_integer_conversions!(
    u7: super::Bool, super::I7, super::U14, super::I14;
    u14: super::Bool, super::Char, super::U7, super::I7, super::I14;
    i7: super::Bool, super::Char, super::U7, super::U14, super::I14;
    i14: super::Bool, super::Char, super::U7, super::I7, super::U14;
);

impl From<super::Primitive> for crate::u7 {
    fn from(value: super::Primitive) -> Self {
        crate::u14::from(value) as Self
    }
}

impl From<super::Primitive> for crate::i7 {
    fn from(value: super::Primitive) -> Self {
        crate::u14::from(value) as Self
    }
}

impl From<super::Primitive> for crate::i14 {
    fn from(value: super::Primitive) -> Self {
        crate::u14::from(value) as Self
    }
}

impl From<super::F14> for crate::u7 {
    fn from(value: super::F14) -> Self {
        value.value.into()
    }
}
impl From<super::F14> for crate::u14 {
    fn from(value: super::F14) -> Self {
        value.value.into()
    }
}
impl From<super::F14> for crate::i7 {
    fn from(value: super::F14) -> Self {
        value.value.into()
    }
}
impl From<super::F14> for crate::i14 {
    fn from(value: super::F14) -> Self {
        value.value.into()
    }
}

impl From<super::Numeric> for crate::u7 {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => bool::from(value) as crate::u7,
            super::Numeric::Char(value) => value.value,
            super::Numeric::Label(value) => value.value as crate::u7,
            super::Numeric::U7(value) => value.value,
            super::Numeric::I7(value) => value.value as crate::u7,
            super::Numeric::U14(value) => value.value as crate::u7,
            super::Numeric::I14(value) => value.value as crate::u7,
            super::Numeric::F14(value) => value.value.into(),
        }
    }
}
impl From<super::Numeric> for crate::u14 {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => bool::from(value) as crate::u14,
            super::Numeric::Char(value) => crate::u14::from(value.value),
            super::Numeric::Label(value) => value.value,
            super::Numeric::U7(value) => crate::u14::from(value.value),
            super::Numeric::I7(value) => value.value as crate::u14,
            super::Numeric::U14(value) => value.value,
            super::Numeric::I14(value) => value.value as crate::u14,
            super::Numeric::F14(value) => value.value.into(),
        }
    }
}
impl From<super::Numeric> for crate::i7 {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => bool::from(value) as crate::i7,
            super::Numeric::Char(value) => value.value as crate::i7,
            super::Numeric::Label(value) => value.value as crate::i7,
            super::Numeric::U7(value) => value.value as crate::i7,
            super::Numeric::I7(value) => value.value,
            super::Numeric::U14(value) => value.value as crate::i7,
            super::Numeric::I14(value) => value.value as crate::i7,
            super::Numeric::F14(value) => value.value.into(),
        }
    }
}
impl From<super::Numeric> for crate::i14 {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => bool::from(value) as crate::i14,
            super::Numeric::Char(value) => value.value as crate::i14,
            super::Numeric::Label(value) => value.value as crate::i14,
            super::Numeric::U7(value) => value.value as crate::i14,
            super::Numeric::I7(value) => value.value as crate::i14,
            super::Numeric::U14(value) => value.value as crate::i14,
            super::Numeric::I14(value) => value.value,
            super::Numeric::F14(value) => value.value.into(),
        }
    }
}

impl From<super::Label> for crate::u7 {
    fn from(value: super::Label) -> Self {
        value.value as crate::u7
    }
}

impl From<super::Type> for crate::u7 {
    fn from(value: super::Type) -> Self {
        value.value as crate::u7
    }
}

impl From<super::Label> for crate::i7 {
    fn from(value: super::Label) -> Self {
        value.value as crate::i7
    }
}

impl From<super::Type> for crate::i7 {
    fn from(value: super::Type) -> Self {
        value.value as crate::i7
    }
}

impl From<super::Label> for crate::i14 {
    fn from(value: super::Label) -> Self {
        value.value as crate::i14
    }
}

impl From<super::Type> for crate::i14 {
    fn from(value: super::Type) -> Self {
        value.value as crate::i14
    }
}

macro_rules! impl_primitive_conversions {
    ($($value_type:ty),+ $(,)?) => {
        $(
            impl From<$value_type> for crate::f14 {
                fn from(value: $value_type) -> Self {
                    crate::f14::from(super::Numeric::from(value))
                }
            }

        )+
    };
}

impl From<super::Numeric> for crate::f14 {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => crate::f14::from(crate::u7::from(bool::from(value))),
            super::Numeric::Char(value) => crate::f14::from(crate::u7::from(value)),
            super::Numeric::Label(value) => crate::f14::from(crate::u14::from(value)),
            super::Numeric::U7(value) => crate::f14::from(crate::u7::from(value)),
            super::Numeric::I7(value) => crate::f14::from(crate::i7::from(value)),
            super::Numeric::U14(value) => crate::f14::from(crate::u14::from(value)),
            super::Numeric::I14(value) => crate::f14::from(crate::i14::from(value)),
            super::Numeric::F14(value) => value.value,
        }
    }
}

impl_primitive_conversions!(
    super::Bool,
    super::Char,
    super::Label,
    super::Type,
    super::U7,
    super::I7,
    super::U14,
    super::I14,
    super::Primitive,
);

impl From<super::Ptr> for crate::f14 {
    fn from(value: super::Ptr) -> Self {
        super::Numeric::from(super::Primitive::Ptr(value)).into()
    }
}

macro_rules! impl_primitive_bool_conversions {
    ($($value_type:ty),+ $(,)?) => {
        $(
            impl From<$value_type> for bool {
                fn from(value: $value_type) -> Self {
                    bool::from(super::Numeric::from(value))
                }
            }
        )+
    };
}

impl_primitive_bool_conversions!(
    super::Char,
    super::Label,
    super::Type,
    super::U7,
    super::I7,
    super::U14,
    super::I14,
    super::F14,
    super::Primitive,
);

impl From<super::Numeric> for bool {
    fn from(value: super::Numeric) -> Self {
        match value {
            super::Numeric::Bool(value) => value.value,
            super::Numeric::Char(value) => crate::u7::from(value) != 0,
            super::Numeric::Label(value) => value.value != 0,
            super::Numeric::U7(value) => crate::u7::from(value) != 0,
            super::Numeric::I7(value) => crate::i7::from(value) != 0,
            super::Numeric::U14(value) => crate::u14::from(value) != 0,
            super::Numeric::I14(value) => crate::i14::from(value) != 0,
            super::Numeric::F14(value) => !value.value.is_zero(),
        }
    }
}

impl From<super::Ptr> for bool {
    fn from(value: super::Ptr) -> Self {
        bool::from(super::Numeric::from(super::Primitive::Ptr(value)))
    }
}

impl CalendarPrimitiveValue for super::Bool {
    type Scalar = bool;
    type Type = super::BoolType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::Char {
    type Scalar = crate::u7;
    type Type = super::CharType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::Label {
    type Scalar = crate::u14;
    type Type = super::LabelType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::Type {
    type Scalar = crate::u14;
    type Type = super::TypeType;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(super::Primitive::from(self)).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::U7 {
    type Scalar = crate::u7;
    type Type = super::U7Type;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::I7 {
    type Scalar = crate::i7;
    type Type = super::I7Type;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::U14 {
    type Scalar = crate::u14;
    type Type = super::U14Type;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::I14 {
    type Scalar = crate::i14;
    type Type = super::I14Type;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}
impl CalendarPrimitiveValue for super::F14 {
    type Scalar = nineto5_core::f14;
    type Type = super::F14Type;

    fn cast_to_numeric<C: CalendarType>(self, target: &C) -> Result<super::Numeric, MachineError> {
        super::Numeric::from(self).cast_to_numeric(target)
    }

    fn cast_to_primitive<C: CalendarType>(
        self,
        target: &C,
    ) -> Result<super::Primitive, MachineError> {
        self.cast_to_numeric(target).map(super::Primitive::from)
    }
}

/// A host value that can be decoded from and encoded onto the machine stack.
pub trait CalendarValue {
    /// Return the language type represented by this host value.
    fn calendar_type(&self) -> &dyn CalendarType;

    /// Format this value, reading any referenced payload from memory.
    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result;

    /// Format this value for a print syscall. Most values use their ordinary
    /// representation; pointers can override this to print their target.
    fn print_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.write_value_to(output, memory, source_map, custom_types)
    }

    /// Encode this value's payload at a RAM address.
    fn encode_value_to(&self, memory: &mut dyn Memory, address: u14) -> Result<(), MachineError>;
}

impl<T: CalendarValue + ?Sized> CalendarValue for Box<T> {
    fn calendar_type(&self) -> &dyn CalendarType {
        self.as_ref().calendar_type()
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.as_ref()
            .write_value_to(output, memory, source_map, _custom_types)
    }

    fn print_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        source_map: Option<&crate::SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.as_ref()
            .print_value_to(output, memory, source_map, custom_types)
    }

    fn encode_value_to(&self, memory: &mut dyn Memory, address: u14) -> Result<(), MachineError> {
        self.as_ref().encode_value_to(memory, address)
    }
}
