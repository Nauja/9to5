//! Host-side value wrappers for the built-in calendar types.

#[derive(Clone, Copy)]
enum PrimitiveOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
}

fn shift_raw(value: crate::u14, shift: usize, width: u8, left: bool) -> crate::u14 {
    if shift >= usize::from(width) {
        return 0;
    }

    let mask = ((1u16 << width) - 1) as crate::u14;
    if left {
        (value << shift) & mask
    } else {
        value >> shift
    }
}

macro_rules! impl_primitive_ops {
    ($value:ty, $scalar:ty, $apply:path) => {
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::Add<Rhs> for $value {
            type Output = Self;

            fn add(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::Add)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::Sub<Rhs> for $value {
            type Output = Self;

            fn sub(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::Sub)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::Mul<Rhs> for $value {
            type Output = Self;

            fn mul(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::Mul)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::Div<Rhs> for $value {
            type Output = Self;

            fn div(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::Div)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::Rem<Rhs> for $value {
            type Output = Self;

            fn rem(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::Rem)
            }
        }

        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::AddAssign<Rhs> for $value {
            fn add_assign(&mut self, right: Rhs) {
                *self = *self + right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::SubAssign<Rhs> for $value {
            fn sub_assign(&mut self, right: Rhs) {
                *self = *self - right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::MulAssign<Rhs> for $value {
            fn mul_assign(&mut self, right: Rhs) {
                *self = *self * right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::DivAssign<Rhs> for $value {
            fn div_assign(&mut self, right: Rhs) {
                *self = *self / right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::RemAssign<Rhs> for $value {
            fn rem_assign(&mut self, right: Rhs) {
                *self = *self % right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitAnd<Rhs> for $value {
            type Output = Self;

            fn bitand(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::BitAnd)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitOr<Rhs> for $value {
            type Output = Self;

            fn bitor(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::BitOr)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitXor<Rhs> for $value {
            type Output = Self;

            fn bitxor(self, right: Rhs) -> Self::Output {
                let right: $scalar = right.into();
                $apply(self, right, crate::types::PrimitiveOp::BitXor)
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitAndAssign<Rhs> for $value {
            fn bitand_assign(&mut self, right: Rhs) {
                *self = *self & right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitOrAssign<Rhs> for $value {
            fn bitor_assign(&mut self, right: Rhs) {
                *self = *self | right;
            }
        }
        impl<Rhs: crate::types::CalendarPrimitiveValue> core::ops::BitXorAssign<Rhs> for $value {
            fn bitxor_assign(&mut self, right: Rhs) {
                *self = *self ^ right;
            }
        }
    };
}

pub mod array;
pub mod bcd;
pub mod bool;
pub mod calendar_type;
pub mod calendar_value;
pub mod char;
pub mod descriptor;
pub mod f14;
pub mod i14;
pub mod i7;
pub mod label;
pub mod numeric;
pub mod primitive;
pub mod ptr;
pub mod record;
pub mod r#type;
pub mod u14;
pub mod u7;

pub use array::{Array, ArrayType};
pub use bcd::{Bcd, BcdType};
pub use bool::{Bool, BoolType};
pub use calendar_type::{
    CalendarCustomTypeRegistry, CalendarPrimitiveType, CalendarType, CalendarTypeRegistration,
    DecodeCalendarValue, EmptyCalendarCustomTypeRegistry,
};
pub use calendar_value::{CalendarPrimitiveValue, CalendarValue};
pub use char::{Char, CharType};
pub use descriptor::{
    CalendarRecordType, CalendarTypeDescriptor, CalendarTypeIndex, CalendarTypeTag,
};
pub use f14::{F14Type, F14};
pub use i14::{I14Type, I14};
pub use i7::{I7Type, I7};
pub use label::{Label, LabelType};
pub use numeric::{Numeric, NumericType};
pub use primitive::{Primitive, PrimitiveType};
pub use ptr::{Ptr, PtrType};
pub use r#type::{Type, TypeType};
pub use record::{GenericRecordType, Record};
pub use u14::{U14Type, U14};
pub use u7::{U7Type, U7};
