use super::descriptor::{CalendarRecordType, CalendarTypeTag};
use crate::{u14, CalendarTypeDescriptor, CalendarValue, MachineError, Memory, SourceMap};

/// Type marker used to describe and format calendar values.
pub trait CalendarType {
    /// Host value represented by this type marker. This is sized-only so
    /// heterogeneous type markers can still be used behind `dyn CalendarType`.
    type Value: CalendarValue
    where
        Self: Sized;

    /// Return the descriptor represented by this type marker.
    fn descriptor(&self) -> &CalendarTypeDescriptor;

    /// Convert a calendar value into this type's host value when the value
    /// types define that conversion.
    fn cast<V>(&self, other: &V) -> Result<Self::Value, MachineError>
    where
        Self: Sized,
        V: CalendarValue + Clone,
        Self::Value: From<V>,
    {
        Ok(Self::Value::from(other.clone()))
    }

    /// Return the seven-bit tag represented by this type marker.
    fn tag(&self) -> CalendarTypeTag {
        self.descriptor().tag()
    }

    /// Return the payload span of a value of this type.
    fn value_span(&self) -> u14 {
        self.descriptor().value_span
    }

    /// Return the serialized span, including the type-index cell.
    fn type_span(&self) -> u14 {
        self.value_span() + 1
    }

    /// Encode the tag and payload word of this calendar type descriptor.
    fn to_word(&self) -> u14 {
        (*self.descriptor()).into()
    }

    /// Encode both words of this calendar type descriptor, including its span.
    fn to_words(&self) -> [u14; 2] {
        (*self.descriptor()).into()
    }

    /// Compare this type with another type marker.
    fn is_same_type(&self, memory: &dyn Memory, other: &dyn CalendarType) -> bool {
        self.descriptor().is_same_type(memory, other)
    }

    /// Format the payload beginning at `address` using this type's descriptor.
    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result;

    /// Format a value for a print syscall. A top-level pointer is followed so
    /// the syscall prints its target value instead of the pointer address.
    fn print_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result;

    /// Return the element type-table index when this is an array type.
    fn array_element(&self) -> Option<crate::types::CalendarTypeIndex> {
        self.descriptor().array_element()
    }

    /// Return the target type-table index when this is a pointer type.
    fn pointer_target(&self) -> Option<crate::types::CalendarTypeIndex> {
        self.descriptor().pointer_target()
    }

    /// Return the record kind represented by this type, if it is a record.
    fn record_type(&self) -> Option<CalendarRecordType> {
        self.descriptor().record_type()
    }

    fn is_composite(&self) -> bool {
        self.descriptor().is_composite()
    }
    fn is_byte(&self) -> bool {
        self.descriptor().is_byte()
    }
    fn is_word(&self) -> bool {
        self.descriptor().is_word()
    }
    fn is_bool(&self) -> bool {
        self.descriptor().is_bool()
    }
    fn is_char(&self) -> bool {
        self.descriptor().is_char()
    }
    fn is_type(&self) -> bool {
        self.descriptor().is_type()
    }
    fn is_u7(&self) -> bool {
        self.descriptor().is_u7()
    }
    fn is_i7(&self) -> bool {
        self.descriptor().is_i7()
    }
    fn is_u14(&self) -> bool {
        self.descriptor().is_u14()
    }
    fn is_i14(&self) -> bool {
        self.descriptor().is_i14()
    }
    fn is_float(&self) -> bool {
        self.descriptor().is_float()
    }
    fn is_signed(&self) -> bool {
        self.descriptor().is_signed()
    }
    fn is_unsigned(&self) -> bool {
        self.descriptor().is_unsigned()
    }
    fn is_int(&self) -> bool {
        self.descriptor().is_int()
    }
    fn is_numeric(&self) -> bool {
        self.descriptor().is_numeric()
    }
    fn is_pointer(&self) -> bool {
        self.descriptor().is_pointer()
    }
    fn is_record(&self) -> bool {
        self.descriptor().is_record()
    }
    fn is_generic_record(&self) -> bool {
        self.descriptor().is_generic_record()
    }
    fn is_bcd(&self) -> bool {
        self.descriptor().is_bcd()
    }
    fn is_custom_record(&self) -> bool {
        self.descriptor().is_custom_record()
    }
    fn is_array(&self) -> bool {
        self.descriptor().is_array()
    }
    fn is_label(&self) -> bool {
        self.descriptor().is_label()
    }
}

/// Static descriptor and payload encoding for a primitive calendar type.
/// `Self` identifies the language type, while `T` is its Rust payload type.
/// The generic payload lets aliases such as `u7` represent both U7 and Char.
pub trait CalendarPrimitiveType<T>:
    DecodeCalendarValue<Value: super::calendar_value::CalendarPrimitiveValue>
{
    const DESCRIPTOR: CalendarTypeDescriptor;
    const TAG: super::CalendarTypeTag = Self::DESCRIPTOR.tag;
    const VALUE_SPAN: u14 = Self::DESCRIPTOR.value_span;
    const TYPE_SPAN: u14 = Self::VALUE_SPAN + 1;

    fn write_value<M: Memory + ?Sized>(
        memory: &mut M,
        address: u14,
        value: T,
    ) -> Result<(), MachineError>;

    fn read_value<M: Memory + ?Sized>(memory: &M, address: u14) -> Result<T, MachineError>;
}

/// Decodes the payload of a concrete calendar type into its host value.
pub trait DecodeCalendarValue: TryFrom<CalendarTypeDescriptor> {
    type Value: crate::CalendarValue;

    fn descriptor(&self) -> &CalendarTypeDescriptor;

    /// Decode a serialized value, including its type-index cell. The memory
    /// validates the descriptor and dispatches to `decode_value_from`.
    fn decode_type_from<M: Memory>(memory: &M, address: u14) -> Result<Self::Value, MachineError>
    where
        Self: Sized,
    {
        let payload_address = address.checked_add(1).ok_or(MachineError::Runtime)?;
        memory.read_value_with_type::<Self>(payload_address)
    }

    /// Decode the payload after the type-index cell.
    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: u14,
    ) -> Result<Self::Value, MachineError>;
}

impl<T: DecodeCalendarValue> CalendarType for T {
    type Value
        = <T as DecodeCalendarValue>::Value
    where
        Self: Sized;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        DecodeCalendarValue::descriptor(self)
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.decode_value_from(memory, address)
            .map_err(|_| core::fmt::Error)?
            .write_value_to(output, memory, source_map, custom_types)
    }

    fn print_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.decode_value_from(memory, address)
            .map_err(|_| core::fmt::Error)?
            .print_value_to(output, memory, source_map, custom_types)
    }
}

/// Maps host-defined record tags to their type markers and decodes their payloads.
pub trait CalendarCustomTypeRegistry {
    fn custom_type(&self, tag: CalendarTypeTag) -> Option<&dyn CalendarType>;

    fn decode_value_from(
        &self,
        tag: CalendarTypeTag,
        memory: &dyn Memory,
        address: u14,
    ) -> Result<alloc::boxed::Box<dyn crate::CalendarValue>, MachineError>;
}

/// Registry used when a host has not installed any custom types.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyCalendarCustomTypeRegistry;

impl CalendarCustomTypeRegistry for EmptyCalendarCustomTypeRegistry {
    fn custom_type(&self, _tag: CalendarTypeTag) -> Option<&dyn CalendarType> {
        None
    }

    fn decode_value_from(
        &self,
        _tag: CalendarTypeTag,
        _memory: &dyn Memory,
        _address: u14,
    ) -> Result<alloc::boxed::Box<dyn crate::CalendarValue>, MachineError> {
        Err(MachineError::Runtime)
    }
}

/// Conversion requirements for concrete, descriptor-backed type markers.
/// Kept separate so `CalendarType` remains usable as a trait object.
pub trait CalendarTypeRegistration:
    CalendarType + Into<CalendarTypeDescriptor> + TryFrom<CalendarTypeDescriptor>
{
}

impl<T> CalendarTypeRegistration for T where
    T: CalendarType + Into<CalendarTypeDescriptor> + TryFrom<CalendarTypeDescriptor>
{
}
