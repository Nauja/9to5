//! Host-facing operations for values on the machine stack.

use crate::{
    types::{
        CalendarPrimitiveType, CalendarPrimitiveValue, CalendarType, DecodeCalendarValue,
        Primitive, PrimitiveType,
    },
    u14, CalendarTypeDescriptor, CalendarTypeIndex, CalendarValue, MachineError, Numeric,
};
use core::ops::{Add, Div, Mul, Sub};

/// Operations for pushing and consuming values on a language machine's stack.
pub trait Stack {
    /// Return whether the value stack is empty.
    fn is_empty(&self) -> bool;

    /// Return the current stack-pointer address. When the stack is non-empty,
    /// this points to the top value's first payload byte; otherwise it is the
    /// empty-stack boundary.
    fn position(&self) -> u14;

    /// Reserve `encoded_len` bytes below the current stack pointer.
    fn reserve(&self, encoded_len: u14) -> Result<u14, MachineError>;

    /// Advance the stack pointer after consuming `encoded_len` bytes.
    fn advance(&mut self, encoded_len: u14) -> Result<(), MachineError>;

    /// Copy a typed payload from `memory` at `address` and push it onto the
    /// stack. `address` points to the first payload byte; the stack value gets
    /// its type-index header from `calendar_type`.
    fn push_bytes<C: CalendarType + ?Sized>(
        &mut self,
        address: u14,
        calendar_type: &C,
    ) -> Result<(), MachineError>;

    /// Pop a typed value and copy its payload bytes to `memory` at `address`.
    /// The destination receives `value_span` bytes; the stack's type-index
    /// header is consumed but is not copied. Returns the popped descriptor.
    fn pop_bytes(&mut self, address: u14) -> Result<CalendarTypeDescriptor, MachineError>;

    /// Pop a serialized stack value into RAM at `address`, converting it to
    /// `destination_type` when possible. If `source_type_override` is present,
    /// use that type instead of the stack value's type-index header.
    fn pop_bytes_into(
        &mut self,
        address: u14,
        destination_type: CalendarTypeIndex,
        source_type_override: Option<CalendarTypeIndex>,
    ) -> Result<(), MachineError>;

    /// Discard the top typed value without clearing its former RAM bytes.
    fn pop_discard(&mut self) -> Result<CalendarTypeDescriptor, MachineError>;

    /// Encode and push a host value onto the machine stack.
    fn push_value<V: CalendarValue>(&mut self, value: &V) -> Result<(), MachineError>;

    /// Encode and push a primitive Rust value using its language type marker.
    fn push_primitive<V: CalendarPrimitiveValue>(
        &mut self,
        value: impl Into<V::Scalar>,
    ) -> Result<(), MachineError>
    where
        Self: Sized;

    /// Decode and pop a CalendarValue using the provided type marker.
    ///
    /// The stack is left unchanged if the type check or decoding fails.
    fn pop_value<T: DecodeCalendarValue>(&mut self) -> Result<T::Value, MachineError>;

    /// Decode the top stack value without consuming it.
    fn peek_value<T: DecodeCalendarValue>(&mut self) -> Result<T::Value, MachineError>
    where
        Self: Sized;

    /// Decode and pop a primitive Rust value using its language type marker.
    fn pop_primitive<V: CalendarPrimitiveValue>(&mut self) -> Result<V::Scalar, MachineError>
    where
        Self: Sized;

    /// Decode the top stack value as a primitive without consuming it.
    fn peek_primitive<V: CalendarPrimitiveValue>(&mut self) -> Result<V::Scalar, MachineError>
    where
        Self: Sized;

    /// Return the type of the top stack value without consuming it.
    fn peek_type(&self) -> Result<Option<CalendarTypeDescriptor>, MachineError>;

    /// Pop a built-in numeric value while preserving its type and signedness.
    fn pop_numeric(&mut self) -> Result<Numeric, MachineError>;

    /// Read a built-in numeric value without consuming it, preserving its type and signedness.
    fn peek_numeric(&mut self) -> Result<Numeric, MachineError>
    where
        Self: Sized;

    /// Pop a built-in numeric value and convert it to the requested type.
    fn pop_numeric_into<T>(&mut self) -> Result<T, MachineError>
    where
        T: From<Numeric>,
    {
        self.pop_numeric().map(T::from)
    }

    /// Pop a primitive value and convert it to the requested host value.
    fn pop_primitive_into<T>(&mut self) -> Result<T, MachineError>
    where
        T: From<Primitive>,
    {
        self.pop_value::<PrimitiveType>().map(T::from)
    }

    /// Pop two numeric values as `T`, add them, and push the result.
    fn pop_add_into<T>(&mut self) -> Result<(), MachineError>
    where
        T: CalendarPrimitiveValue + From<Primitive> + Add<T, Output = T>,
    {
        let right = self.pop_primitive_into::<T>()?;
        let left = self.pop_primitive_into::<T>()?;
        self.push_value(&(left + right))
    }

    /// Pop two numeric values as `T`, subtract the top value from the next,
    /// and push the result.
    fn pop_sub_into<T>(&mut self) -> Result<(), MachineError>
    where
        T: CalendarPrimitiveValue + From<Primitive> + Sub<T, Output = T>,
    {
        let right = self.pop_primitive_into::<T>()?;
        let left = self.pop_primitive_into::<T>()?;
        self.push_value(&(left - right))
    }

    /// Pop two numeric values as `T`, multiply them, and push the result.
    fn pop_mul_into<T>(&mut self) -> Result<(), MachineError>
    where
        T: CalendarPrimitiveValue + From<Primitive> + Mul<T, Output = T>,
    {
        let right = self.pop_primitive_into::<T>()?;
        let left = self.pop_primitive_into::<T>()?;
        self.push_value(&(left * right))
    }

    /// Pop two numeric values as `T`, divide the next value by the top value,
    /// and push the result.
    fn pop_div_into<T>(&mut self) -> Result<(), MachineError>
    where
        T: CalendarPrimitiveValue + From<Primitive> + Div<T, Output = T>,
    {
        let right = self.pop_primitive_into::<T>()?;
        let left = self.pop_primitive_into::<T>()?;
        self.push_value(&(left / right))
    }

    /// Pop two primitive values as `T`, compare the next value with the top
    /// value, and push -1, 0, or 1 as an `I14`.
    fn pop_compare_into<T>(&mut self) -> Result<(), MachineError>
    where
        Self: Sized,
        T: CalendarPrimitiveValue + From<Primitive> + PartialOrd,
    {
        let right = self.pop_primitive_into::<T>()?;
        let left = self.pop_primitive_into::<T>()?;
        let comparison = match left.partial_cmp(&right) {
            Some(core::cmp::Ordering::Less) => -1,
            Some(core::cmp::Ordering::Greater) => 1,
            _ => 0,
        };
        self.push_primitive::<crate::types::I14>(comparison as crate::i14)
    }

    /// Pop the top primitive value, cast it to `destination`, and push the
    /// converted primitive.
    fn cast_primitive<C: CalendarType>(&mut self, destination: &C) -> Result<(), MachineError>
    where
        Self: Sized,
    {
        self.cast_primitive_from::<crate::types::PrimitiveType, u14, C>(destination)
    }

    /// Pop a primitive decoded by the source marker `S`, cast it to
    /// `destination`, and push the converted primitive.
    fn cast_primitive_from<S, T, C>(&mut self, destination: &C) -> Result<(), MachineError>
    where
        Self: Sized,
        S: CalendarPrimitiveType<T>,
        S::Value: CalendarPrimitiveValue<Scalar = T>,
        C: CalendarType,
    {
        let value = self.pop_value::<S>()?;
        let converted = value.cast_to_primitive(destination)?;
        self.push_value(&converted)
    }
}
