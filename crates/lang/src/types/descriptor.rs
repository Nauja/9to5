use super::{CalendarType, DecodeCalendarValue};
use crate::{u14, u7, CalendarValue, MachineError, Memory, SourceMap, U7_MAX};
use core::fmt::Write as FmtWrite;

/// Index of a type in the seven-bit calendar type table.
pub type CalendarTypeIndex = u7;

/// Record-kind value added to tag 11 to form a record's tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum CalendarRecordType {
    Generic,
    Custom(u14),
}
impl CalendarRecordType {
    pub const fn value(self) -> u14 {
        match self {
            Self::Generic => 0,
            Self::Custom(value) => value,
        }
    }
}

/// A calendar type tag. Built-in tags are fixed; hosts may use any remaining
/// U14 value for custom types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(transparent)]
pub struct CalendarTypeTag(u14);

#[allow(non_upper_case_globals)]
impl CalendarTypeTag {
    pub const Label: Self = Self(0);
    pub const Bool: Self = Self(1);
    pub const Char: Self = Self(2);
    pub const U7: Self = Self(3);
    pub const I7: Self = Self(4);
    pub const U14: Self = Self(5);
    pub const I14: Self = Self(6);
    pub const F14: Self = Self(7);
    pub const Type: Self = Self(8);
    pub const Array: Self = Self(9);
    pub const Pointer: Self = Self(10);
    pub const GenericRecord: Self = Self(11);

    pub const fn from_raw(value: u14) -> Self {
        Self(value)
    }

    pub const fn raw(self) -> u14 {
        self.0
    }

    /// Stable short name for built-in tags, or a generic name for host tags.
    pub const fn name(self) -> &'static str {
        match self.0 {
            0 => "label",
            1 => "bool",
            2 => "char",
            3 => "u7",
            4 => "i7",
            5 => "u14",
            6 => "i14",
            7 => "f14",
            8 => "type",
            9 => "array",
            10 => "pointer",
            11 => "record",
            _ => "custom",
        }
    }
}

impl core::fmt::Display for CalendarTypeTag {
    fn fmt(&self, output: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        output.write_str(self.name())
    }
}

/// Calendar type-table entry. It occupies eight bytes: a U14 tag, U7 payload
/// with one padding byte, a U14 value span, and two U7 type-index bytes.
#[derive(
    Debug,
    Clone,
    Copy,
    serde::Serialize,
    serde::Deserialize,
    zerocopy::FromZeroes,
    zerocopy::FromBytes,
)]
#[repr(C)]
pub struct CalendarTypeDescriptor {
    /// Word 0: U14 type tag.
    pub tag: u14,
    /// Word 1: seven-bit payload, usually a nested type index.
    pub payload: u7,
    /// Unused high byte of the payload word; kept to preserve word alignment.
    payload_padding: u7,
    /// Word 2: byte span of the value payload.
    pub value_span: u14,
    /// Final two-byte slot: assigned and canonical type-table index bytes.
    pub type_index: u7,
    pub canonical_type_index: u7,
}

impl PartialEq for CalendarTypeDescriptor {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag
            && self.payload == other.payload
            && self.value_span == other.value_span
    }
}

impl Eq for CalendarTypeDescriptor {}

impl From<CalendarTypeDescriptor> for u14 {
    fn from(descriptor: CalendarTypeDescriptor) -> Self {
        descriptor.tag
    }
}

impl From<CalendarTypeDescriptor> for [u14; 4] {
    fn from(descriptor: CalendarTypeDescriptor) -> Self {
        [
            descriptor.tag,
            u14::from(descriptor.payload) | (u14::from(descriptor.payload_padding) << 8),
            descriptor.value_span,
            u14::from_le_bytes([descriptor.type_index, descriptor.canonical_type_index]),
        ]
    }
}

#[allow(non_upper_case_globals, non_snake_case)]
impl CalendarTypeDescriptor {
    pub const WORD_COUNT: usize = 4;
    pub const Empty: Self = Self::new(CalendarTypeTag::from_raw(crate::U14_MAX), U7_MAX, 0);
    pub const Label: Self = Self::Word(CalendarTypeTag::Label).with_indices(0, 0);
    pub const Bool: Self = Self::Byte(CalendarTypeTag::Bool).with_indices(1, 1);
    pub const Char: Self = Self::Byte(CalendarTypeTag::Char).with_indices(2, 2);
    pub const U7: Self = Self::Byte(CalendarTypeTag::U7).with_indices(3, 3);
    pub const I7: Self = Self::Byte(CalendarTypeTag::I7).with_indices(4, 4);
    pub const U14: Self = Self::Word(CalendarTypeTag::U14).with_indices(5, 5);
    pub const I14: Self = Self::Word(CalendarTypeTag::I14).with_indices(6, 6);
    pub const F14: Self = Self::Word(CalendarTypeTag::F14).with_indices(7, 7);
    pub const Type: Self = Self::Word(CalendarTypeTag::Type).with_indices(8, 8);

    pub const fn Byte(tag: CalendarTypeTag) -> Self {
        Self::new(tag, 0, 1)
    }
    pub const fn Word(tag: CalendarTypeTag) -> Self {
        Self::new(tag, 0, 2)
    }

    pub const fn Array(element: CalendarTypeIndex, value_span: u14) -> Self {
        Self::new(CalendarTypeTag::Array, element, value_span)
    }
    pub const fn Ptr(target: CalendarTypeIndex) -> Self {
        Self::new(CalendarTypeTag::Pointer, target, 2)
    }
    pub const fn Record(record: CalendarRecordType, value_span: u14) -> Self {
        Self::new(
            CalendarTypeTag::from_raw(11 + record.value()),
            0,
            value_span,
        )
    }

    /// Descriptor for a host-defined record with a stable tag. Tag 11 is the
    /// source-defined generic record; host records use tags 12 and above.
    pub const fn HostRecord(tag: u14, value_span: u14) -> Option<Self> {
        if tag < 12 || tag > crate::U14_MAX as u14 {
            None
        } else {
            Some(Self::new(CalendarTypeTag::from_raw(tag), 0, value_span))
        }
    }
    const fn new(tag: CalendarTypeTag, payload: u7, value_span: u14) -> Self {
        Self {
            tag: tag.raw(),
            payload,
            payload_padding: 0,
            value_span,
            type_index: 0,
            canonical_type_index: 0,
        }
    }

    pub const fn with_indices(
        mut self,
        type_index: CalendarTypeIndex,
        canonical_type_index: CalendarTypeIndex,
    ) -> Self {
        self.type_index = type_index & U7_MAX;
        self.canonical_type_index = canonical_type_index & U7_MAX;
        self
    }

    pub const fn tag(self) -> CalendarTypeTag {
        CalendarTypeTag::from_raw(self.tag)
    }

    /// Whether this descriptor is one of the nine fixed primitive types.
    pub const fn is_primitive(self) -> bool {
        self.tag <= CalendarTypeTag::Type.raw()
    }

    /// Whether this descriptor is the unused type-table slot marker.
    pub const fn is_empty(self) -> bool {
        self.tag == crate::U14_MAX && self.payload == U7_MAX
    }

    pub const fn from_words(tag: u14, payload: u14, value_span: u14, indices: u14) -> Option<Self> {
        let [payload, payload_padding] = payload.to_le_bytes();
        let [type_index, canonical_type_index] = indices.to_le_bytes();
        if tag > crate::U14_MAX as u14
            || payload > U7_MAX
            || payload_padding > U7_MAX
            || type_index > U7_MAX
            || canonical_type_index > U7_MAX
        {
            return None;
        }
        let value_span = match tag {
            0 => 2,
            1..=4 => 1,
            5..=8 | 10 => 2,
            _ => value_span,
        };
        Some(Self {
            tag,
            payload,
            payload_padding,
            value_span,
            type_index,
            canonical_type_index,
        })
    }
    pub const fn from_word(word: u14) -> Option<Self> {
        Self::from_words(word, 0, 0, 0)
    }
    pub const fn width_bits(self) -> Option<u8> {
        match self.tag() {
            CalendarTypeTag::Label
            | CalendarTypeTag::U14
            | CalendarTypeTag::I14
            | CalendarTypeTag::F14
            | CalendarTypeTag::Type
            | CalendarTypeTag::Pointer => Some(14),
            CalendarTypeTag::Bool
            | CalendarTypeTag::Char
            | CalendarTypeTag::U7
            | CalendarTypeTag::I7 => Some(7),
            _ => None,
        }
    }
    pub fn cast_to(self, destination: Self, value: crate::u14) -> Option<crate::u14> {
        let source_width = self.width_bits()?;
        let destination_width = destination.width_bits()?;
        let source_mask = ((1u16 << source_width) - 1) as crate::u14;
        let destination_mask = ((1u16 << destination_width) - 1) as crate::u14;
        let raw = value & source_mask;
        let extended = if self.is_signed() {
            let sign_bit = 1u16 << (source_width - 1);
            if raw & sign_bit == 0 {
                raw
            } else {
                raw | (crate::U14_MAX & !source_mask)
            }
        } else {
            raw
        };
        Some(extended & destination_mask)
    }
    pub fn descriptor(self) -> Result<Self, MachineError> {
        Ok(self)
    }
}

impl CalendarType for CalendarTypeDescriptor {
    type Value
        = alloc::boxed::Box<dyn CalendarValue>
    where
        Self: Sized;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        self
    }

    fn tag(&self) -> CalendarTypeTag {
        CalendarTypeDescriptor::tag(*self)
    }

    fn value_span(&self) -> u14 {
        self.value_span
    }

    fn array_element(&self) -> Option<CalendarTypeIndex> {
        if matches!(self.tag(), CalendarTypeTag::Array) {
            Some(self.payload)
        } else {
            None
        }
    }

    fn pointer_target(&self) -> Option<CalendarTypeIndex> {
        if matches!(self.tag(), CalendarTypeTag::Pointer) {
            Some(self.payload)
        } else {
            None
        }
    }

    fn record_type(&self) -> Option<CalendarRecordType> {
        match self.tag() {
            CalendarTypeTag::GenericRecord => Some(CalendarRecordType::Generic),
            tag if tag.raw() >= 12 && !self.is_empty() => {
                Some(CalendarRecordType::Custom(tag.raw() - 11))
            }
            _ => None,
        }
    }

    fn is_same_type(&self, memory: &dyn Memory, other: &dyn CalendarType) -> bool {
        fn same_type(
            memory: &dyn Memory,
            left: &CalendarTypeDescriptor,
            right: &CalendarTypeDescriptor,
            depth: usize,
        ) -> bool {
            if left == right {
                return true;
            }
            if depth >= 128 {
                return false;
            }

            match (left.tag(), right.tag()) {
                (CalendarTypeTag::Array, CalendarTypeTag::Array) => {
                    let (Some(left_index), Some(right_index)) =
                        (left.array_element(), right.array_element())
                    else {
                        return false;
                    };
                    let Ok(left) = memory.get_type(left_index) else {
                        return false;
                    };
                    let Ok(right) = memory.get_type(right_index) else {
                        return false;
                    };
                    same_type(memory, &left, &right, depth + 1)
                }
                (CalendarTypeTag::Pointer, CalendarTypeTag::Pointer) => {
                    let (Some(left_index), Some(right_index)) =
                        (left.pointer_target(), right.pointer_target())
                    else {
                        return false;
                    };
                    let Ok(left) = memory.get_type(left_index) else {
                        return false;
                    };
                    let Ok(right) = memory.get_type(right_index) else {
                        return false;
                    };
                    same_type(memory, &left, &right, depth + 1)
                }
                (left_tag, right_tag)
                    if left_tag == right_tag && left.is_record() && right.is_record() =>
                {
                    left == right
                }
                _ => false,
            }
        }

        same_type(memory, self, other.descriptor(), 0)
    }

    fn is_composite(&self) -> bool {
        self.is_array() || self.is_record()
    }
    fn is_byte(&self) -> bool {
        self.value_span == 1
    }
    fn is_word(&self) -> bool {
        self.value_span == 2
    }
    fn is_bool(&self) -> bool {
        self.tag() == CalendarTypeTag::Bool
    }
    fn is_char(&self) -> bool {
        self.tag() == CalendarTypeTag::Char
    }
    fn is_type(&self) -> bool {
        self.tag() == CalendarTypeTag::Type
    }
    fn is_u7(&self) -> bool {
        self.tag() == CalendarTypeTag::U7
    }
    fn is_i7(&self) -> bool {
        self.tag() == CalendarTypeTag::I7
    }
    fn is_u14(&self) -> bool {
        self.tag() == CalendarTypeTag::U14
    }
    fn is_i14(&self) -> bool {
        self.tag() == CalendarTypeTag::I14
    }
    fn is_float(&self) -> bool {
        self.tag() == CalendarTypeTag::F14
    }
    fn is_signed(&self) -> bool {
        matches!(self.tag(), CalendarTypeTag::I7 | CalendarTypeTag::I14)
    }
    fn is_unsigned(&self) -> bool {
        matches!(
            self.tag(),
            CalendarTypeTag::Bool
                | CalendarTypeTag::Char
                | CalendarTypeTag::U7
                | CalendarTypeTag::U14
        )
    }
    fn is_int(&self) -> bool {
        self.is_signed() || self.is_unsigned()
    }
    fn is_numeric(&self) -> bool {
        self.is_bool() || self.is_char() || self.is_int() || self.is_float()
    }
    fn is_pointer(&self) -> bool {
        self.tag() == CalendarTypeTag::Pointer
    }
    fn is_record(&self) -> bool {
        self.record_type().is_some()
    }
    fn is_generic_record(&self) -> bool {
        self.tag() == CalendarTypeTag::GenericRecord
    }
    fn is_custom_record(&self) -> bool {
        matches!(self.record_type(), Some(CalendarRecordType::Custom(_)))
    }
    fn is_array(&self) -> bool {
        self.tag() == CalendarTypeTag::Array
    }
    fn is_label(&self) -> bool {
        self.tag() == CalendarTypeTag::Label
    }

    fn write_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        use CalendarTypeTag as Tag;
        match self.tag() {
            Tag::Bool => super::bool::Bool::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Char => super::char::Char::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Label => super::label::Label::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::U7 => super::u7::U7::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::I7 => super::i7::I7::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::U14 => super::u14::U14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::I14 => super::i14::I14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::F14 => super::f14::F14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Type => super::r#type::Type::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Array => {
                <super::array::ArrayType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)
                    .map_err(|_| core::fmt::Error)?
                    .write_value_to(output, memory, address, source_map, custom_types)
            }
            Tag::Pointer => {
                <super::ptr::PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)
                    .map_err(|_| core::fmt::Error)?
                    .write_value_to(output, memory, address, source_map, custom_types)
            }
            Tag::GenericRecord => <super::record::GenericRecordType as TryFrom<
                CalendarTypeDescriptor,
            >>::try_from(*self)
            .map_err(|_| core::fmt::Error)?
            .write_value_to(output, memory, address, source_map, custom_types),
            _ => {
                let custom_type = custom_types
                    .custom_type(self.tag())
                    .ok_or(core::fmt::Error)?;
                custom_type.write_value_to(output, memory, address, source_map, custom_types)
            }
        }
    }

    fn print_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.decode_value_from(memory, address, custom_types)
            .map_err(|_| core::fmt::Error)?
            .print_value_to(output, memory, source_map, custom_types)
    }
}

impl CalendarTypeDescriptor {
    /// Decode the payload beginning at `address` into an erased host value.
    pub fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: u14,
        custom_types: &dyn super::CalendarCustomTypeRegistry,
    ) -> Result<alloc::boxed::Box<dyn CalendarValue>, MachineError> {
        use CalendarTypeTag as Tag;

        let value: alloc::boxed::Box<dyn CalendarValue> = match self.tag() {
            Tag::Bool => {
                alloc::boxed::Box::new(super::bool::BoolType.decode_value_from(memory, address)?)
            }
            Tag::Char => {
                alloc::boxed::Box::new(super::char::CharType.decode_value_from(memory, address)?)
            }
            Tag::Label => {
                alloc::boxed::Box::new(super::label::LabelType.decode_value_from(memory, address)?)
            }
            Tag::U7 => {
                alloc::boxed::Box::new(super::u7::U7Type.decode_value_from(memory, address)?)
            }
            Tag::I7 => {
                alloc::boxed::Box::new(super::i7::I7Type.decode_value_from(memory, address)?)
            }
            Tag::U14 => {
                alloc::boxed::Box::new(super::u14::U14Type.decode_value_from(memory, address)?)
            }
            Tag::I14 => {
                alloc::boxed::Box::new(super::i14::I14Type.decode_value_from(memory, address)?)
            }
            Tag::F14 => {
                alloc::boxed::Box::new(super::f14::F14Type.decode_value_from(memory, address)?)
            }
            Tag::Type => {
                alloc::boxed::Box::new(super::r#type::TypeType.decode_value_from(memory, address)?)
            }
            Tag::Array => alloc::boxed::Box::new(
                <super::array::ArrayType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)?
                    .decode_value_from(memory, address)?,
            ),
            Tag::Pointer => alloc::boxed::Box::new(
                <super::ptr::PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)?
                    .decode_value_from(memory, address)?,
            ),
            Tag::GenericRecord if self.is_generic_record() => alloc::boxed::Box::new(
                <super::record::GenericRecordType as TryFrom<CalendarTypeDescriptor>>::try_from(
                    *self,
                )?
                .decode_value_from(memory, address)?,
            ),
            _ => custom_types.decode_value_from(self.tag(), memory, address)?,
        };
        Ok(value)
    }
}

impl TryFrom<u7> for CalendarTypeDescriptor {
    type Error = MachineError;
    fn try_from(value: u7) -> Result<Self, Self::Error> {
        let raw = u14::from_le_bytes([value, 0]);
        Self::from_words(raw, 0, 0, 0).ok_or(MachineError::Runtime)
    }
}
